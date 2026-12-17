//! Workspaces: user-defined groups of notes with a colour and an icon.

use crate::store::{self, Note, Workspace};
use crate::{arm_confirm, icon, MDI_DELETE, Ui};
use adw::prelude::*;
use gtk::glib;
use std::{cell::RefCell, rc::Rc};

pub const COLORS: [&str; 10] = [
    "#00897B", "#1E88E5", "#5C6BC0", "#8E24AA", "#D81B60", "#E53935", "#FB8C00", "#F9A825", "#43A047", "#8D6E63",
];

/// (key stored on disk, Material Design Icons code point)
pub const ICONS: [(&str, char); 18] = [
    ("folder", '\u{F024B}'),
    ("briefcase", '\u{F00D6}'),
    ("home", '\u{F02DC}'),
    ("account", '\u{F0004}'),
    ("school", '\u{F0474}'),
    ("heart", '\u{F02D1}'),
    ("star", '\u{F04CE}'),
    ("book", '\u{F14F7}'),
    ("code", '\u{F0174}'),
    ("cart", '\u{F0110}'),
    ("airplane", '\u{F001D}'),
    ("music", '\u{F075A}'),
    ("flask", '\u{F0093}'),
    ("lightbulb", '\u{F0335}'),
    ("palette", '\u{F03D8}'),
    ("gamepad", '\u{F0297}'),
    ("dumbbell", '\u{F01E6}'),
    ("camera", '\u{F0100}'),
];
pub const ICON_ALL: char = '\u{F06B8}';
pub const ICON_PENCIL: char = '\u{F03EB}';

fn glyph(key: &str) -> char {
    ICONS.iter().find(|(k, _)| *k == key).map_or(ICONS[0].1, |(_, c)| *c)
}

pub fn ws_icon(key: &str) -> gtk::Widget {
    icon(glyph(key), "folder-symbolic")
}

/// Readable text colour (black or white) on top of `hex`.
pub(crate) fn on_color(hex: &str) -> &'static str {
    let v = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0);
    let (r, g, b) = ((v >> 16) & 255, (v >> 8) & 255, v & 255);
    if (299 * r + 587 * g + 114 * b) / 1000 > 150 {
        "#1C1B1F"
    } else {
        "#FFFFFF"
    }
}

/// Per-workspace colours (the palette itself and every workspace are data, so this
/// part of the stylesheet is generated).
pub fn css(list: &[Workspace]) -> String {
    let mut out = String::new();
    for (i, c) in COLORS.iter().enumerate() {
        out.push_str(&format!("button.swatch.sw-{i} {{ background: {c}; }}\n"));
    }
    for (i, c) in COLORS.iter().enumerate() {
        out.push_str(&format!(
            ".tag-chip.tagc-{i} {{ background: transparent; color: {c}; }}\n\
             .tag-chip.tagc-{i}:hover {{ background: alpha({c}, 0.16); }}\n\
             .tag-fg-{i} {{ color: {c}; }}\n"
        ));
    }
    for w in list {
        let (id, c, on) = (&w.id, &w.color, on_color(&w.color));
        out.push_str(&format!(
            "button.ws-chip.ws-{id} {{ background: alpha({c}, 0.22); color: {c}; }}\n\
             button.ws-chip.ws-{id}:hover {{ background: alpha({c}, 0.34); }}\n\
             button.ws-chip.ws-{id}:checked {{ background: {c}; color: {on}; }}\n\
             .ws-fg-{id} {{ color: {c}; }}\n\
             menubutton.ws-fg-{id} > button {{ color: {c}; }}\n\
             menubutton.ws-pill.ws-{id} > button {{ background: transparent; color: {c}; }}\n\
             menubutton.ws-pill.ws-{id} > button:hover {{ background: alpha({c}, 0.16); }}\n\
             .ws-tag.ws-{id} {{ background: transparent; color: {c}; }}\n"
        ));
    }
    out
}

impl Ui {
    pub fn apply_ws_css(&self) {
        self.ws_css.load_from_string(&css(&self.workspaces.borrow()));
    }

    /// One row of the navigation pane (`None` = all notes).
    fn nav_row(self: &Rc<Self>, ws: Option<&Workspace>, active: bool, count: usize) -> gtk::ToggleButton {
        let (name, ic) = match ws {
            Some(w) => {
                let ic = ws_icon(&w.icon);
                ic.add_css_class(&format!("ws-fg-{}", w.id));
                (w.name.clone(), ic)
            }
            None => ("All notes".to_string(), icon(ICON_ALL, "view-list-symbolic")),
        };
        let content = gtk::Box::builder().spacing(12).build();
        content.append(&ic);
        content.append(
            &gtk::Label::builder().label(&name).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build(),
        );
        content.append(&gtk::Label::builder().label(count.to_string()).css_classes(["nav-count"]).build());
        let b = gtk::ToggleButton::builder().child(&content).active(active).css_classes(["nav-row"]).build();
        let (ui, id) = (self.clone(), ws.map(|w| w.id.clone()));
        b.connect_clicked(move |_| {
            // rebuilding the pane from inside its own click handler: defer
            let (ui, id) = (ui.clone(), id.clone());
            glib::idle_add_local_once(move || ui.set_workspace(id));
        });
        b
    }

    pub fn rebuild_ws_bar(self: &Rc<Self>) {
        for bar in [&self.all_bar, &self.ws_bar] {
            while let Some(c) = bar.first_child() {
                bar.remove(&c);
            }
        }
        let sel = self.selected_ws.borrow().clone();
        let notes = self.notes.borrow();
        self.all_bar.append(&self.nav_row(None, sel.is_none(), notes.len()));
        for w in self.workspaces.borrow().iter() {
            let n = notes.iter().filter(|n| n.workspace.as_deref() == Some(w.id.as_str())).count();
            self.ws_bar.append(&self.nav_row(Some(w), sel.as_deref() == Some(w.id.as_str()), n));
        }
        self.edit_ws_btn.set_visible(sel.is_some());
        drop(notes);
        self.rebuild_tag_bar();
    }

    /// Sidebar tag browser: every tag in use with its note count; click to filter by it.
    pub fn rebuild_tag_bar(self: &Rc<Self>) {
        while let Some(c) = self.tag_bar.first_child() {
            self.tag_bar.remove(&c);
        }
        let mut counts: Vec<(String, usize)> = Vec::new();
        for n in self.notes.borrow().iter() {
            for t in &n.tags {
                match counts.iter_mut().find(|(name, _)| name == t) {
                    Some(c) => c.1 += 1,
                    None => counts.push((t.clone(), 1)),
                }
            }
        }
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        self.tag_head.set_visible(!counts.is_empty());
        let query = self.search.text().trim().to_lowercase();
        for (tag, count) in counts {
            let active = query == format!("#{tag}");
            let content = gtk::Box::builder().spacing(12).build();
            content.append(&gtk::Label::builder().label("#").css_classes(["tag-hash", &format!("tag-fg-{}", self.tag_color_index(&tag))]).build());
            content.append(&gtk::Label::builder().label(&tag).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).build());
            content.append(&gtk::Label::builder().label(count.to_string()).css_classes(["nav-count"]).build());
            let b = gtk::ToggleButton::builder().child(&content).active(active).css_classes(["nav-row"]).build();
            let (ui, tag) = (self.clone(), tag.clone());
            b.connect_clicked(move |_| {
                let (ui, tag) = (ui.clone(), tag.clone());
                glib::idle_add_local_once(move || {
                    if ui.search.text().trim().to_lowercase() == format!("#{tag}") {
                        ui.search.set_text("");
                    } else {
                        ui.filter_by_tag(&tag);
                    }
                });
            });
            self.tag_bar.append(&b);
        }
    }

    /// Switch the sidebar to a workspace (`None` = all notes).
    pub fn set_workspace(self: &Rc<Self>, ws: Option<String>) {
        self.flush();
        *self.selected_ws.borrow_mut() = ws;
        *self.active_folder.borrow_mut() = None;
        self.reselect_view();
    }

    /// After the view changed: keep the open note if it is still shown, else open the first one.
    pub fn reselect_view(self: &Rc<Self>) {
        let belongs = |n: &Note| self.in_view(n);
        let cur = self.current.borrow().clone();
        let (keep, first) = {
            let notes = self.notes.borrow();
            (
                cur.as_ref().is_some_and(|c| notes.iter().any(|n| &n.id == c && belongs(n))),
                notes.iter().find(|n| belongs(n)).map(|n| n.id.clone()),
            )
        };
        if !keep {
            match first {
                Some(id) => {
                    self.select_note(&id);
                }
                None => {
                    self.discard_if_blank(None);
                    self.show_empty();
                }
            }
        }
        self.rebuild_ws_bar();
        self.refresh_list();
        self.refresh_ws_btn();
    }

    /// Show the current note's workspace on the toolbar button.
    pub fn refresh_ws_btn(&self) {
        for c in self.ws_btn.css_classes() {
            if c.starts_with("ws-fg-") || c.starts_with("ws-w") {
                self.ws_btn.remove_css_class(&c);
            }
        }
        let cur = self.current.borrow().clone();
        let ws = cur.and_then(|id| {
            let wid = self.notes.borrow().iter().find(|n| n.id == id)?.workspace.clone()?;
            self.workspaces.borrow().iter().find(|w| w.id == wid).cloned()
        });
        let content = gtk::Box::builder().spacing(8).build();
        let label = match &ws {
            Some(w) => {
                content.append(&ws_icon(&w.icon));
                self.ws_btn.add_css_class(&format!("ws-{}", w.id));
                self.ws_btn.set_tooltip_text(Some(&format!("Workspace: {}", w.name)));
                w.name.clone()
            }
            None => {
                content.append(&ws_icon("folder"));
                self.ws_btn.set_tooltip_text(Some("Move to a workspace"));
                "No workspace".to_string()
            }
        };
        content.append(&gtk::Label::new(Some(&label)));
        content.append(&icon('\u{F0140}', "pan-down-symbolic"));
        self.ws_btn.set_child(Some(&content));
    }

    pub fn assign_current(self: &Rc<Self>, ws: Option<String>) {
        let Some(id) = self.current.borrow().clone() else { return };
        {
            let mut notes = self.notes.borrow_mut();
            if let Some(n) = notes.iter_mut().find(|n| n.id == id) {
                if n.workspace != ws {
                    n.folder = None; // folders belong to one workspace
                }
                n.workspace = ws.clone();
            }
            store::save_assignments(&notes);
        }
        let sel = self.selected_ws.borrow().clone();
        if sel.is_some() && sel != ws {
            self.set_workspace(ws); // follow the note so it stays visible
        } else {
            self.refresh_list();
            self.refresh_ws_btn();
        }
    }

    /// Fill the "move to workspace" popover.
    pub fn fill_ws_popover(self: &Rc<Self>, pop: &gtk::Popover) {
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).build();
        let mut entries: Vec<(Option<String>, String, gtk::Widget)> =
            vec![(None, "No workspace".into(), ws_icon("folder"))];
        for w in self.workspaces.borrow().iter() {
            let ic = ws_icon(&w.icon);
            ic.add_css_class(&format!("ws-fg-{}", w.id));
            entries.push((Some(w.id.clone()), w.name.clone(), ic));
        }
        for (id, name, ic) in entries {
            let content = gtk::Box::builder().spacing(12).build();
            content.append(&ic);
            content.append(&gtk::Label::builder().label(&name).xalign(0.0).hexpand(true).build());
            let b = gtk::Button::builder().child(&content).css_classes(["ws-row"]).build();
            let (ui, pop) = (self.clone(), pop.clone());
            b.connect_clicked(move |_| {
                pop.popdown();
                ui.assign_current(id.clone());
            });
            col.append(&b);
        }
        pop.set_child(Some(&col));
    }

    /// Colour index (into `COLORS`) of a tag.
    pub fn tag_color_index(&self, tag: &str) -> usize {
        let defs = self.tag_defs.borrow();
        match defs.iter().find(|d| d.name == tag).and_then(|d| COLORS.iter().position(|c| c.eq_ignore_ascii_case(&d.color))) {
            Some(i) => i,
            None => tag.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32)) as usize % COLORS.len(),
        }
    }

    /// A coloured tag chip (as a button).
    pub fn tag_chip(&self, label: &str, tag: &str, row: bool) -> gtk::Button {
        let scoped = self.tag_defs.borrow().iter().find(|d| d.name == tag).and_then(|d| d.workspace.clone());
        let b = gtk::Button::builder().label(label).css_classes(["tag-chip", &format!("tagc-{}", self.tag_color_index(tag))]).build();
        if row {
            b.add_css_class("tag-chip-row");
        }
        if let Some(ws) = scoped.and_then(|id| self.workspaces.borrow().iter().find(|w| w.id == id).map(|w| w.name.clone())) {
            b.set_tooltip_text(Some(&format!("Tag of workspace {ws}")));
        }
        b
    }

    /// Tags offered for the open note: global ones, ones of its workspace, and any in use.
    fn tags_for_current(&self) -> Vec<String> {
        let ws = self.current.borrow().as_ref().and_then(|id| self.notes.borrow().iter().find(|n| &n.id == id).and_then(|n| n.workspace.clone()));
        let defs = self.tag_defs.borrow();
        let scoped_elsewhere = |t: &str| defs.iter().any(|d| d.name == t && d.workspace.is_some() && d.workspace != ws);
        let mut seen: Vec<String> = Vec::new();
        for d in defs.iter() {
            if (d.workspace.is_none() || d.workspace == ws) && !seen.contains(&d.name) {
                seen.push(d.name.clone());
            }
        }
        for n in self.notes.borrow().iter() {
            for t in &n.tags {
                if !seen.contains(t) && !scoped_elsewhere(t) {
                    seen.push(t.clone());
                }
            }
        }
        seen.sort();
        seen
    }

    /// Add (`add`) or remove a tag on the open note. New tags use the colour and scope chosen
    /// in the popover.
    pub fn edit_tag(self: &Rc<Self>, tag: &str, add: bool) {
        let tag = store::clean_tag(tag);
        let Some(id) = self.current.borrow().clone() else { return };
        if tag.is_empty() {
            return;
        }
        let ws = self.notes.borrow().iter().find(|n| n.id == id).and_then(|n| n.workspace.clone());
        if add && !self.tag_defs.borrow().iter().any(|d| d.name == tag) {
            let color = COLORS[self.tag_color.get() % COLORS.len()].to_string();
            let workspace = if self.tag_scoped.get() { ws } else { None };
            self.tag_defs.borrow_mut().push(store::TagDef { name: tag.clone(), color, workspace });
            store::save_tag_defs(&self.tag_defs.borrow());
        }
        {
            let mut notes = self.notes.borrow_mut();
            let Some(n) = notes.iter_mut().find(|n| n.id == id) else { return };
            if add && !n.tags.contains(&tag) {
                n.tags.push(tag.clone());
            } else if !add {
                n.tags.retain(|t| *t != tag);
            }
            store::save_assignments(&notes);
        }
        self.refresh_list();
    }

    /// Change the colour of a tag everywhere.
    pub fn recolor_tag(self: &Rc<Self>, tag: &str, idx: usize) {
        let color = COLORS[idx % COLORS.len()].to_string();
        {
            let mut defs = self.tag_defs.borrow_mut();
            match defs.iter_mut().find(|d| d.name == tag) {
                Some(d) => d.color = color,
                None => defs.push(store::TagDef { name: tag.to_string(), color, workspace: None }),
            }
            store::save_tag_defs(&defs);
        }
        self.refresh_list();
    }

    /// Show only the notes with this tag (the search box understands `#tag`).
    pub fn filter_by_tag(self: &Rc<Self>, tag: &str) {
        self.search.set_visible(true);
        self.search.set_text(&format!("#{tag}"));
        self.search.grab_focus();
        self.search.set_position(-1);
    }

    /// Fill the tags popover: tags of the open note (click to remove), an entry with a colour and
    /// scope for a new tag, and the tags available to this note (click to add).
    pub fn fill_tags_popover(self: &Rc<Self>, pop: &gtk::Popover) {
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).width_request(280).build();
        let (current, ws) = {
            let notes = self.notes.borrow();
            let n = self.current.borrow().as_ref().and_then(|id| notes.iter().find(|n| &n.id == id).cloned());
            (n.as_ref().map(|n| n.tags.clone()).unwrap_or_default(), n.and_then(|n| n.workspace))
        };
        let flow = || gtk::FlowBox::builder().selection_mode(gtk::SelectionMode::None).max_children_per_line(6).row_spacing(4).column_spacing(4).build();
        let refill = |ui: &Rc<Ui>, pop: &gtk::Popover| {
            let (ui, pop) = (ui.clone(), pop.clone());
            // rebuilding from inside a click handler: defer
            glib::idle_add_local_once(move || ui.fill_tags_popover(&pop));
        };
        if !current.is_empty() {
            let f = flow();
            for t in &current {
                let b = self.tag_chip(&format!("{t}  \u{2715}"), t, false);
                let (ui, pop, t) = (self.clone(), pop.clone(), t.clone());
                b.connect_clicked(move |_| {
                    ui.edit_tag(&t, false);
                    refill(&ui, &pop);
                });
                f.append(&b);
            }
            col.append(&f);
        }

        // new tag: name, colour, scope
        let entry = gtk::Entry::builder().placeholder_text("New tag, press Enter").css_classes(["m3-field"]).build();
        let swatches = gtk::Box::builder().spacing(6).build();
        let mut group: Option<gtk::ToggleButton> = None;
        for i in 0..COLORS.len() {
            let sw = gtk::ToggleButton::builder().css_classes(["swatch", &format!("sw-{i}")]).active(i == self.tag_color.get()).build();
            match &group {
                Some(g) => sw.set_group(Some(g)),
                None => group = Some(sw.clone()),
            }
            let ui = self.clone();
            sw.connect_toggled(move |b| {
                if b.is_active() {
                    ui.tag_color.set(i);
                }
            });
            swatches.append(&sw);
        }
        let scoped = gtk::CheckButton::builder().label("Only for this workspace").active(self.tag_scoped.get() && ws.is_some()).visible(ws.is_some()).build();
        {
            let ui = self.clone();
            scoped.connect_toggled(move |c| ui.tag_scoped.set(c.is_active()));
        }
        {
            let (ui, pop) = (self.clone(), pop.clone());
            entry.connect_activate(move |e| {
                ui.edit_tag(&e.text(), true);
                refill(&ui, &pop);
            });
        }
        col.append(&entry);
        col.append(&swatches);
        col.append(&scoped);

        let others: Vec<String> = self.tags_for_current().into_iter().filter(|t| !current.contains(t)).collect();
        if !others.is_empty() {
            col.append(&gtk::Label::builder().label("Existing tags (click to add)").xalign(0.0).css_classes(["dim-label"]).build());
            let f = flow();
            for t in &others {
                let b = self.tag_chip(&format!("+ {t}"), t, false);
                let (ui, pop, t) = (self.clone(), pop.clone(), t.clone());
                b.connect_clicked(move |_| {
                    ui.edit_tag(&t, true);
                    refill(&ui, &pop);
                });
                f.append(&b);
            }
            col.append(&f);
        }
        pop.set_child(Some(&col));
        entry.grab_focus();
    }

    pub fn delete_workspace(self: &Rc<Self>, id: &str) {
        self.workspaces.borrow_mut().retain(|w| w.id != id);
        store::save_workspaces(&self.workspaces.borrow());
        {
            // tags that belonged to the workspace stay, as global tags
            let mut defs = self.tag_defs.borrow_mut();
            for d in defs.iter_mut().filter(|d| d.workspace.as_deref() == Some(id)) {
                d.workspace = None;
            }
            store::save_tag_defs(&defs);
        }
        {
            let mut notes = self.notes.borrow_mut();
            for n in notes.iter_mut().filter(|n| n.workspace.as_deref() == Some(id)) {
                n.workspace = None; // notes are kept, only the grouping goes away
                n.folder = None;
            }
            store::save_assignments(&notes);
        }
        self.drop_workspace_folders(id);
        self.apply_ws_css();
        if self.selected_ws.borrow().as_deref() == Some(id) {
            self.set_workspace(None);
        } else {
            self.rebuild_ws_bar();
            self.refresh_list();
            self.refresh_ws_btn();
        }
    }

    pub fn open_workspace_dialog(self: &Rc<Self>, editing: Option<Workspace>) {
        let creating = editing.is_none();
        let start = editing.clone().unwrap_or_else(|| Workspace {
            id: store::new_workspace_id(),
            name: String::new(),
            color: COLORS[self.workspaces.borrow().len() % COLORS.len()].to_string(),
            icon: "folder".into(),
        });
        let state = Rc::new(RefCell::new(start.clone()));

        let dialog = adw::Dialog::builder()
            .title(if creating { "New workspace" } else { "Edit workspace" })
            .content_width(420)
            .build();

        let section = |t: &str| gtk::Label::builder().label(t).xalign(0.0).css_classes(["section-label"]).build();

        let entry = gtk::Entry::builder()
            .placeholder_text("Workspace name")
            .text(&start.name)
            .css_classes(["m3-field"])
            .max_length(40)
            .build();
        {
            let state = state.clone();
            entry.connect_changed(move |e| {
                state.borrow_mut().name = e.text().to_string();
                e.remove_css_class("error");
            });
        }

        // colour swatches (exclusive toggles)
        let swatches: Rc<Vec<gtk::ToggleButton>> = Rc::new(
            COLORS
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    gtk::ToggleButton::builder()
                        .css_classes(["swatch", &format!("sw-{i}")])
                        .active(*c == start.color)
                        .tooltip_text(*c)
                        .build()
                })
                .collect(),
        );
        let color_box = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .max_children_per_line(10)
            .column_spacing(8)
            .row_spacing(8)
            .homogeneous(true)
            .build();
        for (i, b) in swatches.iter().enumerate() {
            let (state, all) = (state.clone(), swatches.clone());
            b.connect_clicked(move |_| {
                state.borrow_mut().color = COLORS[i].to_string();
                for (j, o) in all.iter().enumerate() {
                    o.set_active(j == i);
                }
            });
            color_box.append(b);
        }

        // icons (exclusive toggles)
        let picks: Rc<Vec<gtk::ToggleButton>> = Rc::new(
            ICONS
                .iter()
                .map(|(k, _)| {
                    gtk::ToggleButton::builder()
                        .child(&ws_icon(k))
                        .css_classes(["icon-pick"])
                        .active(*k == start.icon)
                        .tooltip_text(*k)
                        .build()
                })
                .collect(),
        );
        let icon_box = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .max_children_per_line(6)
            .column_spacing(8)
            .row_spacing(8)
            .homogeneous(true)
            .build();
        for (i, b) in picks.iter().enumerate() {
            let (state, all) = (state.clone(), picks.clone());
            b.connect_clicked(move |_| {
                state.borrow_mut().icon = ICONS[i].0.to_string();
                for (j, o) in all.iter().enumerate() {
                    o.set_active(j == i);
                }
            });
            icon_box.append(b);
        }

        // actions
        let save = gtk::Button::builder()
            .label(if creating { "Create" } else { "Save" })
            .css_classes(["pill-primary"])
            .halign(gtk::Align::End)
            .hexpand(true)
            .build();
        let actions = gtk::Box::builder().spacing(8).margin_top(8).build();
        if let Some(ws) = editing {
            let label = gtk::Label::new(Some("Delete?"));
            let content = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
            content.append(&icon(MDI_DELETE, "user-trash-symbolic"));
            content.append(&label);
            let del = gtk::Button::builder()
                .child(&content)
                .tooltip_text("Delete workspace (its notes are kept)")
                .css_classes(["ws-delete"])
                .build();
            let (ui, d, id) = (self.clone(), dialog.clone(), ws.id.clone());
            arm_confirm(&del, &label, move || {
                d.close();
                ui.delete_workspace(&id);
            });
            actions.append(&del);
        }
        actions.append(&save);

        let do_save = {
            let (ui, state, dialog, entry) = (self.clone(), state.clone(), dialog.clone(), entry.clone());
            Rc::new(move || {
                let mut w = state.borrow().clone();
                w.name = w.name.trim().to_string();
                if w.name.is_empty() {
                    entry.add_css_class("error");
                    entry.grab_focus();
                    return;
                }
                {
                    let mut list = ui.workspaces.borrow_mut();
                    match list.iter_mut().find(|x| x.id == w.id) {
                        Some(x) => *x = w.clone(),
                        None => list.push(w.clone()),
                    }
                    store::save_workspaces(&list);
                }
                ui.apply_ws_css();
                dialog.close();
                if creating {
                    ui.set_workspace(Some(w.id));
                } else {
                    ui.rebuild_ws_bar();
                    ui.refresh_list();
                    ui.refresh_ws_btn();
                }
            })
        };
        {
            let f = do_save.clone();
            save.connect_clicked(move |_| f());
        }
        {
            let f = do_save.clone();
            entry.connect_activate(move |_| f());
        }

        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(8)
            .margin_top(8)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build();
        body.append(&section("Name"));
        body.append(&entry);
        body.append(&section("Color"));
        body.append(&color_box);
        body.append(&section("Icon"));
        body.append(&icon_box);
        body.append(&actions);

        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&body));
        dialog.set_child(Some(&toolbar));
        dialog.set_focus(Some(&entry));
        dialog.present(Some(&self.window));
    }
}
