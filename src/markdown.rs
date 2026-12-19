//! Live markdown styling: parses the buffer with pulldown-cmark and paints
//! `TextTag`s over the raw source, dimming the markup characters.

use gtk::{glib, pango, prelude::*};
use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};
use std::sync::OnceLock;
use syntect::{
    parsing::{ParseState, Scope, ScopeStack, SyntaxSet},
    util::LinesWithEndings,
};

fn syntaxes() -> &'static SyntaxSet {
    static SS: OnceLock<SyntaxSet> = OnceLock::new();
    SS.get_or_init(SyntaxSet::load_defaults_newlines)
}

/// Scope prefix -> tag. Order matters (first hit wins); empty name = leave uncoloured.
fn scope_table() -> &'static [(Scope, &'static str)] {
    static T: OnceLock<Vec<(Scope, &'static str)>> = OnceLock::new();
    T.get_or_init(|| {
        [
            ("comment", "syn-comment"),
            ("string", "syn-string"),
            ("constant.numeric", "syn-number"),
            ("constant.language", "syn-number"),
            ("constant.character.escape", "syn-number"),
            ("keyword.operator", ""),
            ("keyword", "syn-keyword"),
            ("storage.type.function", "syn-keyword"),
            ("storage.modifier", "syn-keyword"),
            ("storage.type", "syn-type"),
            ("entity.name.function", "syn-function"),
            ("support.function", "syn-function"),
            ("variable.function", "syn-function"),
            ("entity.name.type", "syn-type"),
            ("entity.name.class", "syn-type"),
            ("entity.name.struct", "syn-type"),
            ("entity.name.enum", "syn-type"),
            ("support.type", "syn-type"),
            ("support.class", "syn-type"),
            ("entity.other.inherited-class", "syn-type"),
        ]
        .into_iter()
        .filter_map(|(s, n)| Some((Scope::new(s).ok()?, n)))
        .collect()
    })
}

fn classify(stack: &ScopeStack) -> Option<&'static str> {
    for scope in stack.as_slice().iter().rev() {
        for (prefix, name) in scope_table() {
            if prefix.is_prefix_of(*scope) {
                return (!name.is_empty()).then_some(*name);
            }
        }
    }
    None
}

/// Highlight the code inside a fenced block (`base` = byte offset of `code` in the note).
pub(crate) fn highlight_code(
    state: &mut (ParseState, ScopeStack),
    code: &str,
    base: usize,
    apply: &dyn Fn(&str, usize, usize),
) {
    let ss = syntaxes();
    let mut line_off = 0;
    for line in LinesWithEndings::from(code) {
        let Ok(ops) = state.0.parse_line(line, ss) else { return };
        let mut last = 0;
        let mut emit = |stack: &ScopeStack, from: usize, to: usize| {
            if from < to {
                if let Some(name) = classify(stack) {
                    // keep trailing newline untagged
                    let to = if line[..to].ends_with('\n') { to - 1 } else { to };
                    apply(name, base + line_off + from, base + line_off + to);
                }
            }
        };
        for (idx, op) in ops {
            emit(&state.1, last, idx);
            if state.1.apply(&op).is_err() {
                return;
            }
            last = idx;
        }
        emit(&state.1, last, line.len());
        line_off += line.len();
    }
}

/// Parser state for a fenced block's info string (None = unknown language).
pub(crate) fn code_state_for(info: &str) -> Option<(ParseState, ScopeStack)> {
    info.split(|c: char| c.is_whitespace() || c == ',' || c == '{')
        .next()
        .filter(|l| !l.is_empty())
        .and_then(|l| syntaxes().find_syntax_by_token(l))
        .map(|syn| (ParseState::new(syn), ScopeStack::new()))
}

/// Create all tags (priority = creation order, later wins).
pub fn setup(buf: &gtk::TextBuffer) {
    let table = buf.tag_table();
    let mk = |name: &str, props: &[(&str, glib::Value)]| {
        let tag = gtk::TextTag::new(Some(name));
        for (k, v) in props {
            tag.set_property_from_value(k, v);
        }
        table.add(&tag);
    };
    let w = |v: i32| v.to_value();
    let s = |v: f64| v.to_value();

    mk("curline", &[]);
    mk("quote", &[("style", pango::Style::Italic.to_value())]);
    mk("bold", &[("weight", w(700))]);
    mk("italic", &[("style", pango::Style::Italic.to_value())]);
    mk("strike", &[("strikethrough", true.to_value())]);
    mk("link", &[("underline", pango::Underline::Single.to_value())]);
    mk("listmark", &[("weight", w(800))]);
    mk(
        "code",
        &[("family", "monospace".to_value()), ("scale", s(0.92))],
    );
    mk(
        "codeblock",
        &[
            ("family", "monospace".to_value()),
            ("scale", s(0.92)),
            ("pixels-above-lines", w(1)),
            ("pixels-below-lines", w(1)),
            ("left-margin", w(16)),
            ("right-margin", w(16)),
        ],
    );
    mk("syn-comment", &[("style", pango::Style::Italic.to_value())]);
    for name in ["syn-keyword", "syn-string", "syn-number", "syn-function", "syn-type"] {
        mk(name, &[]);
    }
    mk("h3", &[("weight", w(700)), ("scale", s(1.05)), ("pixels-above-lines", w(8))]);
    mk("h2", &[("weight", w(700)), ("scale", s(1.15)), ("pixels-above-lines", w(10))]);
    mk("h1", &[("weight", w(800)), ("scale", s(1.25)), ("pixels-above-lines", w(12))]);
    mk("firstline", &[("weight", w(700)), ("scale", s(1.15)), ("pixels-below-lines", w(6))]);
    // GitHub alerts and [[note links]] (created before `marker` so dimmed markup still wins)
    for k in ["note", "tip", "important", "warning", "caution"] {
        mk(&format!("alert-{k}"), &[("weight", w(600))]);
    }
    mk("notelink", &[("underline", pango::Underline::Single.to_value())]);
    mk("marker", &[]);
    // live preview: collapse markup, and reserve room for the checkbox overlay
    mk("task", &[("letter-spacing", pango::SCALE.to_value())]);
    mk("hidden", &[("scale", s(0.05))]);
    mk("misspelled", &[("underline", pango::Underline::Error.to_value())]);
    mk("searchmatch", &[]);
}

/// Pull tag colours from the live theme (via the widget's CSS named colours).
#[allow(deprecated)]
pub fn apply_theme(view: &gtk::TextView) {
    let buf = view.buffer();
    let table = buf.tag_table();
    let ctx = view.style_context();
    let set = |name: &str, prop: &str, color: &str| {
        if let (Some(tag), Some(c)) = (table.lookup(name), ctx.lookup_color(color)) {
            tag.set_property(prop, c);
        }
    };
    set("quote", "foreground-rgba", "m3_on_surface_variant");
    set("link", "foreground-rgba", "m3_accent_text");
    set("listmark", "foreground-rgba", "m3_accent_text");
    set("code", "foreground-rgba", "m3_on_tertiary_container");
    set("code", "background-rgba", "m3_tertiary_container");
    set("codeblock", "foreground-rgba", "m3_on_surface");
    set("codeblock", "paragraph-background-rgba", "m3_container_high");
    set("notelink", "foreground-rgba", "m3_accent_text");
    for k in ["note", "tip", "important", "warning", "caution"] {
        set(&format!("alert-{k}"), "foreground-rgba", &format!("m3_alert_{k}"));
    }
    set("curline", "paragraph-background-rgba", "m3_curline");
    for h in ["h1", "h2", "h3"] {
        set(h, "foreground-rgba", "m3_accent_text");
    }
    set("marker", "foreground-rgba", "m3_outline");
    set("misspelled", "underline-rgba", "destructive_color");
    set("searchmatch", "background-rgba", "m3_search_bg");
    // hidden markup and the `[ ]` under a checkbox are painted in the page colour
    set("hidden", "foreground-rgba", "m3_surface");
    set("task", "foreground-rgba", "m3_surface");
    for name in ["comment", "keyword", "string", "number", "function", "type"] {
        set(&format!("syn-{name}"), "foreground-rgba", &format!("m3_syn_{name}"));
    }
}

/// A task-list checkbox to draw over the text (`offset` = char offset of its `[`).
pub struct TaskBox {
    pub offset: i32,
    pub checked: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EmbedKind {
    /// `![alt](path)`: picture under its line (`offset` = line start)
    Image,
    /// `$...$`: rendered text in place of the source (`offset`..`end`)
    Math,
    /// `$$...$$`: rendered text under the first line (`offset` = line start)
    BlockMath,
    /// a whole GFM table (`offset`..`offset + span`), shown as an editable grid; `src` is its text
    Table,
}

/// Something drawn over the text instead of (or below) its markdown source.
pub struct Embed {
    pub kind: EmbedKind,
    /// char offset where the widget belongs
    pub offset: i32,
    /// char length of the source it stands for
    pub span: i32,
    /// image path or LaTeX source
    pub src: String,
}

/// Tags owned by other parts of the app (spell checker, search, per-line layout helpers).
fn foreign_tag(name: &str) -> bool {
    matches!(name, "misspelled" | "searchmatch") || name.starts_with("ti-") || name.starts_with("img-gap-") || name.starts_with("math-gap-")
}

fn merge(mut v: Vec<(i32, i32)>) -> Vec<(i32, i32)> {
    v.retain(|(a, b)| a < b);
    v.sort_unstable();
    let mut out: Vec<(i32, i32)> = Vec::with_capacity(v.len());
    for (a, b) in v {
        match out.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// `a` minus `b` (both sorted and merged).
fn subtract(a: &[(i32, i32)], b: &[(i32, i32)]) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for &(mut s, e) in a {
        for &(bs, be) in b {
            if be <= s {
                continue;
            }
            if bs >= e {
                break;
            }
            if bs > s {
                out.push((s, bs));
            }
            s = s.max(be);
            if s >= e {
                break;
            }
        }
        if s < e {
            out.push((s, e));
        }
    }
    out
}

fn current_ranges(buf: &gtk::TextBuffer, tag: &gtk::TextTag) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let mut it = buf.start_iter();
    let mut open = it.starts_tag(Some(tag)).then_some(0);
    while it.forward_to_tag_toggle(Some(tag)) {
        if it.starts_tag(Some(tag)) {
            open = Some(it.offset());
        } else if it.ends_tag(Some(tag)) {
            if let Some(s) = open.take() {
                out.push((s, it.offset()));
            }
        }
    }
    if let Some(s) = open {
        out.push((s, buf.end_iter().offset()));
    }
    merge(out)
}

/// Make `name` cover exactly `wanted` (char ranges), touching only what differs. Tags move with
/// the text, so after a keystroke almost nothing changes and the text view re-lays out almost
/// nothing; wiping and re-applying every tag made it re-wrap the whole note on each key.
pub fn sync_tag(buf: &gtk::TextBuffer, name: &str, wanted: Vec<(i32, i32)>) {
    let Some(tag) = buf.tag_table().lookup(name) else { return };
    let wanted = merge(wanted);
    let old = current_ranges(buf, &tag);
    if old == wanted {
        return;
    }
    for (a, b) in subtract(&old, &wanted) {
        buf.remove_tag(&tag, &buf.iter_at_offset(a), &buf.iter_at_offset(b));
    }
    for (a, b) in subtract(&wanted, &old) {
        buf.apply_tag(&tag, &buf.iter_at_offset(a), &buf.iter_at_offset(b));
    }
}

/// Style the buffer. With `live` set, markup is hidden except on the lines the
/// cursor (`cursor` = first/last line) touches, and task markers become checkboxes.
pub fn highlight(buf: &gtk::TextBuffer, live: bool, cursor: (i32, i32)) -> (Vec<TaskBox>, Vec<Embed>) {
    let (start, end) = buf.bounds();
    let mut boxes = Vec::new();
    let mut embeds: Vec<Embed> = Vec::new();
    let ops: std::cell::RefCell<std::collections::HashMap<String, Vec<(i32, i32)>>> = Default::default();
    let text = buf.text(&start, &end, false).to_string();
    if text.is_empty() {
        finish_tags(buf, ops.take());
        return (boxes, embeds);
    }

    // byte offset -> char offset
    let mut map: Vec<i32> = Vec::with_capacity(text.len() + 1);
    let mut chars = 0i32;
    for ch in text.chars() {
        for _ in 0..ch.len_utf8() {
            map.push(chars);
        }
        chars += 1;
    }
    map.push(chars);

    let apply = |name: &str, b0: usize, b1: usize| {
        if b0 >= b1 || b1 >= map.len() {
            return;
        }
        ops.borrow_mut().entry(name.to_string()).or_default().push((map[b0], map[b1]));
    };

    let line_at = |b: usize| buf.iter_at_offset(map[b.min(map.len() - 1)]).line();
    let touches = |l0: i32, l1: i32| l0 <= cursor.1 && l1 >= cursor.0;
    // dim markup; in live mode also hide it unless the cursor is on its line
    let mark = |b0: usize, b1: usize| {
        apply("marker", b0, b1);
        if live && !touches(line_at(b0), line_at(b0)) {
            apply("hidden", b0, b1);
        }
    };
    let mark_block = |b0: usize, b1: usize, l0: i32, l1: i32| {
        apply("marker", b0, b1);
        if live && !touches(l0, l1) {
            let nl = usize::from(text.as_bytes().get(b1) == Some(&b'\n'));
            apply("hidden", b0, b1 + nl);
        }
    };
    let mut item_start = 0usize;

    // subtle band on the line being edited
    if cursor.0 == cursor.1 && buf.selection_bounds().is_none() {
        if let Some(a) = buf.iter_at_line(cursor.0) {
            let mut b = a;
            if !b.ends_line() {
                b.forward_to_line_end();
            }
            ops.borrow_mut().entry("curline".into()).or_default().push((a.offset(), b.offset()));
        }
    }

    // The first line acts as the note title.
    let first_end = text.find('\n').unwrap_or(text.len());
    apply("firstline", 0, first_end);

    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES | Options::ENABLE_GFM | Options::ENABLE_MATH;
    let mut in_table = false;
    let mut code_ranges: Vec<(usize, usize)> = Vec::new();
    let mut code_state: Option<(ParseState, ScopeStack)> = None;
    for (event, r) in Parser::new_ext(&text, opts).into_offset_iter() {
        let s = &text[r.clone()];
        match event {
            Event::Text(t) => {
                if let Some(state) = code_state.as_mut() {
                    // only trust the slice when it maps 1:1 onto the source
                    if t.len() == r.len() {
                        highlight_code(state, &t, r.start, &apply);
                    }
                }
            }
            Event::End(TagEnd::CodeBlock) => code_state = None,
            Event::Start(Tag::Heading { level, .. }) => {
                apply(&format!("h{}", (level as usize).min(3)), r.start, r.end);
                let hashes = s.len() - s.trim_start_matches('#').len();
                if (1..=6).contains(&hashes) {
                    let spaces = s[hashes..].len() - s[hashes..].trim_start_matches(' ').len();
                    mark(r.start, r.start + hashes + spaces);
                }
            }
            Event::Start(Tag::Strong) => {
                apply("bold", r.start, r.end);
                if s.len() >= 4 {
                    mark(r.start, r.start + 2);
                    mark(r.end - 2, r.end);
                }
            }
            Event::Start(Tag::Emphasis) => {
                apply("italic", r.start, r.end);
                if s.len() >= 2 {
                    mark(r.start, r.start + 1);
                    mark(r.end - 1, r.end);
                }
            }
            Event::Start(Tag::Strikethrough) => {
                apply("strike", r.start, r.end);
                if s.len() >= 4 {
                    mark(r.start, r.start + 2);
                    mark(r.end - 2, r.end);
                }
            }
            Event::Code(_) => {
                code_ranges.push((r.start, r.end));
                apply("code", r.start, r.end);
                let n = s.len() - s.trim_start_matches('`').len();
                if n > 0 && s.len() >= 2 * n {
                    mark(r.start, r.start + n);
                    mark(r.end - n, r.end);
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                apply("codeblock", r.start, r.end);
                code_ranges.push((r.start, r.end));
                let (bl0, bl1) = (line_at(r.start), line_at(r.end.saturating_sub(1)));
                code_state = match &kind {
                    CodeBlockKind::Fenced(info) => info
                        .split(|c: char| c.is_whitespace() || c == ',' || c == '{')
                        .next()
                        .filter(|l| !l.is_empty())
                        .and_then(|l| syntaxes().find_syntax_by_token(l))
                        .map(|syn| (ParseState::new(syn), ScopeStack::new())),
                    CodeBlockKind::Indented => None,
                };
                let trimmed = s.trim_end();
                if s.starts_with("```") || s.starts_with("~~~") {
                    let first = s.find('\n').unwrap_or(s.len());
                    mark_block(r.start, r.start + first, bl0, bl1);
                    if let Some(pos) = trimmed.rfind('\n') {
                        let last = trimmed[pos + 1..].trim_start();
                        if last.starts_with("```") || last.starts_with("~~~") {
                            mark_block(r.start + pos + 1, r.start + trimmed.len(), bl0, bl1);
                        }
                    }
                }
            }
            Event::Start(Tag::BlockQuote(kind)) => {
                apply("quote", r.start, r.end);
                if let Some(k) = kind {
                    use pulldown_cmark::BlockQuoteKind as K;
                    let name = match k {
                        K::Note => "note",
                        K::Tip => "tip",
                        K::Important => "important",
                        K::Warning => "warning",
                        K::Caution => "caution",
                    };
                    apply(&format!("alert-{name}"), r.start, r.end);
                }
                let mut off = r.start;
                for line in s.split_inclusive('\n') {
                    let t = line.trim_start();
                    let ws = line.len() - t.len();
                    if t.starts_with('>') {
                        let n = 1 + usize::from(t[1..].starts_with(' '));
                        mark(off + ws, off + ws + n);
                    }
                    off += line.len();
                }
            }
            Event::Start(Tag::Table(_)) => {
                in_table = true;
                // only top-level tables become a grid (not ones inside quotes or lists)
                if r.start == 0 || text.as_bytes()[r.start - 1] == b'\n' {
                    let mut end = r.end;
                    while end > r.start && text.as_bytes()[end - 1] == b'\n' {
                        end -= 1;
                    }
                    let nl = usize::from(text.as_bytes().get(end) == Some(&b'\n'));
                    apply("hidden", r.start, end + nl);
                    embeds.push(Embed { kind: EmbedKind::Table, offset: map[r.start], span: map[end] - map[r.start], src: text[r.start..end].to_string() });
                }
            }
            Event::End(TagEnd::Table) => in_table = false,
            Event::Start(Tag::Image { dest_url, .. }) if !in_table => {
                apply("link", r.start, r.end);
                let ls = text[..r.start].rfind('\n').map_or(0, |i| i + 1);
                embeds.push(Embed { kind: EmbedKind::Image, offset: map[ls], span: 0, src: dest_url.to_string() });
            }
            Event::InlineMath(t) | Event::DisplayMath(t) if !in_table => {
                let display = s.starts_with("$$");
                let n = if display { 2 } else { 1 };
                let (l0, l1) = (line_at(r.start), line_at(r.end.saturating_sub(1)));
                if live && !touches(l0, l1) {
                    apply("hidden", r.start, r.end);
                    let (offset, kind) = if display {
                        (map[text[..r.start].rfind('\n').map_or(0, |i| i + 1)], EmbedKind::BlockMath)
                    } else {
                        (map[r.start], EmbedKind::Math)
                    };
                    embeds.push(Embed { kind, offset, span: map[r.end] - map[r.start], src: t.to_string() });
                } else if s.len() >= 2 * n {
                    apply("marker", r.start, r.start + n);
                    apply("marker", r.end - n, r.end);
                }
            }
            Event::Start(Tag::Link { .. }) => {
                apply("link", r.start, r.end);
                if s.starts_with('[') {
                    if let Some(i) = s.rfind("](") {
                        mark(r.start, r.start + 1);
                        mark(r.start + i, r.end);
                    }
                }
            }
            Event::Start(Tag::Item) => {
                item_start = r.start;
                let digits = s.len() - s.trim_start_matches(|c: char| c.is_ascii_digit()).len();
                let n = if digits > 0 { digits + 1 } else { 1 };
                apply("listmark", r.start, r.start + n);
            }
            Event::TaskListMarker(checked) => {
                apply("listmark", r.start, r.end);
                let line = line_at(r.start);
                if live && !touches(line, line) {
                    apply("hidden", item_start, r.start);
                    apply("task", r.start, r.end);
                    boxes.push(TaskBox { offset: map[r.start], checked });
                }
            }
            Event::Rule => apply("marker", r.start, r.end),
            _ => {}
        }
    }
    // [[note links]]: style the title, dim/hide the brackets like other markup
    let mut from = 0;
    while let Some(a) = text[from..].find("[[") {
        let a = from + a;
        let Some(b) = text[a + 2..].find("]]") else { break };
        let end = a + 2 + b + 2;
        let title = &text[a + 2..a + 2 + b];
        if !title.is_empty() && !title.contains('\n') && !code_ranges.iter().any(|(s, e)| a >= *s && a < *e) {
            apply("notelink", a + 2, a + 2 + b);
            mark(a, a + 2);
            mark(a + 2 + b, end);
        }
        from = end;
    }
    finish_tags(buf, ops.take());
    (boxes, embeds)
}

fn finish_tags(buf: &gtk::TextBuffer, mut ops: std::collections::HashMap<String, Vec<(i32, i32)>>) {
    let mut names = Vec::new();
    buf.tag_table().foreach(|t| {
        if let Some(n) = t.name() {
            names.push(n.to_string());
        }
    });
    for name in names.into_iter().filter(|n| !foreign_tag(n)) {
        sync_tag(buf, &name, ops.remove(&name).unwrap_or_default());
    }
}
