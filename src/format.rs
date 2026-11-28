//! Markdown editing helpers operating on a `TextBuffer`.

use gtk::prelude::*;

/// Wrap the selection (or a placeholder) with `prefix`/`suffix`, selecting the inner text.
pub fn wrap(buf: &gtk::TextBuffer, prefix: &str, suffix: &str, placeholder: &str) {
    buf.begin_user_action();
    let (start_off, selected) = match buf.selection_bounds() {
        Some((s, e)) => (s.offset(), buf.text(&s, &e, false).to_string()),
        None => (buf.iter_at_mark(&buf.get_insert()).offset(), String::new()),
    };
    let inner = if selected.is_empty() { placeholder.to_string() } else { selected };
    if let Some((mut s, mut e)) = buf.selection_bounds() {
        buf.delete(&mut s, &mut e);
    }
    let mut it = buf.iter_at_offset(start_off);
    buf.insert(&mut it, &format!("{prefix}{inner}{suffix}"));
    let p = prefix.chars().count() as i32;
    let a = buf.iter_at_offset(start_off + p);
    let b = buf.iter_at_offset(start_off + p + inner.chars().count() as i32);
    buf.select_range(&a, &b);
    buf.end_user_action();
}

fn strip_block(t: &str) -> &str {
    for p in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "+ ", "> "] {
        if let Some(r) = t.strip_prefix(p) {
            return r;
        }
    }
    let hashes = t.len() - t.trim_start_matches('#').len();
    if (1..=6).contains(&hashes) && t[hashes..].starts_with(' ') {
        return &t[hashes + 1..];
    }
    let digits = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && t[digits..].starts_with(". ") {
        return &t[digits + 2..];
    }
    t
}

/// Toggle a block prefix (`# `, `- `, `> `, ...) on every selected line.
pub fn toggle_prefix(buf: &gtk::TextBuffer, prefix: &str) {
    let (first, last) = match buf.selection_bounds() {
        Some((s, e)) => {
            let mut l = e.line();
            if e.starts_line() && l > s.line() {
                l -= 1;
            }
            (s.line(), l)
        }
        None => {
            let l = buf.iter_at_mark(&buf.get_insert()).line();
            (l, l)
        }
    };
    buf.begin_user_action();
    for line in first..=last {
        let Some(mut s) = buf.iter_at_line(line) else { continue };
        let mut e = s;
        if !e.ends_line() {
            e.forward_to_line_end();
        }
        let text = buf.text(&s, &e, false).to_string();
        let new = if text.starts_with(prefix) {
            strip_block(&text).to_string()
        } else {
            format!("{prefix}{}", strip_block(&text))
        };
        // iterators are invalid after any buffer change: re-create one for the insert
        let off = s.offset();
        buf.delete(&mut s, &mut e);
        let mut at = buf.iter_at_offset(off);
        buf.insert(&mut at, &new);
    }
    buf.end_user_action();
}

/// (indent, length of current marker incl. indent, next marker, rest of line)
fn parse_list(line: &str) -> Option<(&str, usize, String, &str)> {
    let t = line.trim_start();
    let indent = &line[..line.len() - t.len()];
    for p in ["- [ ] ", "- [x] ", "- [X] "] {
        if let Some(rest) = t.strip_prefix(p) {
            return Some((indent, indent.len() + p.len(), "- [ ] ".into(), rest));
        }
    }
    for p in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(p) {
            return Some((indent, indent.len() + p.len(), p.into(), rest));
        }
    }
    let digits = t.len() - t.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && digits < 9 && t[digits..].starts_with(". ") {
        let n: u64 = t[..digits].parse().ok()?;
        return Some((indent, indent.len() + digits + 2, format!("{}. ", n + 1), &t[digits + 2..]));
    }
    None
}

/// Continue (or end) a markdown list on Enter. Returns true when handled.
pub fn handle_enter(buf: &gtk::TextBuffer) -> bool {
    if buf.selection_bounds().is_some() {
        return false;
    }
    let cursor = buf.iter_at_mark(&buf.get_insert());
    let mut ls = cursor;
    ls.set_line_offset(0);
    let mut le = ls;
    if !le.ends_line() {
        le.forward_to_line_end();
    }
    let line = buf.text(&ls, &le, false).to_string();
    let Some((indent, marker_len, next, rest)) = parse_list(&line) else {
        return false;
    };
    if (cursor.line_offset() as usize) < marker_len {
        return false;
    }
    buf.begin_user_action();
    if rest.trim().is_empty() && cursor.offset() == le.offset() {
        buf.delete(&mut ls, &mut le);
    } else {
        let mut c = buf.iter_at_mark(&buf.get_insert());
        buf.insert(&mut c, &format!("\n{indent}{next}"));
    }
    buf.end_user_action();
    true
}

/// The `[[title]]` under char `offset` on its line, if any.
pub fn note_link_at(buf: &gtk::TextBuffer, offset: i32) -> Option<String> {
    let it = buf.iter_at_offset(offset);
    let mut ls = it;
    ls.set_line_offset(0);
    let mut le = ls;
    if !le.ends_line() {
        le.forward_to_line_end();
    }
    let line: Vec<char> = buf.text(&ls, &le, false).chars().collect();
    let col = (offset - ls.offset()) as usize;
    let s: String = line.iter().collect();
    let chars = |from: usize, to: usize| line[from.min(line.len())..to.min(line.len())].iter().collect::<String>();
    let mut i = 0;
    while i + 1 < line.len() {
        if line[i] == '[' && line[i + 1] == '[' {
            let rest = chars(i + 2, line.len());
            if let Some(b) = rest.find("]]") {
                let title_len = rest[..b].chars().count();
                let end = i + 2 + title_len + 2;
                let in_code = line[..i].iter().filter(|c| **c == '`').count() % 2 == 1;
                if col >= i && col < end && title_len > 0 && !in_code {
                    return Some(rest[..b].trim().to_string());
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
    let _ = s;
    None
}
