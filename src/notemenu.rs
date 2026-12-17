//! Right-click menu of a note row: pin, duplicate, move to a workspace, delete.

use crate::{icon, store, Ui};
use gtk::{gdk, glib, prelude::*};
use std::rc::Rc;

impl Ui {
    pub fn toggle_pin(self: &Rc<Self>, id: &str) {
        {
            let mut notes = self.notes.borrow_mut();
            if let Some(n) = notes.iter_mut().find(|n| n.id == id) {
                n.pinned = !n.pinned;
            }
            store::sort_notes(&mut notes);
            store::save_assignments(&notes);
        }
        self.refresh_list();
    }

    fn duplicate_note(self: &Rc<Self>, id: &str) {
        self.flush();
        let src = self.notes.borrow().iter().find(|n| n.id == id).cloned();
        let Some(src) = src else { return };
        let mut copy = store::duplicate(&src.text);
        copy.workspace = src.workspace.clone();
        copy.folder = src.folder.clone();
        copy.tags = src.tags.clone();
        let new_id = copy.id.clone();
        {
            let mut notes = self.notes.borrow_mut();
            notes.insert(0, copy);
            store::sort_notes(&mut notes);
            store::save_assignments(&notes);
        }
        self.select_note(&new_id);
        self.refresh_list();
    }

    fn move_note(self: &Rc<Self>, id: &str, ws: Option<String>) {
        {
            let mut notes = self.notes.borrow_mut();
            if let Some(n) = notes.iter_mut().find(|n| n.id == id) {
                if n.workspace != ws {
                    n.folder = None; // folders belong to one workspace
                }
                n.workspace = ws;
            }
            store::save_assignments(&notes);
        }
        self.refresh_list();
        self.refresh_ws_btn();
    }

    pub fn show_note_menu(self: &Rc<Self>, row: &gtk::ListBoxRow, id: &str, x: f64, y: f64) {
        let Some(note) = self.notes.borrow().iter().find(|n| n.id == id).cloned() else { return };
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).width_request(200).build();
        let pop = gtk::Popover::builder().css_classes(["m3-popover"]).has_arrow(false).build();
        pop.set_parent(row);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

        let item = |glyph: char, fallback: &str, label: &str, danger: bool, action: Box<dyn Fn(&Rc<Ui>, &str)>| {
            let content = gtk::Box::builder().spacing(10).build();
            let ic = gtk::Box::builder().width_request(20).halign(gtk::Align::Center).build();
            ic.append(&icon(glyph, fallback));
            content.append(&ic);
            content.append(&gtk::Label::builder().label(label).xalign(0.0).hexpand(true).build());
            let b = gtk::Button::builder().child(&content).css_classes(["ws-row"]).build();
            if danger {
                b.add_css_class("danger");
            }
            let action: Rc<dyn Fn(&Rc<Ui>, &str)> = Rc::from(action);
            let (ui, pop, id) = (self.clone(), pop.clone(), id.to_string());
            b.connect_clicked(move |_| {
                pop.popdown();
                let (ui, id, action) = (ui.clone(), id.clone(), action.clone());
                glib::idle_add_local_once(move || action(&ui, &id));
            });
            b
        };
        col.append(&item(
            crate::MDI_PIN,
            "view-pin-symbolic",
            if note.pinned { "Unpin" } else { "Pin to top" },
            false,
            Box::new(|ui, id| ui.toggle_pin(id)),
        ));
        col.append(&item('\u{F018F}', "edit-copy-symbolic", "Duplicate", false, Box::new(|ui, id| ui.duplicate_note(id))));

        let workspaces = self.workspaces.borrow().clone();
        if !workspaces.is_empty() {
            col.append(&gtk::Label::builder().label("Move to").xalign(0.0).css_classes(["section-label"]).margin_start(12).build());
            let mut targets: Vec<(Option<String>, String)> = vec![(None, "No workspace".into())];
            targets.extend(workspaces.iter().map(|w| (Some(w.id.clone()), w.name.clone())));
            for (ws, name) in targets {
                if ws == note.workspace {
                    continue;
                }
                col.append(&item('\u{F024B}', "folder-symbolic", &name, false, Box::new(move |ui, id| ui.move_note(id, ws.clone()))));
            }
        }
        if let Some(ws) = note.workspace.as_deref() {
            let targets = self.folder_targets(ws, note.folder.as_deref());
            if !targets.is_empty() {
                col.append(&gtk::Label::builder().label("Folder").xalign(0.0).css_classes(["section-label"]).margin_start(12).build());
                for (folder, name) in targets {
                    col.append(&item('\u{F024B}', "folder-symbolic", &name, false, Box::new(move |ui, id| ui.move_note_to_folder(id, folder.clone()))));
                }
            }
        }
        col.append(&item(crate::MDI_DELETE, "user-trash-symbolic", "Move to trash", true, Box::new(|ui, id| ui.delete_note(id))));

        pop.set_child(Some(&col));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        pop.popup();
    }
}
