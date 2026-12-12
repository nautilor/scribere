//! Vim motions for the editor: normal / insert / visual / visual-line modes,
//! counts, the d / c / y operators with motions and `iw`/`aw`, and the usual
//! single-key commands. Not supported: macros, registers other than the
//! unnamed one, `/` search, ex commands and `.` repeat.

use crate::Ui;
use gtk::{gdk, prelude::*};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Normal,
    Insert,
    Visual,
    VisualLine,
}

/// State of the `/` search (pattern, direction, highlight).
#[derive(Default)]
pub struct FindState {
    /// pattern currently highlighted
    pub pattern: String,
    pub whole: bool,
    pub forward: bool,
    pub active: bool,
    /// cursor when the search bar opened (restored on Escape)
    pub origin: usize,
    /// last committed search, used by n / N
    pub last: String,
    pub last_whole: bool,
    pub last_forward: bool,
}

#[derive(Default)]
pub struct Vim {
    pub mode: Mode,
    count: String,
    op: Option<char>,
    op_count: usize,
    g: bool,
    awaiting: Option<char>,
    obj: Option<char>,
    reg: String,
    reg_line: bool,
    anchor: usize,
    vcur: usize,
    want_col: Option<usize>,
}

// ---------- text helpers (char indices) ----------

fn ls(t: &[char], i: usize) -> usize {
    let i = i.min(t.len());
    t[..i].iter().rposition(|c| *c == '\n').map_or(0, |p| p + 1)
}

fn le(t: &[char], i: usize) -> usize {
    let i = i.min(t.len());
    t[i..].iter().position(|c| *c == '\n').map_or(t.len(), |p| i + p)
}

fn first_nonblank(t: &[char], i: usize) -> usize {
    let s = ls(t, i);
    let e = le(t, i);
    (s..e).find(|&k| !t[k].is_whitespace()).unwrap_or(s)
}

fn line_no(t: &[char], i: usize) -> usize {
    t[..i.min(t.len())].iter().filter(|c| **c == '\n').count()
}

fn line_start_of(t: &[char], line: usize) -> usize {
    let mut n = 0;
    for (i, c) in t.iter().enumerate() {
        if n == line {
            return i;
        }
        if *c == '\n' {
            n += 1;
        }
    }
    if n == line {
        t.len()
    } else {
        ls(t, t.len())
    }
}

fn last_line(t: &[char]) -> usize {
    t.iter().filter(|c| **c == '\n').count()
}

fn class(c: char, big: bool) -> u8 {
    if c.is_whitespace() {
        0
    } else if big || c.is_alphanumeric() || c == '_' {
        1
    } else {
        2
    }
}

/// Range `[start, end)` of a text object: `kind` is `i` (inner) or `a` (around); `ch` is the
/// object: `w` `W` words, brackets (either side, plus `b` `B`), quotes.
fn object_range(t: &[char], i: usize, kind: char, ch: char) -> Option<(usize, usize)> {
    if t.is_empty() {
        return None;
    }
    let i = i.min(t.len() - 1);
    match ch {
        'w' | 'W' => {
            let big = ch == 'W';
            let c = class(t[i], big);
            let (mut s, mut e) = (i, i + 1);
            while s > 0 && class(t[s - 1], big) == c && t[s - 1] != '\n' {
                s -= 1;
            }
            while e < t.len() && class(t[e], big) == c && t[e] != '\n' {
                e += 1;
            }
            if kind == 'a' {
                // include trailing (else leading) blanks
                let mut e2 = e;
                while e2 < t.len() && t[e2] == ' ' {
                    e2 += 1;
                }
                if e2 > e {
                    e = e2;
                } else {
                    while s > 0 && t[s - 1] == ' ' {
                        s -= 1;
                    }
                }
            }
            Some((s, e))
        }
        '(' | ')' | 'b' | '{' | '}' | 'B' | '[' | ']' | '<' | '>' => {
            let (open, close) = match ch {
                '(' | ')' | 'b' => ('(', ')'),
                '{' | '}' | 'B' => ('{', '}'),
                '[' | ']' => ('[', ']'),
                _ => ('<', '>'),
            };
            // enclosing open bracket (the cursor may sit on either bracket)
            let mut depth = 0usize;
            let mut o = None;
            for j in (0..=i).rev() {
                if t[j] == close && j != i {
                    depth += 1;
                } else if t[j] == open {
                    if depth == 0 {
                        o = Some(j);
                        break;
                    }
                    depth -= 1;
                }
            }
            let o = o?;
            depth = 0;
            let mut c = None;
            for (j, &x) in t.iter().enumerate().skip(o + 1) {
                if x == open {
                    depth += 1;
                } else if x == close {
                    if depth == 0 {
                        c = Some(j);
                        break;
                    }
                    depth -= 1;
                }
            }
            let c = c?;
            if kind == 'a' {
                return Some((o, c + 1));
            }
            let (mut s, mut e) = (o + 1, c);
            // a block with the brackets on their own lines: take whole inner lines
            if t.get(s) == Some(&'\n') {
                let line_start = ls(t, c);
                if t[line_start..c].iter().all(|x| x.is_whitespace()) && line_start > s {
                    s += 1;
                    e = line_start;
                }
            }
            Some((s, e))
        }
        '"' | '\'' | '`' => {
            let (line_s, line_e) = (ls(t, i), le(t, i));
            let quotes: Vec<usize> = (line_s..line_e.min(t.len())).filter(|&j| t[j] == ch && (j == line_s || t[j - 1] != '\\')).collect();
            let pair = quotes.chunks(2).find(|p| p.len() == 2 && p[1] >= i)?;
            let (q1, q2) = (pair[0], pair[1]);
            if kind == 'i' {
                return Some((q1 + 1, q2));
            }
            let (mut s, mut e) = (q1, q2 + 1);
            let mut e2 = e;
            while e2 < line_e && t[e2] == ' ' {
                e2 += 1;
            }
            if e2 > e {
                e = e2;
            } else {
                while s > line_s && t[s - 1] == ' ' {
                    s -= 1;
                }
            }
            Some((s, e))
        }
        _ => None,
    }
}

fn next_word(t: &[char], mut i: usize, big: bool) -> usize {
    let n = t.len();
    if i >= n {
        return n;
    }
    let c0 = class(t[i], big);
    if c0 != 0 {
        while i < n && class(t[i], big) == c0 {
            i += 1;
        }
    }
    while i < n && class(t[i], big) == 0 {
        i += 1;
    }
    i
}

fn prev_word(t: &[char], i: usize, big: bool) -> usize {
    if i == 0 {
        return 0;
    }
    let mut i = i - 1;
    while i > 0 && class(t[i], big) == 0 {
        i -= 1;
    }
    let c = class(t[i], big);
    while i > 0 && class(t[i - 1], big) == c {
        i -= 1;
    }
    i
}

fn end_word(t: &[char], i: usize, big: bool) -> usize {
    let n = t.len();
    let mut i = i + 1;
    while i < n && class(t[i], big) == 0 {
        i += 1;
    }
    if i >= n {
        return n.saturating_sub(1);
    }
    let c = class(t[i], big);
    while i + 1 < n && class(t[i + 1], big) == c {
        i += 1;
    }
    i
}

/// Clamp a normal-mode cursor onto a character of its line.
fn clamp_normal(t: &[char], i: usize) -> usize {
    let i = i.min(t.len());
    let (s, e) = (ls(t, i), le(t, i));
    if e == s {
        s
    } else {
        i.min(e - 1)
    }
}

struct Motion {
    target: usize,
    linewise: bool,
    inclusive: bool,
}

impl Ui {
    fn vtext(&self) -> Vec<char> {
        let (s, e) = self.buffer.bounds();
        self.buffer.text(&s, &e, false).chars().collect()
    }

    fn vpos(&self) -> usize {
        self.buffer.iter_at_mark(&self.buffer.get_insert()).offset() as usize
    }

    fn vset(&self, off: usize) {
        let it = self.buffer.iter_at_offset(off as i32);
        self.buffer.place_cursor(&it);
        self.view.scroll_mark_onscreen(&self.buffer.get_insert());
    }

    fn vdelete(&self, s: usize, e: usize) {
        if s >= e {
            return;
        }
        let mut a = self.buffer.iter_at_offset(s as i32);
        let mut b = self.buffer.iter_at_offset(e as i32);
        self.buffer.delete(&mut a, &mut b);
    }

    fn vinsert(&self, at: usize, text: &str) {
        let mut it = self.buffer.iter_at_offset(at as i32);
        self.buffer.insert(&mut it, text);
    }

    pub fn update_vim_ui(&self) {
        if !self.vim_on.get() {
            self.vim_label.set_visible(false);
            self.view.set_overwrite(false);
            return;
        }
        let mode = self.vim.borrow().mode;
        self.vim_label.set_visible(true);
        let (text, class) = match mode {
            Mode::Normal => ("NORMAL", "vim-normal"),
            Mode::Insert => ("INSERT", "vim-insert"),
            Mode::Visual => ("VISUAL", "vim-visual"),
            Mode::VisualLine => ("V-LINE", "vim-vline"),
        };
        self.vim_label.set_text(text);
        for c in ["vim-normal", "vim-insert", "vim-visual", "vim-vline"] {
            self.vim_label.remove_css_class(c);
        }
        self.vim_label.add_css_class(class);
        // block-ish cursor outside insert mode
        self.view.set_overwrite(mode != Mode::Insert);
    }

    pub fn set_vim(&self, on: bool) {
        self.vim_on.set(on);
        *self.vim.borrow_mut() = Vim::default();
        self.update_vim_ui();
        crate::store::save_settings(&[("vim", on.to_string())]);
    }

    pub fn vim_reset(&self) {
        if self.vim_on.get() {
            *self.vim.borrow_mut() = Vim::default();
            self.update_vim_ui();
        }
    }

    fn vim_to_normal(&self, v: &mut Vim) {
        let t = self.vtext();
        let was_insert = v.mode == Mode::Insert;
        let pos = if matches!(v.mode, Mode::Visual | Mode::VisualLine) { v.vcur } else { self.vpos() };
        v.mode = Mode::Normal;
        v.count.clear();
        v.op = None;
        v.g = false;
        v.awaiting = None;
        v.obj = None;
        let mut p = pos;
        if was_insert && p > ls(&t, p) {
            p -= 1;
        }
        self.vset(clamp_normal(&t, p));
    }

    /// Entry point from the editor's key controller. Returns true when the key was consumed.
    pub fn vim_key(self: &Rc<Self>, key: gdk::Key, state: gdk::ModifierType) -> bool {
        if !self.vim_on.get() {
            return false;
        }
        let ctrl = state.contains(gdk::ModifierType::CONTROL_MASK);
        if state.contains(gdk::ModifierType::ALT_MASK) {
            return false;
        }
        let mode = self.vim.borrow().mode;
        let is_esc = key == gdk::Key::Escape || (ctrl && key == gdk::Key::bracketleft);
        if mode == Mode::Insert {
            if is_esc {
                let mut v = std::mem::take(&mut *self.vim.borrow_mut());
                self.vim_to_normal(&mut v);
                *self.vim.borrow_mut() = v;
                self.update_vim_ui();
                return true;
            }
            return false;
        }
        if is_esc {
            let mut v = std::mem::take(&mut *self.vim.borrow_mut());
            self.vim_to_normal(&mut v);
            *self.vim.borrow_mut() = v;
            self.find_clear();
            self.update_vim_ui();
            return true;
        }
        if ctrl {
            if key == gdk::Key::r {
                self.buffer.redo();
                return true;
            }
            return false; // let application shortcuts through
        }
        if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) && mode == Mode::Normal && self.vim_idle() && self.toggle_task_at_cursor() {
            return true;
        }
        if matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) && mode == Mode::Normal && self.vim_idle() {
            let off = self.buffer.iter_at_mark(&self.buffer.get_insert()).offset();
            if let Some(title) = crate::format::note_link_at(&self.buffer, off) {
                self.open_note_by_title(&title);
                return true;
            }
        }
        let ch = match key {
            gdk::Key::Return | gdk::Key::KP_Enter => 'j',
            gdk::Key::BackSpace => 'h',
            gdk::Key::Delete => 'x',
            // arrows act like hjkl: left to GTK they would collapse a visual selection
            gdk::Key::Left | gdk::Key::KP_Left => 'h',
            gdk::Key::Right | gdk::Key::KP_Right => 'l',
            gdk::Key::Up | gdk::Key::KP_Up => 'k',
            gdk::Key::Down | gdk::Key::KP_Down => 'j',
            gdk::Key::Home | gdk::Key::KP_Home => '0',
            gdk::Key::End | gdk::Key::KP_End => '$',
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab => return true,
            _ => match key.to_unicode() {
                Some(c) if !c.is_control() => c,
                _ => return false, // arrows, page keys...
            },
        };
        self.vim_feed(ch);
        true
    }

    /// No operator, count or two-key sequence is pending.
    fn vim_idle(&self) -> bool {
        let v = self.vim.borrow();
        v.op.is_none() && !v.g && v.awaiting.is_none() && v.obj.is_none() && v.count.is_empty()
    }

    /// Flip the `[ ]` / `[x]` of the task on the cursor line. False when the line is not a task.
    fn toggle_task_at_cursor(self: &Rc<Self>) -> bool {
        let t = self.vtext();
        let pos = self.vpos();
        let (s, e) = (ls(&t, pos), le(&t, pos));
        let line = &t[s..e];
        let mut k = line.iter().position(|c| !matches!(c, ' ' | '\t')).unwrap_or(line.len());
        // bullet (`-`, `*`, `+`) or number (`1.` / `1)`)
        match line.get(k) {
            Some('-' | '*' | '+') => k += 1,
            Some(c) if c.is_ascii_digit() => {
                while line.get(k).is_some_and(char::is_ascii_digit) {
                    k += 1;
                }
                if !matches!(line.get(k), Some('.' | ')')) {
                    return false;
                }
                k += 1;
            }
            _ => return false,
        }
        if line.get(k) != Some(&' ') || line.get(k + 1) != Some(&'[') || line.get(k + 3) != Some(&']') {
            return false;
        }
        let new = match line.get(k + 2) {
            Some(' ') => "x",
            Some('x' | 'X') => " ",
            _ => return false,
        };
        let at = (s + k + 2) as i32;
        self.replace_range(at, at + 1, new);
        self.vset(pos);
        true
    }

    /// Move the selected lines (or the cursor line) one line up / down. In V-LINE the selection follows.
    pub fn move_lines(self: &Rc<Self>, down: bool) {
        if self.mode.get() == crate::chrome::ViewMode::Preview {
            return;
        }
        let t = self.vtext();
        let (mode, anchor, vcur) = {
            let v = self.vim.borrow();
            (v.mode, v.anchor, v.vcur)
        };
        let visual = self.vim_on.get() && matches!(mode, Mode::Visual | Mode::VisualLine);
        let sel = self.buffer.selection_bounds().map(|(a, b)| (a.offset() as usize, b.offset() as usize, self.buffer.iter_at_mark(&self.buffer.get_insert()).offset() as usize));
        let (lo, hi) = if visual {
            (anchor.min(vcur), anchor.max(vcur))
        } else if let Some((a, b, _)) = sel {
            // a selection ending right after a newline does not include the next line
            (a, if b > a && t.get(b - 1) == Some(&'\n') { b - 1 } else { b })
        } else {
            let p = self.vpos();
            (p, p)
        };
        let (l0, l1) = (line_no(&t, lo), line_no(&t, hi));
        let last = last_line(&t);
        if (down && l1 >= last) || (!down && l0 == 0) {
            return;
        }
        // rewrite only the lines involved: [first, last] of block + the neighbour it swaps with
        let (first, end) = if down { (l0, l1 + 1) } else { (l0 - 1, l1) };
        let start = line_start_of(&t, first);
        let stop = le(&t, line_start_of(&t, end));
        let lines: Vec<String> = t[start..stop].split(|c| *c == '\n').map(|l| l.iter().collect()).collect();
        let n = lines.len();
        let (moved, neighbour) = if down { (&lines[..n - 1], &lines[n - 1]) } else { (&lines[1..], &lines[0]) };
        let mut out: Vec<&str> = Vec::with_capacity(n);
        if down {
            out.push(neighbour);
            out.extend(moved.iter().map(String::as_str));
        } else {
            out.extend(moved.iter().map(String::as_str));
            out.push(neighbour);
        }
        let new_text = out.join("\n");
        let shift = (neighbour.chars().count() + 1) as isize * if down { 1 } else { -1 };
        let mv = |o: usize| (o as isize + shift).max(0) as usize;
        let cursor = self.vpos();
        self.replace_range(start as i32, stop as i32, &new_text);
        if visual {
            {
                let mut v = self.vim.borrow_mut();
                v.anchor = mv(anchor);
                v.vcur = mv(vcur);
            }
            let t2 = self.vtext();
            let v = self.vim.borrow();
            self.show_selection(&v, &t2);
        } else if let Some((a, b, c)) = sel {
            let (ia, ib) = if c == b { (a, b) } else { (b, a) };
            self.buffer.select_range(&self.buffer.iter_at_offset(mv(ib) as i32), &self.buffer.iter_at_offset(mv(ia) as i32));
        } else {
            self.vset(mv(cursor));
        }
    }

    /// Feed one typed character to the vim state machine (also used by tests).
    pub fn vim_feed(&self, ch: char) {
        let mut v = std::mem::take(&mut *self.vim.borrow_mut());
        let plain = v.op.is_none() && !v.g && v.awaiting.is_none() && v.obj.is_none();
        if ch == 'u' && plain && v.mode == Mode::Normal {
            // GTK ignores undo() while a user-action group is open
            self.buffer.undo();
        } else {
            self.buffer.begin_user_action();
            self.vim_step(&mut v, ch);
            self.buffer.end_user_action();
        }
        *self.vim.borrow_mut() = v;
        self.update_vim_ui();
    }

    fn show_selection(&self, v: &Vim, t: &[char]) {
        let (a, c) = (v.anchor, v.vcur);
        let (s, e) = match v.mode {
            Mode::VisualLine => {
                let (lo, hi) = (a.min(c), a.max(c));
                (ls(t, lo), (le(t, hi) + 1).min(t.len()))
            }
            _ => (a.min(c), (a.max(c) + 1).min(t.len())),
        };
        let (ins, bound) = if c >= a { (e, s) } else { (s, e) };
        let i = self.buffer.iter_at_offset(ins as i32);
        let b = self.buffer.iter_at_offset(bound as i32);
        self.buffer.select_range(&i, &b);
        self.view.scroll_mark_onscreen(&self.buffer.get_insert());
    }

    fn yank(&self, v: &mut Vim, text: String, linewise: bool) {
        self.view.clipboard().set_text(&text);
        v.reg = text;
        v.reg_line = linewise;
    }

    /// Apply operator `op` to `[s, e)` (or to whole lines when `linewise`).
    fn operate(&self, v: &mut Vim, op: char, s: usize, e: usize, linewise: bool) {
        let t = self.vtext();
        let (mut s, mut e) = (s.min(t.len()), e.min(t.len()));
        if linewise {
            // s/e are offsets somewhere inside the first and last line
            let (lo, hi) = (s.min(e), s.max(e));
            s = ls(&t, lo);
            let end = le(&t, hi);
            e = if op == 'c' { end } else { (end + 1).min(t.len()) }; // `cc` keeps the emptied line
        }
        if s >= e && op != 'c' {
            return;
        }
        let mut text: String = t[s..e].iter().collect();
        if linewise && !text.ends_with('\n') {
            text.push('\n');
        }
        self.yank(v, text, linewise);
        match op {
            'y' => {
                self.vset(clamp_normal(&t, s));
                v.mode = Mode::Normal;
            }
            'd' => {
                let mut start = s;
                if linewise && e == t.len() && s > 0 {
                    start = s - 1; // last line: drop the preceding newline instead
                }
                self.vdelete(start, e);
                let t2 = self.vtext();
                let pos = if linewise { first_nonblank(&t2, start.min(t2.len())) } else { start };
                v.mode = Mode::Normal;
                self.vset(clamp_normal(&t2, pos));
            }
            _ => {
                // 'c'
                self.vdelete(s, e);
                self.vset(s);
                v.mode = Mode::Insert;
            }
        }
        v.op = None;
        v.count.clear();
    }

    fn motion(&self, v: &Vim, t: &[char], i: usize, key: char, n: usize, has_count: bool, op: bool) -> Option<Motion> {
        let m = |target, linewise, inclusive| Some(Motion { target, linewise, inclusive });
        match key {
            'h' => m(i.saturating_sub(n).max(ls(t, i)), false, false),
            'l' => m((i + n).min(le(t, i)), false, false),
            'j' | 'k' => {
                let col = v.want_col.unwrap_or(i - ls(t, i));
                let cur = line_no(t, i);
                let last = last_line(t);
                let target_line = if key == 'j' { (cur + n).min(last) } else { cur.saturating_sub(n) };
                if (key == 'j' && cur == last) || (key == 'k' && cur == 0) {
                    return if op { None } else { m(i, true, false) };
                }
                let s = line_start_of(t, target_line);
                let e = le(t, s);
                m((s + col).min(if e > s { e - 1 } else { s }), true, false)
            }
            'w' | 'W' => {
                let mut p = i;
                for _ in 0..n {
                    p = next_word(t, p, key == 'W');
                }
                // `dw` / `yw` on a single word stay inside the line
                if op && n == 1 {
                    p = p.min(le(t, i));
                }
                m(p, false, false)
            }
            'b' | 'B' => {
                let mut p = i;
                for _ in 0..n {
                    p = prev_word(t, p, key == 'B');
                }
                m(p, false, false)
            }
            'e' | 'E' => {
                let mut p = i;
                for _ in 0..n {
                    p = end_word(t, p, key == 'E');
                }
                m(p, false, true)
            }
            '0' => m(ls(t, i), false, false),
            '^' => m(first_nonblank(t, i), false, false),
            '$' => {
                let mut p = i;
                for _ in 1..n {
                    p = le(t, p) + 1;
                }
                let e = le(t, p.min(t.len()));
                m(if e > ls(t, e) { e - 1 } else { e }, false, true)
            }
            'G' => {
                let line = if has_count { (n - 1).min(last_line(t)) } else { last_line(t) };
                m(first_nonblank(t, line_start_of(t, line)), true, false)
            }
            'g' => {
                // gg
                let line = if has_count { (n - 1).min(last_line(t)) } else { 0 };
                m(first_nonblank(t, line_start_of(t, line)), true, false)
            }
            'n' | 'N' => {
                let (pat, whole, fwd) = {
                    let f = self.find.borrow();
                    (f.last.clone(), f.last_whole, f.last_forward)
                };
                if pat.is_empty() {
                    return None;
                }
                let back = if key == 'n' { !fwd } else { fwd };
                let mut p = i;
                for _ in 0..n {
                    p = self.find_target(t, p, back, &pat, whole)?;
                }
                m(p, false, false)
            }
            '}' => {
                let mut line = line_no(t, i);
                let last = last_line(t);
                for _ in 0..n {
                    line += 1;
                    while line < last && le(t, line_start_of(t, line)) != line_start_of(t, line) {
                        line += 1;
                    }
                }
                m(line_start_of(t, line.min(last)), false, false)
            }
            '{' => {
                let mut line = line_no(t, i);
                for _ in 0..n {
                    line = line.saturating_sub(1);
                    while line > 0 && le(t, line_start_of(t, line)) != line_start_of(t, line) {
                        line -= 1;
                    }
                }
                m(line_start_of(t, line), false, false)
            }
            _ => None,
        }
    }

    /// `f`/`t`/`F`/`T` + char.
    fn find_char(&self, t: &[char], i: usize, kind: char, target: char, n: usize) -> Option<Motion> {
        let (s, e) = (ls(t, i), le(t, i));
        let mut p = i;
        for _ in 0..n {
            match kind {
                'f' | 't' => {
                    p = (p + 1..e).find(|&k| t[k] == target)?;
                }
                _ => {
                    p = (s..p).rev().find(|&k| t[k] == target)?;
                }
            }
        }
        let p = match kind {
            't' => p.saturating_sub(1),
            'T' => p + 1,
            _ => p,
        };
        Some(Motion { target: p, linewise: false, inclusive: matches!(kind, 'f' | 't') })
    }

    fn finish_motion(&self, v: &mut Vim, t: &[char], i: usize, mo: Motion, key: char) {
        if let Some(op) = v.op {
            let (lo, hi) = (i.min(mo.target), i.max(mo.target));
            let end = if mo.inclusive { hi + 1 } else { hi };
            // `cw` behaves like `ce`
            let (lo, end) = if op == 'c' && matches!(key, 'w' | 'W') && !mo.linewise && t.get(i).is_some_and(|c| !c.is_whitespace()) {
                let big = key == 'W';
                let cl = class(t[i], big);
                let mut e = i;
                while e + 1 < t.len() && t[e + 1] != '\n' && class(t[e + 1], big) == cl {
                    e += 1;
                }
                (i, e + 1)
            } else {
                (lo, end)
            };
            self.operate(v, op, lo, end, mo.linewise);
            return;
        }
        if matches!(v.mode, Mode::Visual | Mode::VisualLine) {
            v.vcur = mo.target.min(t.len().saturating_sub(1));
            if !matches!(key, 'j' | 'k') {
                v.want_col = None;
            } else if v.want_col.is_none() {
                v.want_col = Some(i - ls(t, i));
            }
            self.show_selection(v, t);
            return;
        }
        if matches!(key, 'j' | 'k') {
            if v.want_col.is_none() {
                v.want_col = Some(i - ls(t, i));
            }
        } else {
            v.want_col = None;
        }
        self.vset(clamp_normal(t, mo.target));
    }

    fn text_object(&self, v: &mut Vim, t: &[char], i: usize, kind: char, ch: char) {
        let range = object_range(t, i, kind, ch);
        let Some((s, mut e)) = range else {
            v.op = None;
            return;
        };
        if let Some(op) = v.op {
            // `ci{` on a multi-line block keeps an empty line to type on
            if op == 'c' && kind == 'i' && e > s && t[e - 1] == '\n' && matches!(ch, '{' | '}' | 'B' | '(' | ')' | 'b' | '[' | ']' | '<' | '>') {
                e -= 1;
            }
            self.operate(v, op, s, e, false);
        } else if matches!(v.mode, Mode::Visual | Mode::VisualLine) && e > s {
            v.anchor = s;
            v.vcur = e - 1;
            self.show_selection(v, t);
        }
    }

    fn vim_step(&self, v: &mut Vim, ch: char) {
        let t = self.vtext();
        let visual = matches!(v.mode, Mode::Visual | Mode::VisualLine);
        let i = if visual { v.vcur } else { self.vpos() };

        // two-key sequences
        if let Some(a) = v.awaiting.take() {
            let n = v.count.parse::<usize>().unwrap_or(1).max(1);
            if a == 'r' {
                let e = le(&t, i);
                if i + n <= e && !visual {
                    let repl: String = std::iter::repeat(ch).take(n).collect();
                    self.vdelete(i, i + n);
                    self.vinsert(i, &repl);
                    self.vset(i + n - 1);
                }
                v.count.clear();
            } else {
                let total = v.op_count.max(1) * n;
                if let Some(mo) = self.find_char(&t, i, a, ch, total) {
                    self.finish_motion(v, &t, i, mo, a);
                } else {
                    v.op = None;
                }
                v.count.clear();
            }
            return;
        }
        if v.g {
            v.g = false;
            if ch == 'g' {
                let n = v.count.parse::<usize>().unwrap_or(0);
                if let Some(mo) = self.motion(v, &t, i, 'g', n.max(1), n > 0, v.op.is_some()) {
                    self.finish_motion(v, &t, i, mo, 'g');
                }
            }
            v.count.clear();
            return;
        }
        if let Some(kind) = v.obj.take() {
            self.text_object(v, &t, i, kind, ch);
            v.count.clear();
            return;
        }
        if ch.is_ascii_digit() && (ch != '0' || !v.count.is_empty()) {
            v.count.push(ch);
            return;
        }
        let has_count = !v.count.is_empty();
        let n = v.count.parse::<usize>().unwrap_or(1).max(1);

        // operators (and their doubled forms)
        if matches!(ch, 'd' | 'c' | 'y') {
            if visual {
                let (lo, hi) = (v.anchor.min(v.vcur), v.anchor.max(v.vcur));
                let line = v.mode == Mode::VisualLine;
                self.operate(v, ch, lo, if line { hi } else { hi + 1 }, line);
                return;
            }
            if v.op == Some(ch) {
                let total = v.op_count.max(1) * n;
                let last = last_line(&t);
                let cur = line_no(&t, i);
                let end_line = (cur + total - 1).min(last);
                let end_off = line_start_of(&t, end_line);
                self.operate(v, ch, i, end_off.max(i), true);
                return;
            }
            v.op = Some(ch);
            v.op_count = n;
            v.count.clear();
            return;
        }
        if (v.op.is_some() || visual) && matches!(ch, 'i' | 'a') {
            v.obj = Some(ch);
            return;
        }

        // motions
        if matches!(ch, 'n' | 'N') {
            // re-arm the highlight for the last search
            let mut f = self.find.borrow_mut();
            f.pattern = f.last.clone();
            f.whole = f.last_whole;
            f.active = !f.pattern.is_empty();
            drop(f);
            self.refresh_search_tags();
        }
        if matches!(ch, '*' | '#') && !visual {
            // search for the word under the cursor
            if i < t.len() && class(t[i], false) == 1 {
                let (mut s, mut e) = (i, i);
                while s > 0 && class(t[s - 1], false) == 1 {
                    s -= 1;
                }
                while e < t.len() && class(t[e], false) == 1 {
                    e += 1;
                }
                let word: String = t[s..e].iter().collect();
                let forward = ch == '*';
                {
                    let mut f = self.find.borrow_mut();
                    f.pattern = word.clone();
                    f.last = word.clone();
                    f.whole = true;
                    f.last_whole = true;
                    f.forward = forward;
                    f.last_forward = forward;
                    f.active = true;
                }
                self.refresh_search_tags();
                let mut p = s;
                let mut ok = true;
                for _ in 0..n {
                    match self.find_target(&t, p, !forward, &word, true) {
                        Some(x) => p = x,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                if ok {
                    self.finish_motion(v, &t, i, Motion { target: p, linewise: false, inclusive: false }, 'n');
                }
            }
            v.count.clear();
            return;
        }
        if matches!(ch, 'h' | 'j' | 'k' | 'l' | 'w' | 'W' | 'b' | 'B' | 'e' | 'E' | '0' | '^' | '$' | 'G' | '{' | '}' | 'n' | 'N') {
            let total = if v.op.is_some() { v.op_count.max(1) * n } else { n };
            let counted = has_count || v.op_count > 1;
            if let Some(mo) = self.motion(v, &t, i, ch, total, counted, v.op.is_some()) {
                self.finish_motion(v, &t, i, mo, ch);
            } else {
                v.op = None;
            }
            v.count.clear();
            return;
        }
        if ch == 'g' {
            v.g = true;
            return;
        }
        if matches!(ch, 'f' | 't' | 'F' | 'T') {
            v.awaiting = Some(ch);
            return;
        }

        v.op = None;
        v.count.clear();
        let (lend, lstart) = (le(&t, i), ls(&t, i));
        match ch {
            'i' => v.mode = Mode::Insert,
            'a' => {
                if lend > lstart {
                    self.vset((i + 1).min(lend));
                }
                v.mode = Mode::Insert;
            }
            'I' => {
                self.vset(first_nonblank(&t, i));
                v.mode = Mode::Insert;
            }
            'A' => {
                self.vset(lend);
                v.mode = Mode::Insert;
            }
            'o' if !visual => {
                self.vinsert(lend, "\n");
                self.vset(lend + 1);
                v.mode = Mode::Insert;
            }
            'O' if !visual => {
                self.vinsert(lstart, "\n");
                self.vset(lstart);
                v.mode = Mode::Insert;
            }
            'v' | 'V' => {
                let target = if ch == 'v' { Mode::Visual } else { Mode::VisualLine };
                if v.mode == target {
                    self.vim_to_normal(v);
                } else {
                    if !visual {
                        v.anchor = i;
                        v.vcur = i;
                    }
                    v.mode = target;
                    self.show_selection(v, &t);
                }
            }
            'x' | 'X' | 's' | 'D' | 'C' | 'S' | 'Y' if !visual => match ch {
                'x' => self.operate(v, 'd', i, (i + n).min(lend), false),
                'X' => self.operate(v, 'd', i.saturating_sub(n).max(lstart), i, false),
                's' => self.operate(v, 'c', i, (i + n).min(lend), false),
                'D' => self.operate(v, 'd', i, lend, false),
                'C' => self.operate(v, 'c', i, lend, false),
                'S' => self.operate(v, 'c', i, i, true),
                _ => self.operate(v, 'y', i, i, true),
            },
            'x' | 's' | 'X' | 'D' | 'C' | 'S' | 'Y' if visual => {
                let (lo, hi) = (v.anchor.min(v.vcur), v.anchor.max(v.vcur));
                let line = v.mode == Mode::VisualLine || matches!(ch, 'X' | 'D' | 'S' | 'C' | 'Y');
                let op = match ch {
                    's' | 'C' | 'S' => 'c',
                    'Y' => 'y',
                    _ => 'd',
                };
                self.operate(v, op, lo, if line { hi } else { hi + 1 }, line);
            }
            'p' | 'P' => {
                if v.reg.is_empty() {
                    return;
                }
                let reg = v.reg.clone();
                if v.reg_line {
                    let body = reg.trim_end_matches('\n');
                    for _ in 0..n {
                        let t = self.vtext();
                        if ch == 'p' {
                            let e = le(&t, i);
                            if e >= t.len() {
                                self.vinsert(e, &format!("\n{body}"));
                            } else {
                                self.vinsert(e + 1, &format!("{body}\n"));
                            }
                        } else {
                            self.vinsert(ls(&t, i), &format!("{body}\n"));
                        }
                    }
                    let t = self.vtext();
                    let line = if ch == 'p' { line_no(&t, i) + 1 } else { line_no(&t, i) };
                    self.vset(first_nonblank(&t, line_start_of(&t, line)));
                } else {
                    let at = if ch == 'p' && lend > lstart { (i + 1).min(lend) } else { i };
                    let rep: String = std::iter::repeat(reg.as_str()).take(n).collect();
                    self.vinsert(at, &rep);
                    let t = self.vtext();
                    self.vset(clamp_normal(&t, at + rep.chars().count().saturating_sub(1)));
                }
            }
            '/' | '?' if !visual => self.find_open(ch == '/'),
            'u' => self.buffer.undo(),
            'J' => {
                for _ in 0..n.max(2) - 1 {
                    let t = self.vtext();
                    let e = le(&t, i);
                    if e >= t.len() {
                        break;
                    }
                    let mut k = e + 1;
                    while k < t.len() && matches!(t[k], ' ' | '\t') {
                        k += 1;
                    }
                    let sep = if t.get(k).is_none_or(|c| *c == '\n') || e == lstart || t[e - 1] == ' ' { "" } else { " " };
                    self.vdelete(e, k);
                    self.vinsert(e, sep);
                    self.vset(e);
                }
            }
            'r' if !visual => v.awaiting = Some('r'),
            '~' if !visual => {
                let mut p = i;
                for _ in 0..n {
                    let t = self.vtext();
                    if p >= le(&t, p) {
                        break;
                    }
                    let c = t[p];
                    let sw: String = if c.is_uppercase() { c.to_lowercase().collect() } else { c.to_uppercase().collect() };
                    self.vdelete(p, p + 1);
                    self.vinsert(p, &sw);
                    p += 1;
                }
                let t = self.vtext();
                self.vset(clamp_normal(&t, p));
            }
            'o' if visual => {
                std::mem::swap(&mut v.anchor, &mut v.vcur);
                self.show_selection(v, &t);
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------- search

/// Every occurrence of `pat` as char ranges. Case-insensitive unless the pattern has an uppercase
/// letter (Vim's "smartcase"); `whole` requires word boundaries around the match.
fn find_all(t: &[char], pat: &str, whole: bool) -> Vec<(usize, usize)> {
    let p: Vec<char> = pat.chars().collect();
    if p.is_empty() || t.len() < p.len() {
        return vec![];
    }
    let sensitive = p.iter().any(|c| c.is_uppercase());
    let norm = |c: char| if sensitive { c } else { c.to_lowercase().next().unwrap_or(c) };
    let pl: Vec<char> = p.iter().map(|c| norm(*c)).collect();
    let tl: Vec<char> = t.iter().map(|c| norm(*c)).collect();
    let wc = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut i = 0;
    while i + pl.len() <= tl.len() {
        if tl[i..i + pl.len()] == pl[..] {
            let e = i + pl.len();
            if !whole || ((i == 0 || !wc(t[i - 1])) && (e >= t.len() || !wc(t[e]))) {
                out.push((i, e));
                i = e;
                continue;
            }
        }
        i += 1;
    }
    out
}

impl Ui {
    /// Start of the next match after (or, backwards, before) `i`, wrapping around.
    fn find_target(&self, t: &[char], i: usize, backward: bool, pat: &str, whole: bool) -> Option<usize> {
        let m = find_all(t, pat, whole);
        if backward {
            m.iter().rev().find(|(s, _)| *s < i).or(m.last()).map(|(s, _)| *s)
        } else {
            m.iter().find(|(s, _)| *s > i).or(m.first()).map(|(s, _)| *s)
        }
    }

    /// (Re)paint the highlight of every match of the active search.
    pub fn refresh_search_tags(&self) {
        let (pat, whole, active) = {
            let f = self.find.borrow();
            (f.pattern.clone(), f.whole, f.active)
        };
        let mut ranges = Vec::new();
        if active && !pat.is_empty() {
            let t = self.vtext();
            ranges = find_all(&t, &pat, whole).into_iter().map(|(a, b)| (a as i32, b as i32)).collect();
        }
        crate::markdown::sync_tag(&self.buffer, "searchmatch", ranges);
    }

    /// Called after every restyle (which wipes all tags).
    pub fn apply_search(&self) {
        if self.find.borrow().active {
            self.refresh_search_tags();
        }
    }

    pub fn find_clear(&self) {
        let was = std::mem::replace(&mut self.find.borrow_mut().active, false);
        if was {
            self.refresh_search_tags();
        }
    }

    pub fn find_open(&self, forward: bool) {
        let origin = self.vpos();
        {
            let mut f = self.find.borrow_mut();
            f.forward = forward;
            f.origin = origin;
        }
        self.find_label.set_text(if forward { "/" } else { "?" });
        self.find_count.set_text("");
        self.find_entry.set_text("");
        self.find_bar.set_visible(true);
        self.find_entry.grab_focus();
    }

    fn update_find_count(&self, t: &[char]) {
        let (pat, whole) = {
            let f = self.find.borrow();
            (f.pattern.clone(), f.whole)
        };
        let m = find_all(t, &pat, whole);
        if m.is_empty() {
            self.find_count.set_text("No matches");
            return;
        }
        let cur = self.vpos();
        let idx = m.iter().position(|(s, e)| cur >= *s && cur < *e).map_or_else(|| m.iter().filter(|(s, _)| *s <= cur).count(), |p| p + 1);
        self.find_count.set_text(&format!("{}/{}", idx.max(1), m.len()));
    }

    /// Incremental search: jump to the first match while the pattern is typed.
    pub fn find_changed(&self, text: &str) {
        let (origin, forward) = {
            let mut f = self.find.borrow_mut();
            f.pattern = text.to_string();
            f.whole = false;
            f.active = !text.is_empty();
            (f.origin, f.forward)
        };
        self.refresh_search_tags();
        let t = self.vtext();
        if text.is_empty() {
            self.vset(clamp_normal(&t, origin));
            self.find_count.set_text("");
            return;
        }
        if let Some(p) = self.find_target(&t, origin, !forward, text, false) {
            self.vset(clamp_normal(&t, p));
        }
        self.update_find_count(&t);
    }

    /// Enter: keep the cursor on the match and remember the search for n / N.
    pub fn find_commit(&self) {
        let text = self.find_entry.text().to_string();
        let t = self.vtext();
        if text.is_empty() {
            // an empty search repeats the previous one
            let (last, whole, fwd, origin) = {
                let f = self.find.borrow();
                (f.last.clone(), f.last_whole, f.forward, f.origin)
            };
            if last.is_empty() {
                return self.find_cancel();
            }
            if let Some(p) = self.find_target(&t, origin, !fwd, &last, whole) {
                self.vset(clamp_normal(&t, p));
            }
            let mut f = self.find.borrow_mut();
            f.pattern = last;
            f.whole = whole;
            f.active = true;
        } else {
            let mut f = self.find.borrow_mut();
            f.last = text;
            f.last_whole = false;
            f.last_forward = f.forward;
        }
        self.find_bar.set_visible(false);
        self.refresh_search_tags();
        self.view.grab_focus();
    }

    /// Escape: back to where the search started, no highlight.
    pub fn find_cancel(&self) {
        let origin = {
            let mut f = self.find.borrow_mut();
            f.active = false;
            f.origin
        };
        self.find_bar.set_visible(false);
        self.refresh_search_tags();
        let t = self.vtext();
        self.vset(clamp_normal(&t, origin));
        self.view.grab_focus();
    }
}

#[cfg(test)]
mod object_tests {
    use super::object_range;

    fn pick(src: &str, at: usize, kind: char, ch: char) -> Option<String> {
        let t: Vec<char> = src.chars().collect();
        object_range(&t, at, kind, ch).map(|(s, e)| t[s..e].iter().collect())
    }

    #[test]
    fn brackets() {
        assert_eq!(pick("f(a, (b), c)", 3, 'i', '(').as_deref(), Some("a, (b), c"));
        assert_eq!(pick("f(a, (b), c)", 7, 'i', '(').as_deref(), Some("b"));
        assert_eq!(pick("f(a, (b), c)", 1, 'a', 'b').as_deref(), Some("(a, (b), c)"));
        assert_eq!(pick("f(a, (b), c)", 11, 'i', ')').as_deref(), Some("a, (b), c"));
        assert_eq!(pick("x [1, 2] y", 4, 'i', '[').as_deref(), Some("1, 2"));
        assert_eq!(pick("no brackets", 3, 'i', '(').as_deref(), None);
    }

    #[test]
    fn multiline_block() {
        let src = "fn x() {\n    a;\n    b;\n}\n";
        assert_eq!(pick(src, 14, 'i', '{').as_deref(), Some("    a;\n    b;\n"));
        assert_eq!(pick(src, 14, 'a', 'B').as_deref(), Some("{\n    a;\n    b;\n}"));
    }

    #[test]
    fn quotes() {
        assert_eq!(pick("say \"hi there\" now", 7, 'i', '"').as_deref(), Some("hi there"));
        assert_eq!(pick("say \"hi there\" now", 7, 'a', '"').as_deref(), Some("\"hi there\" "));
        assert_eq!(pick("say \"hi\" 'x'", 0, 'i', '"').as_deref(), Some("hi"));
    }
}
