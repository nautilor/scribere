//! Rendered markdown preview: builds a read-only, styled text buffer from the
//! note (headings, lists, tasks with clickable checkboxes, tables, quotes,
//! GitHub alerts, highlighted code, colour swatches, `[[note links]]`).

use crate::markdown::{code_state_for, highlight_code};
use gtk::{gdk, gio, glib, pango, prelude::*};
use pulldown_cmark::{Alignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::{cell::RefCell, rc::Rc};

thread_local! {
    /// Editable tables of the last render, kept so typing in a cell is not interrupted by the re-render.
    static TABLES: RefCell<Vec<Rc<crate::table::Table>>> = const { RefCell::new(Vec::new()) };
}

pub enum LinkTarget {
    Url(String),
    Note(String),
}

pub struct PreviewLink {
    pub start: i32,
    pub end: i32,
    pub target: LinkTarget,
}

const PLACEHOLDER: char = '\u{E000}';
const IMG_PH: char = '\u{E001}';
const TABLE_PH: char = '\u{E002}';
const ALERTS: [&str; 5] = ["note", "tip", "important", "warning", "caution"];

pub fn setup(buf: &gtk::TextBuffer) {
    let table = buf.tag_table();
    let mk = |name: &str, props: &[(&str, glib::Value)]| {
        let tag = gtk::TextTag::new(Some(name));
        for (k, v) in props {
            tag.set_property_from_value(k, v);
        }
        table.add(&tag);
    };
    let i = |v: i32| v.to_value();
    let f = |v: f64| v.to_value();
    let mono = || ("family", "monospace".to_value());

    mk("p", &[("pixels-below-lines", i(10))]);
    mk("quote", &[("style", pango::Style::Italic.to_value()), ("left-margin", i(24)), ("pixels-below-lines", i(10))]);
    mk("bold", &[("weight", i(700))]);
    mk("italic", &[("style", pango::Style::Italic.to_value())]);
    mk("strike", &[("strikethrough", true.to_value())]);
    mk("mark", &[]);
    mk("code", &[mono(), ("scale", f(0.92))]);
    mk("codeblock", &[mono(), ("scale", f(0.92)), ("left-margin", i(16)), ("right-margin", i(16)), ("pixels-below-lines", i(2))]);
    mk("math", &[("style", pango::Style::Italic.to_value())]);
    mk("math-block", &[("style", pango::Style::Italic.to_value()), ("scale", f(1.15)), ("left-margin", i(24)), ("pixels-below-lines", i(10))]);
    mk("syn-comment", &[("style", pango::Style::Italic.to_value())]);
    for n in ["syn-keyword", "syn-string", "syn-number", "syn-function", "syn-type"] {
        mk(n, &[]);
    }
    mk("link", &[("underline", pango::Underline::Single.to_value())]);
    mk("rule", &[("scale", f(0.12))]);
    mk("spacer", &[("scale", f(0.45))]);
    mk("done", &[("strikethrough", true.to_value())]);
    mk("h3", &[("weight", i(700)), ("scale", f(1.2)), ("pixels-above-lines", i(10)), ("pixels-below-lines", i(6))]);
    mk("h2", &[("weight", i(700)), ("scale", f(1.45)), ("pixels-above-lines", i(14)), ("pixels-below-lines", i(8))]);
    mk("h1", &[("weight", i(800)), ("scale", f(1.8)), ("pixels-above-lines", i(16)), ("pixels-below-lines", i(10))]);
    for k in ALERTS {
        mk(&format!("alert-{k}"), &[("left-margin", i(16)), ("right-margin", i(16)), ("pixels-below-lines", i(10))]);
        mk(&format!("alert-title-{k}"), &[("weight", i(800))]);
    }
    for lvl in 1..=4 {
        mk(&format!("li{lvl}"), &[("left-margin", i(8 + 22 * lvl)), ("indent", i(-20)), ("pixels-below-lines", i(4))]);
    }
}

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
    set("link", "foreground-rgba", "m3_accent_text");
    set("quote", "foreground-rgba", "m3_on_surface_variant");
    set("done", "foreground-rgba", "m3_on_surface_variant");
    set("rule", "paragraph-background-rgba", "m3_outline");
    set("mark", "background-rgba", "m3_mark_bg");
    set("code", "foreground-rgba", "m3_on_tertiary_container");
    set("code", "background-rgba", "m3_tertiary_container");
    for n in ["codeblock"] {
        set(n, "foreground-rgba", "m3_on_surface");
        set(n, "paragraph-background-rgba", "m3_container_high");
    }
    for n in ["comment", "keyword", "string", "number", "function", "type"] {
        set(&format!("syn-{n}"), "foreground-rgba", &format!("m3_syn_{n}"));
    }
    for k in ALERTS {
        set(&format!("alert-{k}"), "paragraph-background-rgba", &format!("m3_alert_{k}_bg"));
        set(&format!("alert-title-{k}"), "foreground-rgba", &format!("m3_alert_{k}"));
    }
}

/// Cells hold Pango markup. The first row is the header.
struct TableState {
    aligns: Vec<Alignment>,
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    cell: String,
    /// byte range of the source when it is a top-level table (editable)
    src: Option<(usize, usize)>,
}

fn esc(s: &str) -> String {
    glib::markup_escape_text(s).to_string()
}

fn build_table(t: &TableState) -> gtk::Grid {
    let grid = gtk::Grid::builder().css_classes(["md-table"]).halign(gtk::Align::Start).overflow(gtk::Overflow::Hidden).build();
    let cols = t.rows.iter().map(|r| r.len()).max().unwrap_or(0);
    for (ri, row) in t.rows.iter().enumerate() {
        for c in 0..cols {
            let align = t.aligns.get(c).copied().unwrap_or(Alignment::None);
            let xalign = match align {
                Alignment::Right => 1.0,
                Alignment::Center => 0.5,
                Alignment::Left => 0.0,
                Alignment::None if ri == 0 => 0.5,
                Alignment::None => 0.0,
            };
            let label = gtk::Label::builder()
                .use_markup(true)
                .label(row.get(c).map_or("", |s| s.as_str()))
                .xalign(xalign)
                .hexpand(true)
                .selectable(true)
                .css_classes(["md-cell", if ri == 0 { "md-th" } else { "md-td" }])
                .build();
            if c + 1 == cols {
                label.add_css_class("md-last-col");
            }
            if ri + 1 == t.rows.len() {
                label.add_css_class("md-last-row");
            }
            label.connect_activate_link(|_, uri| {
                let _ = gio::AppInfo::launch_default_for_uri(uri, gio::AppLaunchContext::NONE);
                glib::Propagation::Stop
            });
            grid.attach(&label, c as i32, ri as i32, 1, 1);
        }
    }
    grid
}

fn kind_name(k: BlockQuoteKind) -> (&'static str, &'static str) {
    match k {
        BlockQuoteKind::Note => ("note", "Note"),
        BlockQuoteKind::Tip => ("tip", "Tip"),
        BlockQuoteKind::Important => ("important", "Important"),
        BlockQuoteKind::Warning => ("warning", "Warning"),
        BlockQuoteKind::Caution => ("caution", "Caution"),
    }
}

/// Render `text` into the preview view. `on_toggle(source_char_offset_of_[, checked)`
/// is called when a checkbox is clicked. Returns the clickable links.
pub fn render(view: &gtk::TextView, text: &str, on_toggle: Rc<dyn Fn(i32, bool)>, commit: crate::table::Commit) -> Vec<PreviewLink> {
    let buf = view.buffer();
    let old_tables: Vec<(Rc<crate::table::Table>, Option<(usize, usize, i32)>)> =
        TABLES.with(|t| t.take()).into_iter().map(|t| { let f = t.focus_info(); (t, f) }).collect();

    let mut out = String::new();
    let mut tags: Vec<(String, usize, usize)> = Vec::new();
    let mut links: Vec<(usize, usize, LinkTarget)> = Vec::new();
    let mut tasks: Vec<(usize, usize, bool)> = Vec::new(); // (placeholder byte idx, source byte, checked)
    let mut swatches: Vec<(String, gdk::RGBA)> = Vec::new();

    let mut inline: Vec<(&'static str, usize)> = Vec::new();
    let mut lists: Vec<Option<u64>> = Vec::new();
    let mut items: Vec<(usize, bool)> = Vec::new(); // (item start, checked)
    let mut quotes: Vec<(usize, Option<&'static str>)> = Vec::new();
    let mut in_code = false;
    let mut code_state: Option<(syntect::parsing::ParseState, syntect::parsing::ScopeStack)> = None;
    let mut code_start = 0usize;
    let mut table: Option<TableState> = None;
    let mut done_tables: Vec<(usize, TableState)> = Vec::new();
    let mut images: Vec<(usize, std::path::PathBuf)> = Vec::new();
    let mut image_active = false;
    let mut link_stack: Vec<(usize, String)> = Vec::new();
    let mut heading_start = 0usize;
    let mut para_start = 0usize;
    let mut mark_start: Option<usize> = None;

    let opts = Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS | Options::ENABLE_TABLES | Options::ENABLE_GFM | Options::ENABLE_MATH;
    for (event, r) in Parser::new_ext(text, opts).into_offset_iter() {
        match &event {
            Event::Start(Tag::Image { dest_url, .. }) if table.is_none() => {
                if let Some(path) = crate::images::resolve(dest_url) {
                    images.push((out.len(), path));
                    out.push(IMG_PH);
                    image_active = true;
                    continue;
                }
            }
            Event::End(TagEnd::Image) if image_active => {
                image_active = false;
                continue;
            }
            _ if image_active => continue,
            _ => {}
        }
        if let Some(tb) = table.as_mut() {
            let piece = match &event {
                Event::Text(t) => Some(esc(t)),
                Event::Code(t) => Some(format!("<tt>{}</tt>", esc(t))),
                Event::InlineMath(t) => Some(esc(&crate::math::render(t))),
                Event::Start(Tag::Strong) => Some("<b>".into()),
                Event::End(TagEnd::Strong) => Some("</b>".into()),
                Event::Start(Tag::Emphasis) => Some("<i>".into()),
                Event::End(TagEnd::Emphasis) => Some("</i>".into()),
                Event::Start(Tag::Strikethrough) => Some("<s>".into()),
                Event::End(TagEnd::Strikethrough) => Some("</s>".into()),
                Event::Start(Tag::Link { dest_url, .. }) => Some(format!("<a href=\"{}\">", esc(dest_url))),
                Event::End(TagEnd::Link) => Some("</a>".into()),
                Event::SoftBreak => Some(" ".into()),
                Event::HardBreak => Some("\n".into()),
                _ => None,
            };
            if let Some(piece) = piece {
                tb.cell.push_str(&piece);
                continue;
            }
        }
        match event {
            Event::InlineMath(t) => {
                let s = out.len();
                out.push_str(&crate::math::render(&t));
                tags.push(("math".into(), s, out.len()));
            }
            Event::DisplayMath(t) => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                let s = out.len();
                out.push_str(&crate::math::render(&t));
                out.push('\n');
                tags.push(("math-block".into(), s, out.len()));
            }
            Event::Start(Tag::Heading { .. }) => heading_start = out.len(),
            Event::End(TagEnd::Heading(level)) => {
                out.push('\n');
                let name = match level {
                    HeadingLevel::H1 => "h1",
                    HeadingLevel::H2 => "h2",
                    _ => "h3",
                };
                tags.push((name.into(), heading_start, out.len()));
            }
            Event::Start(Tag::Paragraph) => para_start = out.len(),
            Event::End(TagEnd::Paragraph) => {
                out.push('\n');
                if lists.is_empty() {
                    tags.push(("p".into(), para_start, out.len()));
                }
            }
            Event::Start(Tag::BlockQuote(kind)) => {
                let k = kind.map(kind_name);
                quotes.push((out.len(), k.map(|k| k.0)));
                if let Some((slug, title)) = k {
                    let s = out.len();
                    out.push_str(title);
                    out.push('\n');
                    tags.push((format!("alert-title-{slug}"), s, out.len()));
                }
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                if let Some((start, kind)) = quotes.pop() {
                    match kind {
                        Some(k) => tags.push((format!("alert-{k}"), start, out.len())),
                        None => tags.push(("quote".into(), start, out.len())),
                    }
                    if quotes.is_empty() {
                        let s = out.len();
                        out.push('\n');
                        tags.push(("spacer".into(), s, out.len()));
                    }
                }
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                code_start = out.len();
                code_state = match &kind {
                    CodeBlockKind::Fenced(info) => code_state_for(info),
                    CodeBlockKind::Indented => None,
                };
                in_code = true;
            }
            Event::End(TagEnd::CodeBlock) => {
                code_state = None;
                in_code = false;
                tags.push(("codeblock".into(), code_start, out.len()));
                let s = out.len();
                out.push('\n');
                tags.push(("spacer".into(), s, out.len()));
            }
            Event::Start(Tag::List(first)) => {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                lists.push(first);
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                let start = out.len();
                let depth = lists.len();
                let bullet = match lists.last_mut() {
                    Some(Some(n)) => {
                        let s = format!("{n}.  ");
                        *n += 1;
                        s
                    }
                    _ => (if depth > 1 { "◦  " } else { "•  " }).to_string(),
                };
                out.push_str(&bullet);
                items.push((start, false));
            }
            Event::TaskListMarker(checked) => {
                if let Some((start, c)) = items.last_mut() {
                    out.truncate(*start);
                    tasks.push((out.len(), r.start, checked));
                    out.push(PLACEHOLDER);
                    out.push(' ');
                    *c = checked;
                }
            }
            Event::End(TagEnd::Item) => {
                if !out.ends_with('\n') {
                    out.push('\n');
                }
                if let Some((start, checked)) = items.pop() {
                    tags.push((format!("li{}", lists.len().clamp(1, 4)), start, out.len()));
                    if checked {
                        tags.push(("done".into(), start, out.len()));
                    }
                }
            }
            Event::Start(Tag::Table(aligns)) => {
                let top = r.start == 0 || text.as_bytes()[r.start - 1] == b'\n';
                let end = text[..r.end].trim_end_matches('\n').len();
                table = Some(TableState { aligns, rows: vec![], row: vec![], cell: String::new(), src: top.then_some((r.start, end)) });
            }
            Event::End(TagEnd::TableHead) | Event::End(TagEnd::TableRow) => {
                if let Some(t) = table.as_mut() {
                    let row = std::mem::take(&mut t.row);
                    t.rows.push(row);
                }
            }
            Event::End(TagEnd::TableCell) => {
                if let Some(t) = table.as_mut() {
                    let c = std::mem::take(&mut t.cell);
                    t.row.push(c);
                }
            }
            Event::End(TagEnd::Table) => {
                if let Some(t) = table.take() {
                    done_tables.push((out.len(), t));
                    out.push(TABLE_PH);
                    out.push('\n');
                    let s = out.len();
                    out.push('\n');
                    tags.push(("spacer".into(), s, out.len()));
                }
            }
            Event::Start(Tag::Emphasis) if table.is_none() => inline.push(("italic", out.len())),
            Event::Start(Tag::Strong) if table.is_none() => inline.push(("bold", out.len())),
            Event::Start(Tag::Strikethrough) if table.is_none() => inline.push(("strike", out.len())),
            Event::End(TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough) if table.is_none() => {
                if let Some((name, s)) = inline.pop() {
                    tags.push((name.into(), s, out.len()));
                }
            }
            Event::Start(Tag::Link { dest_url, .. }) if table.is_none() => link_stack.push((out.len(), dest_url.to_string())),
            Event::Start(Tag::Image { dest_url, .. }) if table.is_none() => {
                link_stack.push((out.len(), dest_url.to_string()));
                out.push_str("▣ ");
            }
            Event::End(TagEnd::Link | TagEnd::Image) if table.is_none() => {
                if let Some((s, url)) = link_stack.pop() {
                    tags.push(("link".into(), s, out.len()));
                    links.push((s, out.len(), LinkTarget::Url(url)));
                }
            }
            Event::Code(t) => {
                if let Some(tb) = table.as_mut() {
                    tb.cell.push_str(&t);
                } else {
                    let trimmed = t.trim();
                    let colourish = trimmed.starts_with('#') || trimmed.starts_with("rgb") || trimmed.starts_with("hsl");
                    if let (true, Ok(c)) = (colourish, gdk::RGBA::parse(trimmed)) {
                        let name = format!("swatch:{trimmed}");
                        let s = out.len();
                        out.push('■');
                        tags.push((name.clone(), s, out.len()));
                        out.push(' ');
                        swatches.push((name, c));
                    }
                    let s = out.len();
                    out.push_str(&t);
                    tags.push(("code".into(), s, out.len()));
                }
            }
            Event::Text(t) => {
                if let Some(tb) = table.as_mut() {
                    tb.cell.push_str(&t);
                } else if let Some(state) = code_state.as_mut() {
                    let base = out.len();
                    let found: RefCell<Vec<(String, usize, usize)>> = RefCell::default();
                    highlight_code(state, &t, base, &|n, a, b| found.borrow_mut().push((n.to_string(), a, b)));
                    tags.extend(found.into_inner());
                    out.push_str(&t);
                } else if in_code {
                    out.push_str(&t);
                } else {
                    out.push_str(&t);
                }
            }
            Event::InlineHtml(h) | Event::Html(h) => match h.trim() {
                "<mark>" => mark_start = Some(out.len()),
                "</mark>" => {
                    if let Some(s) = mark_start.take() {
                        tags.push(("mark".into(), s, out.len()));
                    }
                }
                _ => {}
            },
            Event::SoftBreak => match table.as_mut() {
                Some(t) => t.cell.push(' '),
                None => out.push(' '),
            },
            Event::HardBreak => out.push('\n'),
            Event::Rule => {
                let s = out.len();
                out.push('\n');
                tags.push(("spacer".into(), s, out.len()));
                let s = out.len();
                out.push_str(" \n");
                tags.push(("rule".into(), s, out.len()));
                let s = out.len();
                out.push('\n');
                tags.push(("spacer".into(), s, out.len()));
            }
            Event::FootnoteReference(s) => out.push_str(&format!("[{s}]")),
            _ => {}
        }
    }
    while out.ends_with("\n\n") {
        out.pop();
    }

    // [[note links]]: the parser splits the brackets across events, so scan the output
    let skip: Vec<(usize, usize)> = tags
        .iter()
        .filter(|t| matches!(t.0.as_str(), "code" | "codeblock" | "math" | "math-block"))
        .map(|t| (t.1, t.2))
        .collect();
    let mut from = 0;
    while let Some(a) = out[from..].find("[[") {
        let a = from + a;
        let Some(b) = out[a + 2..].find("]]") else { break };
        let end = a + 2 + b + 2;
        let title = out[a + 2..a + 2 + b].trim().to_string();
        if !title.is_empty() && !title.contains('\n') && !skip.iter().any(|(s, e)| a >= *s && a < *e) {
            tags.push(("link".into(), a, end));
            links.push((a, end, LinkTarget::Note(title)));
        }
        from = end;
    }

    // ---- apply ----
    buf.set_text(&out);
    let map = char_map(&out);
    let table_tags = buf.tag_table();
    for (name, c) in &swatches {
        if table_tags.lookup(name).is_none() {
            let tag = gtk::TextTag::new(Some(name));
            tag.set_property("foreground-rgba", c);
            table_tags.add(&tag);
        }
    }
    for (name, a, b) in &tags {
        if a < b && *b < map.len() {
            buf.apply_tag_by_name(name, &buf.iter_at_offset(map[*a]), &buf.iter_at_offset(map[*b]));
        }
    }

    // checkboxes, images and tables replace their placeholder characters
    enum Anchored {
        Task(usize, bool),
        Image(std::path::PathBuf),
        Table(TableState),
    }
    let src_map = char_map(text);
    let mut anchored: Vec<(usize, Anchored)> = Vec::new();
    anchored.extend(tasks.iter().map(|(idx, src, checked)| (*idx, Anchored::Task(*src, *checked))));
    anchored.extend(images.into_iter().map(|(idx, p)| (idx, Anchored::Image(p))));
    anchored.extend(done_tables.into_iter().map(|(idx, t)| (idx, Anchored::Table(t))));
    anchored.sort_by_key(|(idx, _)| std::cmp::Reverse(*idx));
    let mut new_tables: Vec<Rc<crate::table::Table>> = Vec::new();
    for (idx, what) in anchored {
        let mut it = buf.iter_at_offset(map[idx]);
        let mut next = it;
        next.forward_char();
        buf.delete(&mut it, &mut next);
        let anchor = buf.create_child_anchor(&mut it);
        match what {
            Anchored::Task(src, checked) => {
                let check = gtk::CheckButton::builder().active(checked).css_classes(["m3-check"]).focusable(false).build();
                let (cb, off) = (on_toggle.clone(), src_map[src]);
                check.connect_toggled(move |c| cb(off, c.is_active()));
                view.add_child_at_anchor(&check, &anchor);
            }
            Anchored::Image(path) => {
                if let Some((pic, _, _)) = crate::images::picture(&path) {
                    view.add_child_at_anchor(&pic, &anchor);
                }
            }
            Anchored::Table(t) => {
                let editable = t.src.and_then(|(a, b)| {
                    let (a, b) = (a.min(text.len()), b.min(text.len()));
                    let src = &text[a..b];
                    let range = (src_map[a], src_map[b]);
                    // reuse the widget of the previous render when the table did not change
                    if let Some(i) = old_tables.iter().position(|(o, _)| *o.key.borrow() == src && o.root.parent().is_none() && !new_tables.iter().any(|n: &Rc<crate::table::Table>| Rc::ptr_eq(n, o))) {
                        let (o, focus) = &old_tables[i];
                        o.range.set(range);
                        if let Some(f) = *focus {
                            let o = o.clone();
                            glib::idle_add_local_once(move || o.restore_focus(f));
                        }
                        return Some(o.clone());
                    }
                    let model = crate::table::parse(src)?;
                    Some(crate::table::Table::new(src, model, range, commit.clone()))
                });
                match editable {
                    Some(e) => {
                        view.add_child_at_anchor(&e.root, &anchor);
                        new_tables.push(e);
                    }
                    None => view.add_child_at_anchor(&build_table(&t), &anchor),
                }
            }
        }
    }

    new_tables.reverse(); // anchors were handled last to first
    TABLES.with(|t| *t.borrow_mut() = new_tables);

    links
        .into_iter()
        .map(|(a, b, target)| PreviewLink { start: map[a], end: map[b], target })
        .collect()
}

fn char_map(s: &str) -> Vec<i32> {
    let mut map = Vec::with_capacity(s.len() + 1);
    let mut n = 0i32;
    for ch in s.chars() {
        for _ in 0..ch.len_utf8() {
            map.push(n);
        }
        n += 1;
    }
    map.push(n);
    map
}
