//! Folders: a tree of folders inside each workspace. Notes stay flat files on disk;
//! the tree is metadata (`folders.tsv`, `placements.tsv`).

use crate::store::{self, Folder, Note};
use crate::{icon, Ui, MDI_DELETE, MDI_PENCIL, MDI_PLUS};
use gtk::{gdk, glib, prelude::*};
use std::rc::Rc;

const MDI_FOLDER: char = '\u{F024B}';
const MDI_CHEVRON_RIGHT: char = '\u{F0142}';
const MDI_CHEVRON_DOWN: char = '\u{F0140}';
const INDENT: i32 = 16;

/// What a row of the middle column stands for.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Note(String),
    Folder(String),
}

impl Ui {
    /// True when `folder` is `ancestor` or sits somewhere below it.
    pub fn in_folder(&self, folder: Option<&str>, ancestor: &str) -> bool {
        let folders = self.folders.borrow();
        let mut cur = folder;
        for _ in 0..64 {
            match cur {
                Some(f) if f == ancestor => return true,
                Some(f) => cur = folders.iter().find(|x| x.id == f).and_then(|x| x.parent.as_deref()),
                None => return false,
            }
        }
        false
    }

    /// Does the note belong to what the list shows (the selected workspace, or everything)?
    pub fn in_view(&self, n: &Note) -> bool {
        self.selected_ws.borrow().as_ref().is_none_or(|ws| n.workspace.as_ref() == Some(ws))
    }

    /// Is the item hidden because a folder above it is collapsed?
    pub fn under_collapsed(&self, folder: Option<&str>) -> bool {
        let collapsed = self.collapsed.borrow();
        if collapsed.is_empty() {
            return false;
        }
        let folders = self.folders.borrow();
        let mut cur = folder;
        for _ in 0..64 {
            match cur {
                Some(f) if collapsed.contains(f) => return true,
                Some(f) => cur = folders.iter().find(|x| x.id == f).and_then(|x| x.parent.as_deref()),
                None => return false,
            }
        }
        false
    }

    /// Rows of the middle column, top to bottom. With a workspace selected the notes are
    /// arranged in its folder tree; otherwise they are one flat list.
    pub fn list_items(&self) -> Vec<(Item, usize)> {
        let notes = self.notes.borrow();
        let Some(ws) = self.selected_ws.borrow().clone() else {
            return notes.iter().map(|n| (Item::Note(n.id.clone()), 0)).collect();
        };
        let folders: Vec<Folder> = self.folders.borrow().iter().filter(|f| f.workspace == ws).cloned().collect();
        let mine: Vec<&Note> = notes.iter().filter(|n| n.workspace.as_deref() == Some(ws.as_str())).collect();
        // a note pointing at a missing folder sits at the top level
        let place = |n: &Note| n.folder.clone().filter(|f| folders.iter().any(|x| &x.id == f));
        fn level(parent: Option<&str>, depth: usize, folders: &[Folder], mine: &[&Note], place: &dyn Fn(&Note) -> Option<String>, out: &mut Vec<(Item, usize)>) {
            let mut kids: Vec<&Folder> = folders.iter().filter(|f| f.parent.as_deref() == parent).collect();
            kids.sort_by_key(|f| f.name.to_lowercase());
            for f in kids {
                out.push((Item::Folder(f.id.clone()), depth));
                if depth < 32 {
                    level(Some(&f.id), depth + 1, folders, mine, place, out);
                }
            }
            for n in mine.iter().filter(|n| place(n).as_deref() == parent) {
                out.push((Item::Note(n.id.clone()), depth));
            }
        }
        let mut out = Vec::new();
        level(None, 0, &folders, &mine, &place, &mut out);
        out
    }

    /// True while the list is a folder tree (a workspace with at least one folder).
    pub fn tree_mode(&self) -> bool {
        let ws = self.selected_ws.borrow();
        ws.as_ref().is_some_and(|ws| self.folders.borrow().iter().any(|f| &f.workspace == ws))
    }

    /// Folders of a workspace in tree order, with their depth.
    pub fn folder_order(&self, ws: &str) -> Vec<(Folder, usize)> {
        fn walk(all: &[Folder], parent: Option<&str>, depth: usize, out: &mut Vec<(Folder, usize)>) {
            let mut kids: Vec<&Folder> = all.iter().filter(|f| f.parent.as_deref() == parent).collect();
            kids.sort_by_key(|f| f.name.to_lowercase());
            for k in kids {
                out.push((k.clone(), depth));
                if depth < 32 {
                    walk(all, Some(&k.id), depth + 1, out);
                }
            }
        }
        let all: Vec<Folder> = self.folders.borrow().iter().filter(|f| f.workspace == ws).cloned().collect();
        let mut out = Vec::new();
        walk(&all, None, 0, &mut out);
        out
    }

    fn save_collapsed(&self) {
        let mut ids: Vec<String> = self.collapsed.borrow().iter().cloned().collect();
        ids.sort();
        store::save_settings(&[("folders.collapsed", ids.join(","))]);
    }

    /// A folder row of the list: chevron, icon, name, note count.
    pub fn make_folder_row(self: &Rc<Self>, f: &Folder, depth: usize) -> gtk::ListBoxRow {
        let open = !self.collapsed.borrow().contains(&f.id);
        let count = self.notes.borrow().iter().filter(|n| self.in_folder(n.folder.as_deref(), &f.id)).count();
        let content = gtk::Box::builder().spacing(8).margin_start(depth as i32 * INDENT).build();
        let chev = icon(if open { MDI_CHEVRON_DOWN } else { MDI_CHEVRON_RIGHT }, if open { "pan-down-symbolic" } else { "pan-end-symbolic" });
        chev.add_css_class("folder-chevron");
        content.append(&chev);
        let ic = icon(MDI_FOLDER, "folder-symbolic");
        ic.add_css_class("folder-icon");
        content.append(&ic);
        content.append(&gtk::Label::builder().label(&f.name).xalign(0.0).hexpand(true).ellipsize(gtk::pango::EllipsizeMode::End).css_classes(["folder-name"]).build());
        content.append(&gtk::Label::builder().label(count.to_string()).css_classes(["nav-count"]).build());
        let row = gtk::ListBoxRow::builder().child(&content).selectable(false).css_classes(["folder-list-row"]).build();
        let click = gtk::GestureClick::builder().button(3).build();
        let (ui, id, r) = (self.clone(), f.id.clone(), row.clone());
        click.connect_pressed(move |_, _, x, y| ui.show_folder_menu(r.upcast_ref(), &id, x, y));
        row.add_controller(click);
        self.make_draggable(&row, format!("f:{}", f.id));
        self.make_drop_target(&row, Some(f.id.clone()));
        row
    }

    /// Click on a folder row: fold or unfold it, and remember it as the place for new notes.
    pub fn toggle_folder(self: &Rc<Self>, id: &str) {
        if !self.collapsed.borrow_mut().remove(id) {
            self.collapsed.borrow_mut().insert(id.to_string());
        }
        *self.active_folder.borrow_mut() = Some(id.to_string());
        self.save_collapsed();
        self.refresh_list();
    }

    /// Folder for a new note: the one last used, if it belongs to the workspace on view.
    pub fn new_note_folder(&self) -> Option<String> {
        let ws = self.selected_ws.borrow().clone()?;
        let f = self.active_folder.borrow().clone()?;
        self.folders.borrow().iter().any(|x| x.id == f && x.workspace == ws).then_some(f)
    }

    /// Unfold every folder above `folder` (and the folder itself) so what is inside shows.
    pub fn reveal_folder(&self, folder: Option<&str>) {
        let mut changed = false;
        let mut cur = folder.map(String::from);
        for _ in 0..64 {
            let Some(f) = cur else { break };
            changed |= self.collapsed.borrow_mut().remove(&f);
            cur = self.folders.borrow().iter().find(|x| x.id == f).and_then(|x| x.parent.clone());
        }
        if changed {
            self.save_collapsed();
        }
    }

    // ---------- drag and drop ----------

    /// Rows can be dragged; the payload is `n:<note id>` or `f:<folder id>`.
    pub fn make_draggable(self: &Rc<Self>, row: &gtk::ListBoxRow, payload: String) {
        let src = gtk::DragSource::builder().actions(gdk::DragAction::MOVE).build();
        src.connect_prepare(move |_, _, _| Some(gdk::ContentProvider::for_value(&payload.to_value())));
        let r = row.clone();
        src.connect_drag_begin(move |s, _| {
            let p = gtk::WidgetPaintable::new(Some(&r));
            s.set_icon(Some(&p), 0, 0);
        });
        row.add_controller(src);
    }

    /// Dropping on the row files the dragged item into `dest` (`None` = top level).
    pub fn make_drop_target(self: &Rc<Self>, row: &gtk::ListBoxRow, dest: Option<String>) {
        let target = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let (r1, r2) = (row.clone(), row.clone());
        target.connect_enter(move |_, _, _| {
            r1.add_css_class("drop-target");
            gdk::DragAction::MOVE
        });
        target.connect_leave(move |_| r2.remove_css_class("drop-target"));
        let (ui, r3) = (self.clone(), row.clone());
        target.connect_drop(move |_, value, _, _| {
            r3.remove_css_class("drop-target");
            let Ok(payload) = value.get::<String>() else { return false };
            let (ui, dest) = (ui.clone(), dest.clone());
            glib::idle_add_local_once(move || ui.drop_payload(&payload, dest));
            true
        });
        row.add_controller(target);
    }

    /// Dropping on empty space moves the item to the top level of the workspace.
    pub fn install_root_drop(self: &Rc<Self>) {
        let target = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::MOVE);
        let ui = self.clone();
        target.connect_drop(move |_, value, _, _| {
            let Ok(payload) = value.get::<String>() else { return false };
            let ui = ui.clone();
            glib::idle_add_local_once(move || ui.drop_payload(&payload, None));
            true
        });
        self.list.add_controller(target);
    }

    fn drop_payload(self: &Rc<Self>, payload: &str, dest: Option<String>) {
        let Some(ws) = self.selected_ws.borrow().clone() else { return };
        if let Some(d) = &dest {
            // only folders of the workspace on view are valid targets
            if !self.folders.borrow().iter().any(|f| &f.id == d && f.workspace == ws) {
                return;
            }
        }
        self.reveal_folder(dest.as_deref());
        if let Some(id) = payload.strip_prefix("n:") {
            if self.notes.borrow().iter().any(|n| n.id == id && n.workspace.as_deref() == Some(ws.as_str())) {
                self.move_note_to_folder(id, dest);
            }
        } else if let Some(id) = payload.strip_prefix("f:") {
            // a folder cannot go into itself or one of its own subfolders
            if dest.as_deref() == Some(id) || self.in_folder(dest.as_deref(), id) {
                return;
            }
            {
                let mut folders = self.folders.borrow_mut();
                match folders.iter_mut().find(|f| f.id == id && f.workspace == ws) {
                    Some(f) => f.parent = dest,
                    None => return,
                }
                store::save_folders(&folders);
            }
            self.refresh_list();
        }
    }

    /// Small popover with a text field; `done` runs with the trimmed, non-empty text.
    pub fn prompt_name(self: &Rc<Self>, anchor: &gtk::Widget, title: &str, initial: &str, done: impl Fn(&Rc<Ui>, String) + 'static) {
        let pop = gtk::Popover::builder().css_classes(["m3-popover"]).has_arrow(false).build();
        pop.set_parent(anchor);
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(8).width_request(240).build();
        col.append(&gtk::Label::builder().label(title).xalign(0.0).css_classes(["section-label"]).build());
        let entry = gtk::Entry::builder().text(initial).placeholder_text("Folder name").max_length(60).build();
        col.append(&entry);
        pop.set_child(Some(&col));
        let done = Rc::new(done);
        {
            let (ui, pop2) = (self.clone(), pop.clone());
            entry.connect_activate(move |e| {
                let name = e.text().trim().to_string();
                if name.is_empty() {
                    return;
                }
                pop2.popdown();
                let (ui, done) = (ui.clone(), done.clone());
                glib::idle_add_local_once(move || done(&ui, name));
            });
        }
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || {
                if p.parent().is_some() {
                    p.unparent();
                }
            });
        });
        pop.popup();
        entry.grab_focus();
        entry.select_region(0, -1);
    }

    pub fn create_folder(self: &Rc<Self>, name: &str, parent: Option<String>, ws: &str) {
        {
            let mut folders = self.folders.borrow_mut();
            let id = store::new_folder_id(&folders);
            folders.push(Folder { id, name: name.to_string(), parent: parent.clone(), workspace: ws.to_string() });
            store::save_folders(&folders);
        }
        if let Some(p) = parent {
            if self.collapsed.borrow_mut().remove(&p) {
                self.save_collapsed(); // show the new subfolder
            }
        }
        self.refresh_list();
    }

    fn rename_folder(self: &Rc<Self>, id: &str, name: &str) {
        {
            let mut folders = self.folders.borrow_mut();
            if let Some(f) = folders.iter_mut().find(|f| f.id == id) {
                f.name = name.to_string();
            }
            store::save_folders(&folders);
        }
        self.refresh_list();
    }

    /// Notes and subfolders move up to the parent; nothing is deleted.
    fn delete_folder(self: &Rc<Self>, id: &str) {
        let parent = self.folders.borrow().iter().find(|f| f.id == id).and_then(|f| f.parent.clone());
        {
            let mut folders = self.folders.borrow_mut();
            for f in folders.iter_mut().filter(|f| f.parent.as_deref() == Some(id)) {
                f.parent = parent.clone();
            }
            folders.retain(|f| f.id != id);
            store::save_folders(&folders);
        }
        {
            let mut notes = self.notes.borrow_mut();
            for n in notes.iter_mut().filter(|n| n.folder.as_deref() == Some(id)) {
                n.folder = parent.clone();
            }
            store::save_assignments(&notes);
        }
        if self.collapsed.borrow_mut().remove(id) {
            self.save_collapsed();
        }
        if self.active_folder.borrow().as_deref() == Some(id) {
            *self.active_folder.borrow_mut() = parent;
        }
        self.rebuild_ws_bar();
        self.refresh_list();
    }

    /// Drop every folder of a deleted workspace.
    pub fn drop_workspace_folders(&self, ws: &str) {
        let mut folders = self.folders.borrow_mut();
        folders.retain(|f| f.workspace != ws);
        store::save_folders(&folders);
    }

    pub fn move_note_to_folder(self: &Rc<Self>, id: &str, folder: Option<String>) {
        {
            let mut notes = self.notes.borrow_mut();
            if let Some(n) = notes.iter_mut().find(|n| n.id == id) {
                n.folder = folder;
            }
            store::save_assignments(&notes);
        }
        self.refresh_list();
    }

    fn show_folder_menu(self: &Rc<Self>, anchor: &gtk::Widget, id: &str, x: f64, y: f64) {
        let Some(folder) = self.folders.borrow().iter().find(|f| f.id == id).cloned() else { return };
        let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).width_request(190).build();
        let pop = gtk::Popover::builder().css_classes(["m3-popover"]).has_arrow(false).build();
        pop.set_parent(anchor);
        pop.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));

        let item = |glyph: char, fallback: &str, label: &str, danger: bool, action: Box<dyn Fn(&Rc<Ui>)>| {
            let content = gtk::Box::builder().spacing(10).build();
            let ic = gtk::Box::builder().width_request(20).halign(gtk::Align::Center).build();
            ic.append(&icon(glyph, fallback));
            content.append(&ic);
            content.append(&gtk::Label::builder().label(label).xalign(0.0).hexpand(true).build());
            let b = gtk::Button::builder().child(&content).css_classes(["ws-row"]).build();
            if danger {
                b.add_css_class("danger");
            }
            let action: Rc<dyn Fn(&Rc<Ui>)> = Rc::from(action);
            let (ui, pop) = (self.clone(), pop.clone());
            b.connect_clicked(move |_| {
                pop.popdown();
                let (ui, action) = (ui.clone(), action.clone());
                glib::idle_add_local_once(move || action(&ui));
            });
            b
        };
        let anchor_w = anchor.clone();
        {
            let (fid, ws, a) = (folder.id.clone(), folder.workspace.clone(), anchor_w.clone());
            col.append(&item(
                MDI_PLUS,
                "list-add-symbolic",
                "New subfolder",
                false,
                Box::new(move |ui| {
                    let (fid, ws) = (fid.clone(), ws.clone());
                    ui.prompt_name(&a, "New subfolder", "", move |ui, name| ui.create_folder(&name, Some(fid.clone()), &ws));
                }),
            ));
        }
        {
            let (fid, name, a) = (folder.id.clone(), folder.name.clone(), anchor_w);
            col.append(&item(
                MDI_PENCIL,
                "document-edit-symbolic",
                "Rename",
                false,
                Box::new(move |ui| {
                    let fid = fid.clone();
                    ui.prompt_name(&a, "Rename folder", &name, move |ui, name| ui.rename_folder(&fid, &name));
                }),
            ));
        }
        {
            let fid = folder.id.clone();
            col.append(&item(MDI_DELETE, "user-trash-symbolic", "Delete folder", true, Box::new(move |ui| ui.delete_folder(&fid))));
        }
        col.append(&gtk::Label::builder().label("Notes move to the parent folder").xalign(0.0).css_classes(["section-label"]).margin_start(12).build());

        pop.set_child(Some(&col));
        pop.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || {
                if p.parent().is_some() {
                    p.unparent();
                }
            });
        });
        pop.popup();
    }

    /// `Parent / Child` path of a folder; empty when there is none.
    pub fn folder_path(&self, folder: Option<&str>) -> String {
        let folders = self.folders.borrow();
        let mut path = Vec::new();
        let mut cur = folder;
        for _ in 0..32 {
            let Some(f) = cur.and_then(|id| folders.iter().find(|x| x.id == id)) else { break };
            path.push(f.name.clone());
            cur = f.parent.as_deref();
        }
        path.reverse();
        path.join(" / ")
    }

    /// Items for the note menu: "No folder" plus every folder of the note's workspace as a path.
    pub fn folder_targets(&self, ws: &str, current: Option<&str>) -> Vec<(Option<String>, String)> {
        let order = self.folder_order(ws);
        let mut out = Vec::new();
        if current.is_some() {
            out.push((None, "No folder".to_string()));
        }
        for (f, _) in order.iter().filter(|(f, _)| Some(f.id.as_str()) != current) {
            let mut path = vec![f.name.clone()];
            let mut p = f.parent.as_deref();
            for _ in 0..32 {
                let Some(pf) = p.and_then(|id| order.iter().find(|(x, _)| x.id == id)) else { break };
                path.push(pf.0.name.clone());
                p = pf.0.parent.as_deref();
            }
            path.reverse();
            out.push((Some(f.id.clone()), path.join(" / ")));
        }
        out
    }
}
