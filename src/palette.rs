//! Command palette (Ctrl+K): fuzzy search over commands, workspaces, notes and
//! the current note's headings.

use crate::chrome::ViewMode;
use crate::workspaces::ws_icon;
use crate::Ui;
use adw::prelude::*;
use gtk::{gdk, glib, pango};
use std::{cell::RefCell, rc::Rc};

struct Entry {
    glyph: gtk::Widget,
    title: String,
    hint: String,
    run: Rc<dyn Fn(&Rc<Ui>)>,
}

/// Subsequence match, case-insensitive. Higher is better.
fn fuzzy(query: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = query.to_lowercase().chars().collect();
    let t: Vec<char> = text.to_lowercase().chars().collect();
    let (mut qi, mut score, mut last) = (0usize, 0i32, None::<usize>);
    for (i, c) in t.iter().enumerate() {
        if qi < q.len() && *c == q[qi] {
            score += 10;
            if last == Some(i.wrapping_sub(1)) {
                score += 15; // consecutive
            }
            if i == 0 || !t[i - 1].is_alphanumeric() {
                score += 12; // start of a word
            }
            last = Some(i);
            qi += 1;
        }
    }
    if qi < q.len() {
        return None;
    }
    // a contiguous match beats the same letters scattered across the text
    if let Some(pos) = t.windows(q.len().max(1)).position(|w| w == q.as_slice()) {
        score += 100;
        if pos == 0 || !t[pos - 1].is_alphanumeric() {
            score += 30;
        }
    }
    Some(score - t.len() as i32 / 4)
}

fn glyph(c: char, fallback: &str) -> gtk::Widget {
    crate::icon(c, fallback)
}

impl Ui {
    fn palette_entries(self: &Rc<Self>) -> Vec<Entry> {
        let mut v: Vec<Entry> = Vec::new();
        let mut cmd = |g: char, fb: &str, title: &str, hint: &str, run: Rc<dyn Fn(&Rc<Ui>)>| {
            v.push(Entry { glyph: glyph(g, fb), title: title.into(), hint: hint.into(), run });
        };
        cmd(crate::MDI_PLUS, "list-add-symbolic", "New note", &crate::keys::hint("new-note"), Rc::new(|ui| ui.new_note()));
        cmd(crate::MDI_PENCIL, "document-edit-symbolic", "View: Edit", "", Rc::new(|ui| ui.set_mode(ViewMode::Edit)));
        cmd(crate::MDI_SPLIT, "view-dual-symbolic", "View: Side by side", &crate::keys::hint("mode-split"), Rc::new(|ui| ui.set_mode(ViewMode::Split)));
        cmd(crate::MDI_EYE, "view-reveal-symbolic", "View: Preview", &crate::keys::hint("mode-preview"), Rc::new(|ui| ui.set_mode(ViewMode::Preview)));
        cmd(crate::MDI_EYE_OFF, "view-conceal-symbolic", "Toggle hiding markup while editing", &crate::keys::hint("live-preview"), Rc::new(|ui| ui.preview_btn.set_active(!ui.preview_btn.is_active())));
        cmd(crate::MDI_LIST_NUMBERED, "view-list-ordered-symbolic", "Toggle line numbers", "", Rc::new(|ui| ui.set_line_numbers(!ui.line_numbers.get())));
        cmd(crate::MDI_LIST_NUMBERED, "view-list-ordered-symbolic", "Toggle relative line numbers", "", Rc::new(|ui| ui.set_relative_numbers(!ui.relative_numbers.get())));
        cmd(crate::MDI_FULLSCREEN, "view-fullscreen-symbolic", "Toggle distraction free mode", &crate::keys::hint("focus-mode"), Rc::new(|ui| ui.set_focus_mode(!ui.focus_mode.get())));
        cmd(crate::MDI_ARROW_LEFT, "go-previous-symbolic", "Go back", &crate::keys::hint("nav-back"), Rc::new(|ui| ui.nav(-1)));
        cmd(crate::MDI_ARROW_RIGHT, "go-next-symbolic", "Go forward", &crate::keys::hint("nav-forward"), Rc::new(|ui| ui.nav(1)));
        cmd('\u{F0349}', "edit-find-symbolic", "Go to note", &crate::keys::hint("switch-note"), Rc::new(|ui| ui.open_note_switcher()));
        cmd('\u{F0349}', "edit-find-symbolic", "Filter the note list", &crate::keys::hint("find"), Rc::new(|ui| ui.focus_search()));
        cmd('\u{F06B8}', "view-list-symbolic", "Show all notes", "", Rc::new(|ui| ui.set_workspace(None)));
        cmd('\u{F0493}', "preferences-system-symbolic", "Open settings", &crate::keys::hint("settings"), Rc::new(|ui| ui.open_settings()));
        cmd('\u{F02E9}', "image-x-generic-symbolic", "Images: view and clean up", "", Rc::new(|ui| ui.open_image_library()));
        cmd(crate::MDI_PLUS, "list-add-symbolic", "New workspace", "", Rc::new(|ui| ui.open_workspace_dialog(None)));
        if let Some(id) = self.selected_ws.borrow().clone() {
            if let Some(ws) = self.workspaces.borrow().iter().find(|w| w.id == id).cloned() {
                let name = ws.name.clone();
                cmd(crate::MDI_PENCIL, "document-edit-symbolic", "Edit current workspace", &name, Rc::new(move |ui| ui.open_workspace_dialog(Some(ws.clone()))));
            }
        }
        v.push(Entry {
            glyph: glyph('\u{F06B8}', "view-list-symbolic"),
            title: "Workspace: All notes".into(),
            hint: String::new(),
            run: Rc::new(|ui| ui.set_workspace(None)),
        });
        for w in self.workspaces.borrow().iter() {
            let id = w.id.clone();
            v.push(Entry {
                glyph: ws_icon(&w.icon),
                title: format!("Workspace: {}", w.name),
                hint: String::new(),
                run: Rc::new(move |ui| ui.set_workspace(Some(id.clone()))),
            });
        }
        // headings of the current note
        let (s, e) = self.buffer.bounds();
        let text = self.buffer.text(&s, &e, false).to_string();
        let mut fenced = false;
        for (line_no, line) in text.lines().enumerate() {
            if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
                fenced = !fenced;
            }
            let hashes = line.len() - line.trim_start_matches('#').len();
            if !fenced && (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
                let title = line[hashes + 1..].trim().to_string();
                if title.is_empty() {
                    continue;
                }
                v.push(Entry {
                    glyph: glyph('\u{F0423}', "format-text-larger-symbolic"),
                    title,
                    hint: format!("H{hashes} \u{b7} line {}", line_no + 1),
                    run: Rc::new(move |ui| {
                        if ui.mode.get() == ViewMode::Preview {
                            ui.set_mode(ViewMode::Edit);
                        }
                        if let Some(it) = ui.buffer.iter_at_line(line_no as i32) {
                            ui.buffer.place_cursor(&it);
                            ui.view.scroll_to_iter(&mut it.clone(), 0.1, true, 0.0, 0.15);
                        }
                        ui.view.grab_focus();
                    }),
                });
            }
        }
        // notes
        let ws_name = |id: &Option<String>| -> String {
            id.as_ref()
                .and_then(|id| self.workspaces.borrow().iter().find(|w| &w.id == id).map(|w| w.name.clone()))
                .unwrap_or_default()
        };
        for n in self.notes.borrow().iter() {
            let id = n.id.clone();
            v.push(Entry {
                glyph: glyph('\u{F039E}', "text-x-generic-symbolic"),
                title: n.title.clone(),
                hint: ws_name(&n.workspace),
                run: Rc::new(move |ui| ui.open_note(&id)),
            });
        }
        v
    }

    pub fn open_palette(self: &Rc<Self>) {
        self.open_palette_with("");
    }

    /// Workspace switcher: the palette pre-filtered to "Workspace: ".
    pub fn open_workspace_switcher(self: &Rc<Self>) {
        self.open_palette_with("Workspace: ");
    }

    fn open_palette_with(self: &Rc<Self>, initial: &str) {
        let entries = Rc::new(self.palette_entries());
        let shown: Rc<RefCell<Vec<usize>>> = Rc::default();

        let dialog = adw::Dialog::builder().content_width(600).build();
        let entry = gtk::SearchEntry::builder()
            .placeholder_text("Search notes, commands, headings\u{2026}")
            .css_classes(["m3-search"])
            .hexpand(true)
            .build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["comp-list", "palette-list"])
            .build();
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .propagate_natural_height(true)
            .max_content_height(420)
            .min_content_width(560)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(16)
            .margin_bottom(12)
            .margin_start(12)
            .margin_end(12)
            .build();
        body.append(&entry);
        body.append(&scroll);

        let refill = {
            let (entries, shown, list) = (entries.clone(), shown.clone(), list.clone());
            move |q: &str| {
                while let Some(c) = list.first_child() {
                    list.remove(&c);
                }
                let mut hits: Vec<(i32, usize)> = entries
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| if q.is_empty() { Some((0, i)) } else { fuzzy(q, &e.title).map(|s| (s, i)) })
                    .collect();
                if !q.is_empty() {
                    hits.sort_by(|a, b| b.0.cmp(&a.0));
                }
                hits.truncate(40);
                *shown.borrow_mut() = hits.iter().map(|(_, i)| *i).collect();
                for (_, i) in &hits {
                    let e = &entries[*i];
                    let row = gtk::Box::builder().spacing(14).build();
                    row.append(&gtk::Box::builder().width_request(24).halign(gtk::Align::Center).build().tap(|b| b.append(&crate::palette::clone_icon(&e.glyph))));
                    row.append(&gtk::Label::builder().label(&e.title).xalign(0.0).hexpand(true).ellipsize(pango::EllipsizeMode::End).build());
                    row.append(&gtk::Label::builder().label(&e.hint).css_classes(["comp-hint"]).build());
                    list.append(&gtk::ListBoxRow::builder().child(&row).build());
                }
                if let Some(r) = list.row_at_index(0) {
                    list.select_row(Some(&r));
                }
            }
        };
        entry.set_text(initial);
        entry.set_position(-1);
        refill(initial);
        {
            let refill = refill.clone();
            entry.connect_search_changed(move |e| refill(&e.text()));
        }

        let run_at = {
            let (ui, entries, shown, dialog) = (self.clone(), entries.clone(), shown.clone(), dialog.clone());
            Rc::new(move |row: i32| {
                let Some(idx) = shown.borrow().get(row as usize).copied() else { return };
                let run = entries[idx].run.clone();
                dialog.close();
                let ui = ui.clone();
                glib::idle_add_local_once(move || run(&ui));
            })
        };
        {
            let (list, run_at) = (list.clone(), run_at.clone());
            entry.connect_activate(move |_| {
                if let Some(r) = list.selected_row() {
                    run_at(r.index());
                }
            });
        }
        {
            let run_at = run_at.clone();
            list.connect_row_activated(move |_, r| run_at(r.index()));
        }
        {
            // Up/Down move the selection while typing
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            let (list, dialog) = (list.clone(), dialog.clone());
            keys.connect_key_pressed(move |_, key, _, _| {
                if key == gdk::Key::Escape {
                    // the search entry would swallow it (clearing its text first)
                    dialog.close();
                    return glib::Propagation::Stop;
                }
                let delta = match key {
                    gdk::Key::Down => 1,
                    gdk::Key::Up => -1,
                    _ => return glib::Propagation::Proceed,
                };
                let n = list.observe_children().n_items() as i32;
                if n == 0 {
                    return glib::Propagation::Stop;
                }
                let cur = list.selected_row().map_or(0, |r| r.index());
                if let Some(r) = list.row_at_index((cur + delta).clamp(0, n - 1)) {
                    list.select_row(Some(&r));
                    r.grab_focus();
                    // keep typing in the entry
                }
                glib::Propagation::Stop
            });
            entry.add_controller(keys);
        }

        dialog.set_child(Some(&body));
        dialog.set_focus(Some(&entry));
        dialog.present(Some(&self.window));
    }
}

impl Ui {
    /// Quick note switcher (Ctrl+F): notes grouped by workspace, type to filter, arrows + Enter.
    pub fn open_note_switcher(self: &Rc<Self>) {
        // (workspace name, notes of it: (id, title, age, folder path)), workspaces in their own order
        let groups: Rc<Vec<(String, Vec<(String, String, String, String)>)>> = Rc::new({
            let notes = self.notes.borrow();
            let mut g = Vec::new();
            let mut add = |name: String, ws: Option<&String>| {
                let items: Vec<_> = notes
                    .iter()
                    .filter(|n| n.workspace.as_ref() == ws)
                    .map(|n| {
                        let t = if n.title.trim().is_empty() { "Untitled".to_string() } else { n.title.clone() };
                        (n.id.clone(), t, crate::time_ago(n.modified), self.folder_path(n.folder.as_deref()))
                    })
                    .collect();
                if !items.is_empty() {
                    g.push((name, items));
                }
            };
            for w in self.workspaces.borrow().iter() {
                add(w.name.clone(), Some(&w.id));
            }
            add("No workspace".into(), None);
            g
        });
        // row -> note id (None = group header)
        let shown: Rc<RefCell<Vec<Option<String>>>> = Rc::default();

        let dialog = adw::Dialog::builder().content_width(600).build();
        let entry = gtk::SearchEntry::builder()
            .placeholder_text("Go to note\u{2026}")
            .css_classes(["m3-search"])
            .hexpand(true)
            .build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Single).css_classes(["comp-list", "palette-list"]).build();
        let scroll = gtk::ScrolledWindow::builder()
            .child(&list)
            .propagate_natural_height(true)
            .max_content_height(460)
            .min_content_width(560)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).margin_top(16).margin_bottom(12).margin_start(12).margin_end(12).build();
        body.append(&entry);
        body.append(&scroll);

        let current = self.current.borrow().clone();
        let refill = {
            let (groups, shown, list) = (groups.clone(), shown.clone(), list.clone());
            move |q: &str| {
                while let Some(c) = list.first_child() {
                    list.remove(&c);
                }
                let mut rows: Vec<Option<String>> = Vec::new();
                let mut select: Option<i32> = None;
                for (name, items) in groups.iter() {
                    let hits: Vec<_> = items
                        .iter()
                        .filter_map(|it| {
                            if q.is_empty() {
                                return Some((0, it));
                            }
                            // match the title, or workspace + title ("work budget")
                            fuzzy(q, &it.1)
                                .or_else(|| fuzzy(q, &format!("{name} {} {}", it.3, it.1)).map(|s| s - 20)).map(|s| (s, it))
                        })
                        .collect();
                    if hits.is_empty() {
                        continue;
                    }
                    let mut hits = hits;
                    if !q.is_empty() {
                        hits.sort_by(|a, b| b.0.cmp(&a.0));
                    }
                    list.append(
                        &gtk::ListBoxRow::builder()
                            .selectable(false)
                            .activatable(false)
                            .focusable(false)
                            .child(&gtk::Label::builder().label(name).xalign(0.0).css_classes(["section-label"]).margin_start(10).build())
                            .build(),
                    );
                    rows.push(None);
                    for (_, (id, title, age, path)) in hits {
                        let row = gtk::Box::builder().spacing(14).build();
                        row.append(&gtk::Label::builder().label(title).xalign(0.0).hexpand(true).ellipsize(pango::EllipsizeMode::End).build());
                        if !path.is_empty() {
                            row.append(&gtk::Label::builder().label(path).css_classes(["comp-hint"]).ellipsize(pango::EllipsizeMode::Start).max_width_chars(28).build());
                        }
                        row.append(&gtk::Label::builder().label(age).css_classes(["comp-hint"]).build());
                        list.append(&gtk::ListBoxRow::builder().child(&row).build());
                        if select.is_none() && (q.is_empty() && Some(id) == current.as_ref() || !q.is_empty()) {
                            select = Some(rows.len() as i32);
                        }
                        rows.push(Some(id.clone()));
                    }
                }
                if select.is_none() {
                    select = rows.iter().position(|r| r.is_some()).map(|p| p as i32);
                }
                *shown.borrow_mut() = rows;
                if let Some(r) = select.and_then(|i| list.row_at_index(i)) {
                    list.select_row(Some(&r));
                }
            }
        };
        refill("");
        {
            let refill = refill.clone();
            entry.connect_search_changed(move |e| refill(&e.text()));
        }
        let open_at = {
            let (ui, shown, dialog) = (self.clone(), shown.clone(), dialog.clone());
            Rc::new(move |row: i32| {
                let Some(Some(id)) = shown.borrow().get(row as usize).cloned() else { return };
                dialog.close();
                let ui = ui.clone();
                glib::idle_add_local_once(move || ui.open_note(&id));
            })
        };
        {
            let (list, open_at) = (list.clone(), open_at.clone());
            entry.connect_activate(move |_| {
                if let Some(r) = list.selected_row() {
                    open_at(r.index());
                }
            });
        }
        {
            let open_at = open_at.clone();
            list.connect_row_activated(move |_, r| open_at(r.index()));
        }
        {
            // arrows move the selection (skipping group headers) while typing; Escape closes
            let keys = gtk::EventControllerKey::new();
            keys.set_propagation_phase(gtk::PropagationPhase::Capture);
            let (list, dialog, shown) = (list.clone(), dialog.clone(), shown.clone());
            keys.connect_key_pressed(move |_, key, _, _| {
                let delta: i32 = match key {
                    gdk::Key::Escape => {
                        dialog.close();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::Down => 1,
                    gdk::Key::Up => -1,
                    _ => return glib::Propagation::Proceed,
                };
                let rows = shown.borrow();
                let mut i = list.selected_row().map_or(-1, |r| r.index());
                loop {
                    i += delta;
                    if i < 0 || i as usize >= rows.len() {
                        return glib::Propagation::Stop;
                    }
                    if rows[i as usize].is_some() {
                        break;
                    }
                }
                if let Some(r) = list.row_at_index(i) {
                    list.select_row(Some(&r));
                    // keep the selection in view without taking focus from the entry
                    if let Some(sw) = list.ancestor(gtk::ScrolledWindow::static_type()).and_downcast::<gtk::ScrolledWindow>() {
                        if let Some(b) = r.compute_bounds(&list) {
                            let adj = sw.vadjustment();
                            let (top, bottom) = (b.y() as f64, (b.y() + b.height()) as f64);
                            if top < adj.value() {
                                adj.set_value(if i == 1 { 0.0 } else { top });
                            } else if bottom > adj.value() + adj.page_size() {
                                adj.set_value(bottom - adj.page_size());
                            }
                        }
                    }
                }
                glib::Propagation::Stop
            });
            entry.add_controller(keys);
        }

        dialog.set_child(Some(&body));
        dialog.set_focus(Some(&entry));
        dialog.present(Some(&self.window));
    }
}

trait Tap: Sized {
    fn tap(self, f: impl FnOnce(&Self)) -> Self {
        f(&self);
        self
    }
}
impl<T> Tap for T {}

/// Widgets can't be shared between rows: rebuild a glyph label from an existing one.
pub fn clone_icon(w: &gtk::Widget) -> gtk::Widget {
    if let Some(l) = w.downcast_ref::<gtk::Label>() {
        gtk::Label::builder().label(l.label()).css_classes(["glyph"]).build().upcast()
    } else if let Some(i) = w.downcast_ref::<gtk::Image>() {
        gtk::Image::from_icon_name(i.icon_name().as_deref().unwrap_or("folder-symbolic")).upcast()
    } else {
        gtk::Label::new(None).upcast()
    }
}

#[cfg(test)]
mod tests {
    use super::fuzzy;

    #[test]
    fn matches_subsequences_only() {
        assert!(fuzzy("nn", "New note").is_some());
        assert!(fuzzy("zz", "New note").is_none());
        assert!(fuzzy("", "anything").is_some());
    }

    #[test]
    fn prefers_word_starts_and_consecutive_letters() {
        let tight = fuzzy("note", "New note").unwrap();
        let loose = fuzzy("note", "Nice orange tea").unwrap();
        assert!(tight > loose);
    }
}
