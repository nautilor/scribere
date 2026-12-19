//! View modes (edit / split / preview), the rendered preview pane, and note navigation helpers.

use crate::preview::{self, LinkTarget};
use crate::{store, Ui};
use gtk::{cairo, gio, glib, prelude::*};
use std::{rc::Rc, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewMode {
    Edit,
    Split,
    Preview,
}

impl ViewMode {
    pub fn key(self) -> &'static str {
        match self {
            ViewMode::Edit => "edit",
            ViewMode::Split => "split",
            ViewMode::Preview => "preview",
        }
    }
    pub fn from_key(k: &str) -> ViewMode {
        match k {
            "split" => ViewMode::Split,
            "preview" => ViewMode::Preview,
            _ => ViewMode::Edit,
        }
    }
    fn index(self) -> usize {
        self as usize
    }
}

impl Ui {
    pub fn set_mode(self: &Rc<Self>, mode: ViewMode) {
        self.mode.set(mode);
        self.editor_scroll.set_visible(mode != ViewMode::Preview);
        self.preview_scroll.set_visible(mode != ViewMode::Edit);
        for (i, b) in self.mode_btns.iter().enumerate() {
            b.set_active(i == mode.index());
        }
        if mode != ViewMode::Edit {
            self.render_preview();
        }
        if mode == ViewMode::Edit {
            self.view.grab_focus();
        }
        self.save_settings();
    }

    /// Toggle between `mode` and plain editing (used by Ctrl+E / Ctrl+P).
    pub fn toggle_mode(self: &Rc<Self>, mode: ViewMode) {
        self.set_mode(if self.mode.get() == mode { ViewMode::Edit } else { mode });
    }

    pub fn schedule_preview(self: &Rc<Self>) {
        if self.mode.get() == ViewMode::Edit {
            return;
        }
        if let Some(src) = self.preview_timer.borrow_mut().take() {
            src.remove();
        }
        let ui = self.clone();
        let src = glib::timeout_add_local_once(Duration::from_millis(120), move || {
            ui.preview_timer.borrow_mut().take();
            ui.render_preview();
        });
        *self.preview_timer.borrow_mut() = Some(src);
    }

    pub fn render_preview(self: &Rc<Self>) {
        if self.mode.get() == ViewMode::Edit {
            return;
        }
        let (s, e) = self.buffer.bounds();
        let text = self.buffer.text(&s, &e, false).to_string();
        let adj = self.preview_scroll.vadjustment();
        let keep = adj.value();
        let ui = self.clone();
        let toggle: Rc<dyn Fn(i32, bool)> = Rc::new(move |off, checked| {
            // `off` is the char offset of "[": flip the character after it
            ui.replace_range(off + 1, off + 2, if checked { "x" } else { " " });
        });
        let ui = self.clone();
        let commit: crate::table::Commit = Rc::new(move |(a, b), t| ui.replace_range(a, b, t));
        *self.preview_links.borrow_mut() = preview::render(&self.preview_view, &text, toggle, commit);
        preview::apply_theme(&self.preview_view);
        glib::idle_add_local_once(move || adj.set_value(keep));
    }

    /// Click in the preview: follow a link under the pointer.
    pub fn preview_click(self: &Rc<Self>, x: f64, y: f64) {
        let (bx, by) = self.preview_view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let Some(iter) = self.preview_view.iter_at_location(bx, by) else { return };
        let off = iter.offset();
        let target = self
            .preview_links
            .borrow()
            .iter()
            .find(|l| off >= l.start && off < l.end)
            .map(|l| match &l.target {
                LinkTarget::Url(u) => LinkTarget::Url(u.clone()),
                LinkTarget::Note(n) => LinkTarget::Note(n.clone()),
            });
        match target {
            Some(LinkTarget::Url(u)) => {
                let _ = gio::AppInfo::launch_default_for_uri(&u, gio::AppLaunchContext::NONE);
            }
            Some(LinkTarget::Note(t)) => self.open_note_by_title(&t),
            None => {}
        }
    }

    /// Open a note, switching workspace first if it is hidden by the current view.
    pub fn open_note(self: &Rc<Self>, id: &str) {
        let found = self.notes.borrow().iter().find(|n| n.id == id).cloned();
        let Some(note) = found else { return };
        let sel = self.selected_ws.borrow().clone();
        if sel.is_some() && sel != note.workspace {
            self.set_workspace(note.workspace.clone());
        }
        self.reveal_folder(note.folder.as_deref());
        self.select_note(id);
        self.refresh_list();
    }

    /// Follow `[[Title]]`: open the note with that title, or create it.
    pub fn open_note_by_title(self: &Rc<Self>, title: &str) {
        let title = title.trim();
        let found = self
            .notes
            .borrow()
            .iter()
            .find(|n| n.title.eq_ignore_ascii_case(title))
            .map(|n| n.id.clone());
        match found {
            Some(id) => self.open_note(&id),
            None => {
                self.flush();
                let mut note = store::create();
                note.set_text(format!("# {title}\n"));
                note.workspace = self.selected_ws.borrow().clone();
                note.folder = self.new_note_folder();
                self.reveal_folder(note.folder.as_deref());
                note.save();
                let id = note.id.clone();
                {
                    let mut notes = self.notes.borrow_mut();
                    notes.insert(0, note);
                    store::save_assignments(&notes);
                }
                self.select_note(&id);
                self.refresh_list();
                self.view.grab_focus();
            }
        }
    }
}

// ---------- editor chrome: line numbers, distraction-free, history ----------

/// Gutter that draws line numbers next to the text, following scroll and wrapping.
pub fn build_gutter(view: &gtk::TextView, relative: Rc<std::cell::Cell<bool>>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder().content_width(56).css_classes(["gutter"]).visible(false).build();
    let v = view.clone();
    area.set_draw_func(move |area, cr, w, _h| {
        let rgba = area.color();
        let buf = v.buffer();
        let vis = v.visible_rect();
        let cursor = buf.iter_at_mark(&buf.get_insert()).line();
        cr.select_font_face("monospace", cairo::FontSlant::Normal, cairo::FontWeight::Normal);
        cr.set_font_size(12.0);
        let (mut iter, _) = v.line_at_y(vis.y());
        loop {
            let (y, h) = v.line_yrange(&iter);
            if y > vis.y() + vis.height() {
                break;
            }
            // lines with hidden markup (code fences) collapse to nothing: no number, no overlap
            if h < 8 {
                if !iter.forward_line() {
                    break;
                }
                continue;
            }
            // relative mode: distance from the cursor line, the cursor line shows its real number
            let n = if relative.get() && iter.line() != cursor {
                (iter.line() - cursor).abs().to_string()
            } else {
                (iter.line() + 1).to_string()
            };
            let alpha = if iter.line() == cursor { 1.0 } else { 0.55 };
            cr.set_source_rgba(rgba.red() as f64, rgba.green() as f64, rgba.blue() as f64, alpha);
            if let Ok(ext) = cr.text_extents(&n) {
                let _ = h;
                cr.move_to(w as f64 - 12.0 - ext.width(), (y - vis.y()) as f64 + 19.0);
                let _ = cr.show_text(&n);
            }
            if !iter.forward_line() {
                break;
            }
        }
    });
    area
}

impl Ui {
    pub fn set_relative_numbers(&self, on: bool) {
        self.relative_numbers.set(on);
        self.gutter.queue_draw();
        store::save_settings(&[("relative_numbers", on.to_string())]);
    }

    pub fn set_line_numbers(self: &Rc<Self>, on: bool) {
        self.line_numbers.set(on);
        self.gutter.set_visible(on);
        self.gutter.queue_draw();
        self.save_settings();
    }

    pub fn set_focus_mode(&self, on: bool) {
        self.focus_mode.set(on);
        self.sidebar.set_visible(!on);
    }

    fn update_nav_buttons(&self) {
        let (pos, len) = (self.hist_pos.get(), self.history.borrow().len());
        self.back_btn.set_sensitive(pos > 0);
        self.fwd_btn.set_sensitive(pos + 1 < len);
    }

    /// Remember a note visit (ignored while stepping through history).
    pub fn record_history(&self, id: &str) {
        if self.navigating.get() {
            self.update_nav_buttons();
            return;
        }
        {
            let mut h = self.history.borrow_mut();
            if h.get(self.hist_pos.get()).map(String::as_str) == Some(id) {
                return;
            }
            if !h.is_empty() {
                h.truncate(self.hist_pos.get() + 1);
            }
            h.push(id.to_string());
            self.hist_pos.set(h.len() - 1);
            if h.len() > 100 {
                h.remove(0);
                self.hist_pos.set(h.len() - 1);
            }
        }
        self.update_nav_buttons();
    }

    /// Step back (-1) or forward (+1) through recently viewed notes.
    pub fn nav(self: &Rc<Self>, delta: i32) {
        loop {
            let pos = self.hist_pos.get() as i32 + delta;
            let target = {
                let h = self.history.borrow();
                if pos < 0 || pos as usize >= h.len() {
                    return;
                }
                h[pos as usize].clone()
            };
            if self.notes.borrow().iter().any(|n| n.id == target) {
                self.navigating.set(true);
                self.hist_pos.set(pos as usize);
                self.open_note(&target);
                self.navigating.set(false);
                self.update_nav_buttons();
                return;
            }
            // note was deleted: drop it from history and try the next one
            let mut h = self.history.borrow_mut();
            h.remove(pos as usize);
            if delta < 0 {
                self.hist_pos.set(self.hist_pos.get().saturating_sub(1));
            }
        }
    }

    /// Fill the "more" (⋮) popover.
    pub fn fill_more_popover(self: &Rc<Self>, pop: &gtk::Popover) {
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
        let rows: Vec<(char, &str, String, Rc<dyn Fn(&Rc<Ui>)>)> = vec![
            (
                crate::MDI_FULLSCREEN,
                "view-fullscreen-symbolic",
                format!("Distraction free  ({})", crate::keys::hint("focus-mode")),
                Rc::new(|ui: &Rc<Ui>| ui.set_focus_mode(!ui.focus_mode.get())),
            ),
            (
                '\u{F02E9}',
                "image-x-generic-symbolic",
                "Images\u{2026}".to_string(),
                Rc::new(|ui: &Rc<Ui>| ui.open_image_library()),
            ),
            (
                '\u{F0493}',
                "preferences-system-symbolic",
                format!("Settings\u{2026}  ({})", crate::keys::hint("settings")),
                Rc::new(|ui: &Rc<Ui>| ui.open_settings()),
            ),
        ];
        for (glyph, fallback, label, action) in rows {
            let (text, hint) = label.split_once("  ").unwrap_or((label.as_str(), ""));
            let content = gtk::Box::builder().spacing(10).build();
            let ic = gtk::Box::builder().width_request(20).halign(gtk::Align::Center).build();
            ic.append(&crate::icon(glyph, fallback));
            content.append(&ic);
            content.append(&gtk::Label::builder().label(text).xalign(0.0).hexpand(true).build());
            content.append(&gtk::Label::builder().label(hint.trim_matches(|c| c == '(' || c == ')')).css_classes(["comp-hint"]).build());
            let b = gtk::Button::builder().child(&content).css_classes(["ws-row"]).build();
            let (ui, pop) = (self.clone(), pop.clone());
            b.connect_clicked(move |_| {
                pop.popdown();
                action(&ui);
            });
            col.append(&b);
        }
        pop.set_child(Some(&col));
    }
}

impl Ui {
    /// "Linked from" chips: notes whose text contains `[[This note's title]]`.
    pub fn refresh_backlinks(self: &Rc<Self>) {
        while let Some(c) = self.backlinks.first_child() {
            self.backlinks.remove(&c);
        }
        let cur = self.current.borrow().clone();
        let linked: Vec<(String, String)> = match cur {
            Some(cur) => {
                let notes = self.notes.borrow();
                let title = notes.iter().find(|n| n.id == cur).map(|n| n.title.to_lowercase());
                match title {
                    Some(t) if !t.is_empty() && t != "new note" => {
                        let needle = format!("[[{t}]]");
                        notes
                            .iter()
                            .filter(|n| n.id != cur && n.text.to_lowercase().contains(&needle))
                            .take(10)
                            .map(|n| (n.id.clone(), n.title.clone()))
                            .collect()
                    }
                    _ => vec![],
                }
            }
            None => vec![],
        };
        self.backlinks.set_visible(!linked.is_empty() && self.flag("backlinks"));
        if linked.is_empty() {
            return;
        }
        self.backlinks.append(&gtk::Label::builder().label("Linked from").css_classes(["backlinks-label"]).build());
        for (id, title) in linked {
            let b = gtk::Button::builder().label(&title).css_classes(["backlink-chip"]).valign(gtk::Align::Center).build();
            let ui = self.clone();
            b.connect_clicked(move |_| {
                let (ui, id) = (ui.clone(), id.clone());
                glib::idle_add_local_once(move || ui.open_note(&id));
            });
            self.backlinks.append(&b);
        }
    }

    /// Ctrl+click on a `[[link]]` in the editor.
    pub fn editor_click(self: &Rc<Self>, x: f64, y: f64) -> bool {
        let (bx, by) = self.view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let Some(iter) = self.view.iter_at_location(bx, by) else { return false };
        match crate::format::note_link_at(&self.buffer, iter.offset()) {
            Some(title) => {
                self.open_note_by_title(&title);
                true
            }
            None => false,
        }
    }
}
