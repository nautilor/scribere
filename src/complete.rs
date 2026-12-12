//! Inline completion popup (slash commands, `:emoji:`, `[[note links]]`) and the
//! floating formatting toolbar shown on text selection.

use crate::emoji::EMOJI;
use crate::{format, icon, images, Ui};
use adw::prelude::*;
use gtk::{gdk, glib, pango};
use std::{rc::Rc, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Slash,
    Emoji,
    Note,
    Image,
}

#[derive(Clone)]
pub struct Item {
    pub label: String,
    pub hint: String,
    /// Replaces the typed trigger text.
    pub text: String,
    /// Put the cursor this many characters before the end of `text`.
    pub back: i32,
    /// Swallow this text if it directly follows the cursor (auto-closed `]]`).
    pub swallow: &'static str,
}

pub struct Comp {
    pub kind: Kind,
    /// Char offset of the trigger (`/`, `:` or `[[`).
    pub start: i32,
    pub items: Vec<Item>,
    pub selected: usize,
    pub query_len: usize,
}

fn item(label: &str, hint: &str, text: &str, back: i32) -> Item {
    Item { label: label.into(), hint: hint.into(), text: text.into(), back, swallow: "" }
}

fn slash_items() -> Vec<Item> {
    vec![
        item("Heading 1", "#", "# ", 0),
        item("Heading 2", "##", "## ", 0),
        item("Heading 3", "###", "### ", 0),
        item("Bulleted list", "-", "- ", 0),
        item("Numbered list", "1.", "1. ", 0),
        item("Task list", "- [ ]", "- [ ] ", 0),
        item("Quote", ">", "> ", 0),
        item("Code block", "```", "```\n\n```", 4),
        item("Divider", "---", "---\n", 0),
        item("Table", "| |", "| Column | Column |\n| ------ | ------ |\n|        |        |\n", 0),
        item("Image", "![]()", "![]()", 1),
        item("Math block (LaTeX)", "$$", "$$\n\n$$", 3),
        item("Inline math (LaTeX)", "$", "$$", 1),
        item("Note link", "[[ ]]", "[[]]", 2),
        item("Alert: Note", "[!NOTE]", "> [!NOTE]\n> ", 0),
        item("Alert: Tip", "[!TIP]", "> [!TIP]\n> ", 0),
        item("Alert: Important", "[!IMPORTANT]", "> [!IMPORTANT]\n> ", 0),
        item("Alert: Warning", "[!WARNING]", "> [!WARNING]\n> ", 0),
        item("Alert: Caution", "[!CAUTION]", "> [!CAUTION]\n> ", 0),
    ]
}

impl Ui {
    pub fn comp_visible(&self) -> bool {
        self.comp.borrow().is_some()
    }

    pub fn comp_hide(&self) {
        *self.comp.borrow_mut() = None;
        if self.comp_pop.is_visible() {
            self.comp_pop.popdown();
        }
    }

    pub fn comp_dismiss(&self) {
        if let Some(c) = self.comp.borrow().as_ref() {
            self.dismissed.set(c.start);
            self.dismissed_len.set(c.query_len);
        }
        self.comp_hide();
    }

    /// Look at the text before the cursor and open/update/close the popup.
    pub fn update_completion(self: &Rc<Self>) {
        if self.accepting.get() || self.loading.get() || self.suppress.get() || self.mode.get() == crate::chrome::ViewMode::Preview {
            return;
        }
        let buf = &self.buffer;
        if buf.selection_bounds().is_some() {
            return self.comp_hide();
        }
        let cursor = buf.iter_at_mark(&buf.get_insert());
        let mut ls = cursor;
        ls.set_line_offset(0);
        let prefix = buf.text(&ls, &cursor, false).to_string();
        let here = cursor.offset();

        // "/query" as the first thing on a line
        let slash = {
            let t = prefix.trim_start();
            t.strip_prefix('/')
                .filter(|rest| rest.chars().count() <= 24 && !rest.contains("  "))
                .map(|rest| (Kind::Slash, here - t.chars().count() as i32, rest.to_lowercase()))
        };
        let found: Option<(Kind, i32, String)> = slash
        .or_else(|| {
            // ![alt](image path
            let a = prefix.rfind("![")?;
            let b = a + prefix[a..].find("](")? + 2;
            let q = &prefix[b..];
            (!q.contains(')') && q.chars().count() <= 60)
                .then(|| (Kind::Image, here - q.chars().count() as i32, q.to_lowercase()))
        })
        .or_else(|| {
            // [[note link
            let a = prefix.rfind("[[")?;
            let q = &prefix[a + 2..];
            (!q.contains("]]") && q.chars().count() <= 60).then(|| (Kind::Note, here - prefix[a..].chars().count() as i32, q.to_string()))
        })
        .or_else(|| {
            // :emoji
            let a = prefix.rfind(':')?;
            let q = &prefix[a + 1..];
            let before_ok = prefix[..a].chars().last().is_none_or(char::is_whitespace);
            (before_ok && q.chars().count() >= 2 && q.chars().all(|c| c.is_ascii_alphanumeric() || "_+-".contains(c)))
                .then(|| (Kind::Emoji, here - 1 - q.chars().count() as i32, q.to_lowercase()))
        });

        let Some((kind, start, query)) = found else {
            self.dismissed.set(-1);
            return self.comp_hide();
        };
        let query_len = query.chars().count();
        if self.dismissed.get() == start && self.dismissed_len.get() == query_len {
            return self.comp_hide();
        }
        self.dismissed.set(-1);
        let items = self.completion_items(kind, &query);
        if items.is_empty() {
            return self.comp_hide();
        }
        let selected = match self.comp.borrow().as_ref() {
            Some(c) if c.kind == kind && c.start == start => c.selected.min(items.len() - 1),
            _ => 0,
        };
        *self.comp.borrow_mut() = Some(Comp { kind, start, items, selected, query_len });
        self.render_comp();
        self.position_popover(&self.comp_pop, start, gtk::PositionType::Bottom);
        if !self.comp_pop.is_visible() {
            self.comp_pop.popup();
        }
    }

    fn completion_items(&self, kind: Kind, q: &str) -> Vec<Item> {
        match kind {
            Kind::Slash => slash_items()
                .into_iter()
                .filter(|i| q.is_empty() || i.label.to_lowercase().contains(q) || i.hint.contains(q))
                .collect(),
            Kind::Emoji => {
                let mut v: Vec<_> = EMOJI.iter().filter(|(n, _)| n.contains(q)).collect();
                v.sort_by_key(|(n, _)| !n.starts_with(q));
                v.into_iter()
                    .take(8)
                    .map(|(n, e)| Item { label: format!("{e}  {n}"), hint: String::new(), text: e.to_string(), back: 0, swallow: "" })
                    .collect()
            }
            Kind::Image => {
                let ql = q.trim_start_matches("images/").to_lowercase();
                images::list()
                    .into_iter()
                    .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().to_string()))
                    .filter(|n| ql.is_empty() || n.to_lowercase().contains(&ql))
                    .take(8)
                    .map(|n| {
                        let enc = glib::uri_escape_string(&n, None::<&str>, true);
                        Item { label: n, hint: "image".into(), text: format!("images/{enc})"), back: 0, swallow: ")" }
                    })
                    .collect()
            }
            Kind::Note => {
                let ql = q.to_lowercase();
                let current = self.current.borrow().clone();
                let notes = self.notes.borrow();
                let mut v: Vec<Item> = notes
                    .iter()
                    .filter(|n| Some(&n.id) != current.as_ref() && (ql.is_empty() || n.title.to_lowercase().contains(&ql)))
                    .take(8)
                    .map(|n| Item { label: n.title.clone(), hint: String::new(), text: format!("[[{}]]", n.title), back: 0, swallow: "]]" })
                    .collect();
                let t = q.trim();
                if !t.is_empty() && !notes.iter().any(|n| n.title.eq_ignore_ascii_case(t)) {
                    v.push(Item {
                        label: format!("Create \u{201c}{t}\u{201d}"),
                        hint: "new".into(),
                        text: format!("[[{t}]]"),
                        back: 0,
                        swallow: "]]",
                    });
                }
                v
            }
        }
    }

    fn render_comp(&self) {
        while let Some(c) = self.comp_list.first_child() {
            self.comp_list.remove(&c);
        }
        let comp = self.comp.borrow();
        let Some(c) = comp.as_ref() else { return };
        for it in &c.items {
            let row = gtk::Box::builder().spacing(16).build();
            row.append(&gtk::Label::builder().label(&it.label).xalign(0.0).hexpand(true).ellipsize(pango::EllipsizeMode::End).build());
            row.append(&gtk::Label::builder().label(&it.hint).css_classes(["comp-hint"]).build());
            let r = gtk::ListBoxRow::builder().child(&row).focusable(false).build();
            self.comp_list.append(&r);
        }
        if let Some(r) = self.comp_list.row_at_index(c.selected as i32) {
            self.comp_list.select_row(Some(&r));
        }
    }

    pub fn comp_move(&self, delta: i32) {
        if let Some(c) = self.comp.borrow_mut().as_mut() {
            let n = c.items.len() as i32;
            c.selected = (c.selected as i32 + delta).rem_euclid(n) as usize;
        }
        let sel = self.comp.borrow().as_ref().map(|c| c.selected as i32);
        if let Some(r) = sel.and_then(|i| self.comp_list.row_at_index(i)) {
            self.comp_list.select_row(Some(&r));
            self.comp_scroll_to(&r);
        }
    }

    /// Keep the selected row inside the popup's visible area.
    fn comp_scroll_to(&self, row: &gtk::ListBoxRow) {
        let Some(sw) = self.comp_list.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() else { return };
        let Some(b) = row.compute_bounds(&self.comp_list) else { return };
        let adj = sw.vadjustment();
        let (top, bottom) = (b.y() as f64, (b.y() + b.height()) as f64);
        if top < adj.value() {
            adj.set_value(top);
        } else if bottom > adj.value() + adj.page_size() {
            adj.set_value(bottom - adj.page_size());
        }
    }

    pub fn comp_accept_at(self: &Rc<Self>, index: Option<usize>) {
        let picked = self.comp.borrow().as_ref().and_then(|c| {
            let i = index.unwrap_or(c.selected);
            c.items.get(i).cloned().map(|it| (c.start, it))
        });
        let Some((start, it)) = picked else { return };
        self.accepting.set(true);
        let buf = &self.buffer;
        let cursor = buf.iter_at_mark(&buf.get_insert());
        let mut s = buf.iter_at_offset(start);
        let mut e = cursor;
        if !it.swallow.is_empty() {
            let mut tail = e;
            tail.forward_chars(it.swallow.chars().count() as i32);
            if buf.text(&e, &tail, false) == it.swallow {
                e = tail;
            }
        }
        // one atomic edit (see replace_range): fresh iterators, a single restyle afterwards
        let (so, eo) = (s.offset(), e.offset());
        self.suppress.set(true);
        buf.begin_user_action();
        buf.delete(&mut s, &mut e);
        let mut at = buf.iter_at_offset(so);
        buf.insert(&mut at, &it.text);
        let end = so + it.text.chars().count() as i32;
        let _ = eo;
        buf.place_cursor(&buf.iter_at_offset(end - it.back));
        buf.end_user_action();
        self.suppress.set(false);
        let ui = self.clone();
        glib::idle_add_local_once(move || ui.on_changed());
        self.comp_hide();
        self.accepting.set(false);
        self.view.grab_focus();
        self.update_completion(); // e.g. "[[" opens the note picker straight away
    }

    pub fn comp_accept(self: &Rc<Self>) {
        self.comp_accept_at(None);
    }

    /// Anchor a popover to the text at `offset`.
    pub fn position_popover(&self, pop: &gtk::Popover, offset: i32, pos: gtk::PositionType) {
        let it = self.buffer.iter_at_offset(offset);
        let r = self.view.iter_location(&it);
        let (x, y) = self.view.buffer_to_window_coords(gtk::TextWindowType::Widget, r.x(), r.y());
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x, y, 1, r.height().max(1))));
        pop.set_position(pos);
    }

    /// Show the formatting toolbar above a text selection (debounced by the caller).
    pub fn update_sel_toolbar(&self) {
        match self.buffer.selection_bounds() {
            Some((s, _)) if self.mode.get() != crate::chrome::ViewMode::Preview && !self.comp_visible() && !self.vim_on.get() => {
                self.position_popover(&self.sel_pop, s.offset(), gtk::PositionType::Top);
                self.sel_pop.popup();
            }
            _ => self.sel_pop.popdown(),
        }
    }

    pub fn schedule_sel_toolbar(self: &Rc<Self>) {
        if let Some(src) = self.sel_timer.borrow_mut().take() {
            src.remove();
        }
        if self.buffer.selection_bounds().is_none() {
            return self.sel_pop.popdown();
        }
        let ui = self.clone();
        let src = glib::timeout_add_local_once(Duration::from_millis(350), move || {
            ui.sel_timer.borrow_mut().take();
            ui.update_sel_toolbar();
        });
        *self.sel_timer.borrow_mut() = Some(src);
    }
}

/// Build the (parentless) completion popover: returns it with its list.
pub fn build_completion_popover() -> (gtk::Popover, gtk::ListBox) {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["comp-list"])
        .focusable(false)
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .child(&list)
        .propagate_natural_height(true)
        .max_content_height(280)
        .min_content_width(320)
        .width_request(320)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .focusable(false)
        .build();
    let pop = gtk::Popover::builder()
        .child(&scroll)
        .autohide(false)
        .has_arrow(false)
        .focusable(false)
        .css_classes(["m3-popover", "completion"])
        .build();
    (pop, list)
}

/// Floating toolbar for the current selection.
pub fn build_sel_toolbar(buffer: &gtk::TextBuffer) -> gtk::Popover {
    let row = gtk::Box::builder().spacing(2).css_classes(["fmt-group"]).build();
    let add = |glyph: char, fallback: &str, tip: &str, f: Box<dyn Fn(&gtk::TextBuffer)>| {
        let b = gtk::Button::builder().child(&icon(glyph, fallback)).tooltip_text(tip).css_classes(["fmt-btn"]).build();
        b.set_focus_on_click(false);
        b.set_focusable(false);
        let buf = buffer.clone();
        b.connect_clicked(move |_| f(&buf));
        row.append(&b);
    };
    add('\u{F0264}', "format-text-bold-symbolic", "Bold", Box::new(|b| format::wrap(b, "**", "**", "bold")));
    add('\u{F0277}', "format-text-italic-symbolic", "Italic", Box::new(|b| format::wrap(b, "*", "*", "italic")));
    add('\u{F0280}', "format-text-strikethrough-symbolic", "Strikethrough", Box::new(|b| format::wrap(b, "~~", "~~", "text")));
    add('\u{F0174}', "utilities-terminal-symbolic", "Inline code", Box::new(|b| format::wrap(b, "`", "`", "code")));
    add('\u{F0337}', "insert-link-symbolic", "Link", Box::new(|b| format::wrap(b, "[", "](https://)", "text")));
    add('\u{F0E31}', "document-edit-symbolic", "Highlight", Box::new(|b| format::wrap(b, "<mark>", "</mark>", "text")));
    add('\u{F026B}', "format-text-larger-symbolic", "Heading", Box::new(|b| format::toggle_prefix(b, "## ")));
    add('\u{F0279}', "view-list-symbolic", "List", Box::new(|b| format::toggle_prefix(b, "- ")));
    add('\u{F0756}', "object-select-symbolic", "Task list", Box::new(|b| format::toggle_prefix(b, "- [ ] ")));
    add('\u{F0757}', "format-indent-more-symbolic", "Quote", Box::new(|b| format::toggle_prefix(b, "> ")));
    gtk::Popover::builder()
        .child(&row)
        .autohide(false)
        .has_arrow(false)
        .focusable(false)
        .css_classes(["m3-popover", "sel-toolbar"])
        .build()
}
