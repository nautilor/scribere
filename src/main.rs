mod chrome;
mod complete;
mod emoji;
mod folders;
mod format;
mod hotreload;
mod image_library;
mod images;
mod keys;
mod markdown;
mod notemenu;
mod math;
mod palette;
mod preview;
mod settings_ui;
mod spell;
mod store;
mod table;
mod theme;
mod themes;
mod vim;
mod workspaces;

use adw::prelude::*;
use gtk::{gdk, gio, glib, pango};
use std::{
    collections::HashMap,
    cell::{Cell, RefCell},
    rc::Rc,
    sync::OnceLock,
    time::Duration,
};
use chrome::ViewMode;
use store::Note;

const APP_ID: &str = "dev.scribere.Scribere";

fn main() -> glib::ExitCode {
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(build_ui);
    app.run()
}

// ---------- date helpers ----------

fn local(ts: i64) -> glib::DateTime {
    glib::DateTime::from_unix_local(ts).unwrap_or_else(|_| glib::DateTime::now_local().unwrap())
}

fn fmt(ts: i64, f: &str) -> String {
    local(ts).format(f).map(|s| s.to_string()).unwrap_or_default()
}

fn plural(n: i64, unit: &str) -> String {
    format!("{n} {unit}{} ago", if n == 1 { "" } else { "s" })
}

/// "5 hours ago" style label.
pub(crate) fn time_ago(ts: i64) -> String {
    let d = (glib::real_time() / 1_000_000 - ts).max(0);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => plural(d / 60, "minute"),
        3600..=86_399 => plural(d / 3600, "hour"),
        86_400..=604_799 => plural(d / 86_400, "day"),
        604_800..=2_591_999 => plural(d / 604_800, "week"),
        _ => fmt(ts, "%b %-d, %Y"),
    }
}

/// (done, total) task items outside code fences.
fn task_counts(text: &str) -> (usize, usize) {
    let (mut done, mut total, mut fenced) = (0, 0, false);
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with("```") || t.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        let rest = ["- ", "* ", "+ "].iter().find_map(|p| t.strip_prefix(p));
        match rest {
            Some(r) if r.starts_with("[ ]") => total += 1,
            Some(r) if r.starts_with("[x]") || r.starts_with("[X]") => {
                total += 1;
                done += 1;
            }
            _ => {}
        }
    }
    (done, total)
}

// ---------- icons (Material Design Icons from the Nerd Font) ----------

const ICON_FONT: &str = "JetBrainsMono Nerd Font Propo";

fn has_icon_font() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let ctx = gtk::Label::new(None).pango_context();
        ctx.font_map()
            .is_some_and(|m| m.list_families().iter().any(|f| f.name() == ICON_FONT))
    })
}

/// A glyph from the icon font, or an Adwaita symbolic icon when the font is missing.
fn icon(glyph: char, fallback: &str) -> gtk::Widget {
    if has_icon_font() {
        gtk::Label::builder().label(glyph.to_string()).css_classes(["glyph"]).build().upcast()
    } else {
        gtk::Image::from_icon_name(fallback).upcast()
    }
}

const MDI_CLOSE: char = '\u{F0156}';
const MDI_PLUS: char = '\u{F0415}';
const MDI_DELETE: char = '\u{F01B4}';
const MDI_LIST_BULLETED: char = '\u{F0279}';
const MDI_LIST_NUMBERED: char = '\u{F027B}';
const MDI_LIST_CHECKS: char = '\u{F0756}';
const MDI_QUOTE: char = '\u{F0757}';
const MDI_CODE_BRACES: char = '\u{F0169}';
const MDI_EYE: char = '\u{F0208}';
const MDI_PENCIL: char = '\u{F03EB}';
const MDI_SPLIT: char = '\u{F0BCC}';
const MDI_EYE_OFF: char = '\u{F0209}';
const MDI_FULLSCREEN: char = '\u{F0293}';
const MDI_DOTS: char = '\u{F01D9}';
const MDI_ARROW_LEFT: char = '\u{F004D}';
const MDI_ARROW_RIGHT: char = '\u{F0054}';
const MDI_SIDEBAR: char = '\u{F06FD}';
const MDI_PIN: char = '\u{F0403}';
const MDI_LINK: char = '\u{F0337}';

/// Two-press confirmation: the first press shows `label` and arms the button for
/// three seconds, the second press runs `on_confirm`. Returns a handle that disarms.
fn arm_confirm(btn: &gtk::Button, label: &gtk::Label, on_confirm: impl Fn() + 'static) -> Rc<dyn Fn()> {
    let armed = Rc::new(Cell::new(false));
    let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
    label.set_visible(false);

    let disarm: Rc<dyn Fn()> = {
        let (armed, timer, btn, label) = (armed.clone(), timer.clone(), btn.clone(), label.clone());
        Rc::new(move || {
            if let Some(src) = timer.borrow_mut().take() {
                src.remove();
            }
            armed.set(false);
            label.set_visible(false);
            btn.remove_css_class("confirming");
        })
    };
    {
        let disarm = disarm.clone();
        let (armed, timer, label) = (armed.clone(), timer.clone(), label.clone());
        btn.connect_clicked(move |b| {
            if armed.get() {
                disarm();
                on_confirm();
                return;
            }
            armed.set(true);
            label.set_visible(true);
            b.add_css_class("confirming");
            let (armed2, timer2, d) = (armed.clone(), timer.clone(), disarm.clone());
            let src = glib::timeout_add_local_once(Duration::from_secs(3), move || {
                timer2.borrow_mut().take();
                if armed2.get() {
                    d();
                }
            });
            *timer.borrow_mut() = Some(src);
        });
    }
    disarm
}

// ---------- app state ----------

/// A widget drawn over the editor text: an image under its `![](..)` line, or rendered LaTeX in
/// place of (inline) / under (block) its `$..$` source. The layout is told about the space it needs
/// with tags on the source text, so the text view reserves it.
struct EmbedOverlay {
    kind: markdown::EmbedKind,
    key: String,
    widget: gtk::Widget,
    width: i32,
    height: Cell<i32>,
    span: i32,
    /// set for [`markdown::EmbedKind::Table`]; `widget` is then the holder in the editor overlay
    table: Option<Rc<table::Table>>,
    mark: RefCell<Option<gtk::TextMark>>,
    /// last position given to the widget; (i32::MIN, _) = hidden
    last: Cell<(i32, i32)>,
    /// the spacing tag is wiped by every restyle
    spaced: Cell<bool>,
    gap_tag: RefCell<Option<String>>,
}

/// A reusable checkbox drawn over a task marker. Widgets are pooled because
/// GtkTextView cannot reliably remove overlay children.
struct Overlay {
    check: gtk::CheckButton,
    mark: Rc<RefCell<Option<gtk::TextMark>>>,
    /// last position given to the widget (window coordinates; i32::MIN = hidden)
    last: Cell<(i32, i32)>,
    /// (text x, line x) the hanging indent was computed for, and the tag carrying it
    indent: Cell<(i32, i32)>,
    indent_tag: RefCell<Option<String>>,
}

struct Ui {
    window: adw::ApplicationWindow,
    list: gtk::ListBox,
    count: gtk::Label,
    search: gtk::SearchEntry,
    buffer: gtk::TextBuffer,
    view: gtk::TextView,
    date: gtk::Label,
    stack: gtk::Stack,
    format_btn: gtk::MenuButton,
    preview_btn: gtk::ToggleButton,
    comp: RefCell<Option<complete::Comp>>,
    comp_pop: gtk::Popover,
    comp_list: gtk::ListBox,
    dismissed: Cell<i32>,
    /// Time of the last text change; lets cursor moves tell navigation from typing.
    last_edit: Cell<std::time::Instant>,
    /// Query length when the popup was dismissed (typing/deleting re-arms it).
    dismissed_len: Cell<usize>,
    accepting: Cell<bool>,
    sel_pop: gtk::Popover,
    sel_timer: RefCell<Option<glib::SourceId>>,
    backlinks: gtk::Box,
    gutter: gtk::DrawingArea,
    line_numbers: Cell<bool>,
    relative_numbers: Rc<Cell<bool>>,
    find: RefCell<vim::FindState>,
    find_bar: gtk::Box,
    find_entry: gtk::Entry,
    find_label: gtk::Label,
    find_count: gtk::Label,
    sidebar: gtk::Paned,
    app: adw::Application,
    theme_css: gtk::CssProvider,
    user_themes: RefCell<Vec<themes::Theme>>,
    theme_id: RefCell<String>,
    spell: RefCell<spell::Spell>,
    spell_on: Cell<bool>,
    spell_langs: RefCell<Vec<String>>,
    vim_on: Cell<bool>,
    vim: RefCell<vim::Vim>,
    vim_label: gtk::Label,
    flags: RefCell<HashMap<String, bool>>,
    flag_widgets: Vec<(&'static str, Vec<gtk::Widget>)>,
    all_bar: gtk::Box,
    tag_bar: gtk::Box,
    tag_head: gtk::Box,
    title_label: gtk::Label,
    list_title: gtk::Label,
    focus_mode: Cell<bool>,
    history: RefCell<Vec<String>>,
    hist_pos: Cell<usize>,
    navigating: Cell<bool>,
    back_btn: gtk::Button,
    fwd_btn: gtk::Button,
    mode: Cell<ViewMode>,
    mode_btns: Vec<gtk::ToggleButton>,
    /// wraps the editor so checkboxes can float above it (TextView's own overlay API is avoided)
    editor_scroll: gtk::Overlay,
    preview_scroll: gtk::ScrolledWindow,
    preview_view: gtk::TextView,
    preview_links: RefCell<Vec<preview::PreviewLink>>,
    preview_timer: RefCell<Option<glib::SourceId>>,
    ws_btn: gtk::MenuButton,
    ws_bar: gtk::Box,
    ws_css: gtk::CssProvider,
    edit_ws_btn: gtk::Button,
    workspaces: RefCell<Vec<store::Workspace>>,
    selected_ws: RefCell<Option<String>>,
    folders: RefCell<Vec<store::Folder>>,
    active_folder: RefCell<Option<String>>,
    rows: RefCell<Vec<folders::Item>>,
    folder_btn: gtk::Button,
    collapsed: RefCell<std::collections::HashSet<String>>,
    delete_btn: gtk::Button,
    live: Cell<bool>,
    overlays: RefCell<Vec<Overlay>>,
    image_layer: gtk::Fixed,
    tag_defs: RefCell<Vec<store::TagDef>>,
    tag_color: Cell<usize>,
    tag_scoped: Cell<bool>,
    images: RefCell<Vec<EmbedOverlay>>,
    syncing: Rc<Cell<bool>>,
    ticking: Cell<bool>,
    settle_left: Cell<u32>,
    settle_quiet: Cell<u32>,
    last_cursor: Cell<(i32, i32)>,
    css: gtk::CssProvider,
    top_disarm: RefCell<Option<Rc<dyn Fn()>>>,
    notes: RefCell<Vec<Note>>,
    current: RefCell<Option<String>>,
    dirty: Cell<bool>,
    loading: Cell<bool>,
    /// set while a multi-step buffer edit is in progress: no restyle until it is finished
    suppress: Cell<bool>,
    save_timer: RefCell<Option<glib::SourceId>>,
}

fn make_row(ui: &Rc<Ui>, n: &Note, depth: usize) -> gtk::ListBoxRow {
    let title = gtk::Label::builder()
        .label(&n.title)
        .xalign(0.0)
        .hexpand(true)
        .wrap(true)
        .wrap_mode(pango::WrapMode::WordChar)
        .lines(2)
        .ellipsize(pango::EllipsizeMode::End)
        .css_classes(["note-row-title"])
        .build();
    let confirm_label = gtk::Label::new(Some("Delete?"));
    let del_content = gtk::Box::builder().spacing(4).halign(gtk::Align::Center).build();
    del_content.append(&icon(MDI_CLOSE, "window-close-symbolic"));
    del_content.append(&confirm_label);
    let del = gtk::Button::builder()
        .child(&del_content)
        .tooltip_text("Delete note")
        .valign(gtk::Align::Start)
        .css_classes(["row-delete"])
        .build();
    {
        let ui = ui.clone();
        let id = n.id.clone();
        arm_confirm(&del, &confirm_label, move || ui.delete_note(&id));
    }
    let head = gtk::Box::builder().spacing(8).build();
    if n.pinned {
        let pin = icon(MDI_PIN, "view-pin-symbolic");
        pin.add_css_class("row-pin");
        pin.set_valign(gtk::Align::Center);
        head.append(&pin);
    }
    head.append(&title);
    head.append(&del);

    // meta line: relative time, task progress, workspace tag
    let meta = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .homogeneous(false)
        .column_spacing(8)
        .row_spacing(2)
        .max_children_per_line(12)
        .css_classes(["note-row-meta"])
        .build();
    meta.append(&gtk::Label::builder().label(time_ago(n.modified)).halign(gtk::Align::Start).css_classes(["note-row-time"]).build());
    let (done, total) = task_counts(&n.text);
    if total > 0 {
        let bar = gtk::ProgressBar::builder()
            .fraction(done as f64 / total as f64)
            .valign(gtk::Align::Center)
            .css_classes(["task-bar"])
            .build();
        let tasks = gtk::Box::builder().spacing(6).halign(gtk::Align::Start).build();
        tasks.append(&bar);
        tasks.append(&gtk::Label::builder().label(format!("{done} of {total}")).css_classes(["note-row-tasks"]).build());
        meta.append(&tasks);
    }
    if ui.selected_ws.borrow().is_none() && ui.flag("row_tags") {
        let ws = n.workspace.as_ref().and_then(|id| ui.workspaces.borrow().iter().find(|w| &w.id == id).cloned());
        if let Some(w) = ws {
            meta.append(
                &gtk::Label::builder()
                    .label(&w.name)
                    .halign(gtk::Align::Start)
                    .ellipsize(pango::EllipsizeMode::End)
                    .max_width_chars(14)
                    .css_classes(["ws-tag", &format!("ws-{}", w.id)])
                    .build(),
            );
        }
    }
    for t in n.tags.iter().filter(|_| ui.flag("row_tags")) {
        let chip = ui.tag_chip(&format!("#{t}"), t, true);
        let (ui, t) = (ui.clone(), t.clone());
        chip.connect_clicked(move |_| ui.filter_by_tag(&t));
        chip.set_halign(gtk::Align::Start);
        meta.append(&chip);
    }
    let snippet = gtk::Label::builder()
        .label(&n.snippet)
        .xalign(0.0)
        .hexpand(true)
        .ellipsize(pango::EllipsizeMode::End)
        .css_classes(["note-row-snippet"])
        .build();
    let vbox = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(4).margin_start(depth as i32 * 16).build();
    vbox.append(&head);
    vbox.append(&meta);
    vbox.append(&snippet);
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(&vbox));
    let click = gtk::GestureClick::builder().button(3).build();
    {
        let (ui, id, row2) = (ui.clone(), n.id.clone(), row.clone());
        click.connect_pressed(move |_, _, x, y| ui.show_note_menu(&row2, &id, x, y));
    }
    row.add_controller(click);
    if ui.tree_mode() {
        ui.make_draggable(&row, format!("n:{}", n.id));
        // dropping on a note files the dragged item next to it
        ui.make_drop_target(&row, n.folder.clone());
    }
    row
}

impl Ui {
    fn refresh_list(self: &Rc<Self>) {
        self.loading.set(true);
        while let Some(c) = self.list.first_child() {
            self.list.remove(&c);
        }
        let cur = self.current.borrow().clone();
        let mut selected = None;
        let count;
        {
            let notes = self.notes.borrow();
            count = notes.iter().filter(|n| self.in_view(n)).count();
            let items = self.list_items();
            let mut kinds = Vec::with_capacity(items.len());
            for (item, depth) in items {
                let row = match &item {
                    folders::Item::Note(id) => {
                        let Some(n) = notes.iter().find(|n| &n.id == id) else { continue };
                        let row = make_row(self, n, depth);
                        if Some(&n.id) == cur.as_ref() {
                            selected = Some(row.clone());
                        }
                        row
                    }
                    folders::Item::Folder(id) => {
                        let Some(f) = self.folders.borrow().iter().find(|f| &f.id == id).cloned() else { continue };
                        self.make_folder_row(&f, depth)
                    }
                };
                self.list.append(&row);
                kinds.push(item);
            }
            *self.rows.borrow_mut() = kinds;
        }
        self.folder_btn.set_visible(self.selected_ws.borrow().is_some());
        // rows were filtered as they were added, before `rows` was complete
        self.list.invalidate_filter();
        self.list.invalidate_headers();
        if let Some(r) = selected {
            self.list.select_row(Some(&r));
        }
        self.count.set_text(&format!("{count} note{}", if count == 1 { "" } else { "s" }));
        let name = match self.selected_ws.borrow().as_ref() {
            Some(id) => self.workspaces.borrow().iter().find(|w| &w.id == id).map(|w| w.name.clone()).unwrap_or_else(|| "Scribere".into()),
            None => "All notes".into(),
        };
        self.list_title.set_text(&name);
        self.loading.set(false);
        self.rebuild_ws_bar(); // keeps the per-workspace counts current
        self.refresh_backlinks();
    }

    fn current_modified(&self) -> Option<i64> {
        let id = self.current.borrow().clone()?;
        self.notes.borrow().iter().find(|n| n.id == id).map(|n| n.modified)
    }

    /// Write pending edits to disk. Returns true if list order may have changed.
    pub(crate) fn flush(&self) -> bool {
        if let Some(src) = self.save_timer.borrow_mut().take() {
            src.remove();
        }
        if !self.dirty.replace(false) {
            return false;
        }
        let Some(id) = self.current.borrow().clone() else { return false };
        {
            let mut notes = self.notes.borrow_mut();
            if let Some(n) = notes.iter_mut().find(|n| n.id == id) {
                n.save();
            }
            store::sort_notes(&mut notes);
        }
        if let Some(ts) = self.current_modified() {
            self.date.set_text(&fmt(ts, "%B %-d, %Y at %-I:%M %p"));
        }
        true
    }

    /// Drop the current note if the user left it blank.
    fn discard_if_blank(&self, keep: Option<&str>) -> bool {
        let Some(cur) = self.current.borrow().clone() else { return false };
        if Some(cur.as_str()) == keep {
            return false;
        }
        let blank = self
            .notes
            .borrow()
            .iter()
            .find(|n| n.id == cur)
            .is_some_and(|n| n.text.trim().is_empty());
        if blank {
            store::remove(&cur);
            self.notes.borrow_mut().retain(|n| n.id != cur);
        }
        blank
    }

    /// Returns true if the sidebar list needs rebuilding.
    pub fn refresh_title(&self) {
        let title = self
            .current
            .borrow()
            .as_ref()
            .and_then(|id| self.notes.borrow().iter().find(|n| &n.id == id).map(|n| n.title.clone()))
            .unwrap_or_default();
        self.title_label.set_text(&title);
    }

    pub fn save_settings(&self) {
        store::save_settings(&[
            ("view_mode", self.mode.get().key().to_string()),
            ("conceal", self.live.get().to_string()),
            ("line_numbers", self.line_numbers.get().to_string()),
        ]);
    }

    fn disarm_top(&self) {
        if let Some(d) = self.top_disarm.borrow().as_ref() {
            d();
        }
    }

    pub(crate) fn select_note(self: &Rc<Self>, id: &str) -> bool {
        self.disarm_top();
        let mut changed = self.flush();
        changed |= self.discard_if_blank(Some(id));
        let found = self
            .notes
            .borrow()
            .iter()
            .find(|n| n.id == id)
            .map(|n| (n.text.clone(), n.modified));
        let Some((text, modified)) = found else { return changed };
        *self.active_folder.borrow_mut() = self.notes.borrow().iter().find(|n| n.id == id).and_then(|n| n.folder.clone());
        *self.current.borrow_mut() = Some(id.to_string());
        self.comp_hide();
        self.sel_pop.popdown();
        self.vim_reset();
        self.record_history(id);
        self.loading.set(true);
        self.buffer.set_text(&text);
        self.buffer.place_cursor(&self.buffer.start_iter());
        self.restyle();
        self.loading.set(false);
        self.render_preview();
        self.refresh_title();
        self.refresh_title();
        self.date.set_text(&fmt(modified, "%B %-d, %Y at %-I:%M %p"));
        self.stack.set_visible_child_name("editor");
        self.format_btn.set_sensitive(true);
        self.preview_btn.set_sensitive(true);
        self.ws_btn.set_sensitive(true);
        self.refresh_ws_btn();
        self.delete_btn.set_sensitive(true);
        changed
    }

    fn show_empty(&self) {
        self.disarm_top();
        *self.current.borrow_mut() = None;
        self.loading.set(true);
        self.buffer.set_text("");
        self.loading.set(false);
        self.date.set_text("");
        self.refresh_title();
        self.stack.set_visible_child_name("empty");
        self.format_btn.set_sensitive(false);
        self.preview_btn.set_sensitive(false);
        self.ws_btn.set_sensitive(false);
        self.refresh_ws_btn();
        self.delete_btn.set_sensitive(false);
    }

    fn new_note(self: &Rc<Self>) {
        // Reuse the current note if it is still blank.
        let blank = self.current.borrow().is_some() && self.buffer.char_count() == 0;
        if !blank {
            self.flush();
            let mut note = store::create();
            note.workspace = self.selected_ws.borrow().clone();
            note.folder = self.new_note_folder();
            self.reveal_folder(note.folder.as_deref());
            let id = note.id.clone();
            {
                let mut notes = self.notes.borrow_mut();
                notes.insert(0, note);
                store::save_assignments(&notes);
            }
            self.select_note(&id);
            self.refresh_list();
        }
        self.search.set_text("");
        self.view.grab_focus();
    }

    pub(crate) fn delete_note(self: &Rc<Self>, id: &str) {
        store::remove(id);
        {
            let mut notes = self.notes.borrow_mut();
            notes.retain(|n| n.id != id);
            store::save_assignments(&notes);
        }
        if self.current.borrow().as_deref() == Some(id) {
            if let Some(src) = self.save_timer.borrow_mut().take() {
                src.remove();
            }
            self.dirty.set(false);
            *self.current.borrow_mut() = None;
            let next = self
                .notes
                .borrow()
                .iter()
                .find(|n| self.in_view(n))
                .map(|n| n.id.clone());
            match next {
                Some(n) => {
                    self.select_note(&n);
                }
                None => self.show_empty(),
            }
        }
        self.refresh_list();
    }

    fn cursor_lines(&self) -> (i32, i32) {
        match self.buffer.selection_bounds() {
            Some((a, b)) => (a.line(), b.line()),
            None => {
                let l = self.buffer.iter_at_mark(&self.buffer.get_insert()).line();
                (l, l)
            }
        }
    }

    /// Re-style the buffer (live preview hides markup away from the cursor).
    fn restyle(self: &Rc<Self>) {
        let cur = self.cursor_lines();
        self.last_cursor.set(cur);
        self.clear_layout_tags();
        let (boxes, image_refs) = markdown::highlight(&self.buffer, self.live.get(), cur);
        self.apply_spell();
        self.apply_search();

        self.syncing.set(true);
        {
            let mut pool = self.overlays.borrow_mut();
            for o in pool.iter() {
                if let Some(m) = o.mark.borrow_mut().take() {
                    self.buffer.delete_mark(&m);
                }
            }
            while pool.len() < boxes.len() {
                pool.push(self.new_overlay());
            }
            // Hanging indents stay on their lines between restyles (tags move with the text);
            // dropping and re-adding them 25 ms later made wrapped task lines jump on every key.
            let mut indents: std::collections::HashMap<String, Vec<(i32, i32)>> = Default::default();
            for (i, o) in pool.iter().enumerate() {
                match boxes.get(i) {
                    Some(tb) => {
                        let iter = self.buffer.iter_at_offset(tb.offset);
                        *o.mark.borrow_mut() = Some(self.buffer.create_mark(None, &iter, true));
                        o.check.set_active(tb.checked);
                        o.check.set_visible(true);
                        o.last.set((-1, -1));
                        let (tx, lx) = o.indent.get();
                        if (tx, lx) != (-1, -1) {
                            let mut ls = iter;
                            ls.set_line_offset(0);
                            let mut le = ls;
                            if !le.ends_line() {
                                le.forward_to_line_end();
                            }
                            let name = format!("ti-{tx}-{lx}");
                            indents.entry(name.clone()).or_default().push((ls.offset(), le.offset()));
                            *o.indent_tag.borrow_mut() = Some(name);
                        } else {
                            *o.indent_tag.borrow_mut() = None;
                        }
                    }
                    None => {
                        o.check.set_visible(false);
                        o.indent.set((-1, -1));
                        *o.indent_tag.borrow_mut() = None;
                    }
                }
            }
            let mut names = Vec::new();
            self.buffer.tag_table().foreach(|t| {
                if let Some(n) = t.name().filter(|n| n.starts_with("ti-")) {
                    names.push(n.to_string());
                }
            });
            for name in names {
                markdown::sync_tag(&self.buffer, &name, indents.remove(&name).unwrap_or_default());
            }
        }
        self.syncing.set(false);
        self.sync_embeds(&image_refs);
        self.place_overlays();
        self.settle();
    }

    /// Remove the spacing tags of the previous restyle from their lines (they are not part of
    /// `markdown::highlight`'s tag set, and the lines they sit on may have changed).
    fn clear_layout_tags(&self) {
        for img in self.images.borrow().iter() {
            let (Some(mark), Some(name)) = (img.mark.borrow().clone(), img.gap_tag.borrow_mut().take()) else { continue };
            if mark.is_deleted() {
                continue;
            }
            // a table's source changes length as it is edited: clear the tag everywhere
            let (a, b) = if img.table.is_some() { self.buffer.bounds() } else { self.embed_tag_range(img, &self.buffer.iter_at_mark(&mark)) };
            self.buffer.remove_tag_by_name(&name, &a, &b);
            img.spaced.set(false);
        }
    }

    fn embed_tag_range(&self, img: &EmbedOverlay, it: &gtk::TextIter) -> (gtk::TextIter, gtk::TextIter) {
        let kind = img.kind;
        let mut end = *it;
        if kind == markdown::EmbedKind::Table {
            // the room for the grid goes on the table's last line
            end.forward_chars(img.span);
            let mut start = end;
            start.set_line_offset(0);
            return (start, end);
        }
        if kind == markdown::EmbedKind::Math {
            end.forward_char();
        } else if !end.ends_line() {
            end.forward_to_line_end();
        }
        (*it, end)
    }

    /// Keep one widget per embed; widgets are reused while their source is unchanged.
    fn sync_embeds(self: &Rc<Self>, refs: &[markdown::Embed]) {
        use markdown::EmbedKind as K;
        let mut pool = self.images.borrow_mut();
        for img in pool.iter() {
            if let Some(m) = img.mark.borrow_mut().take() {
                self.buffer.delete_mark(&m);
            }
        }
        let mut next: Vec<EmbedOverlay> = Vec::new();
        for r in refs {
            let key = format!("{}:{}", r.kind as u8, r.src);
            let found = pool.iter().position(|i| match &i.table {
                Some(t) => r.kind == K::Table && *t.key.borrow() == r.src,
                None => i.key == key,
            });
            let img = match found {
                Some(p) => {
                    let img = pool.remove(p);
                    if let Some(t) = &img.table {
                        t.range.set((r.offset, r.offset + r.span));
                        let (_, h) = t.natural_size();
                        img.height.set(h);
                    }
                    img
                }
                None => {
                    let mut table = None;
                    let (widget, width, height): (gtk::Widget, i32, i32) = match r.kind {
                        K::Table => {
                            let Some(model) = table::parse(&r.src) else { continue };
                            let ui = self.clone();
                            let commit: table::Commit = Rc::new(move |(a, b), text| ui.replace_range(a, b, text));
                            let t = table::Table::new(&r.src, model, (r.offset, r.offset + r.span), commit);
                            let (w, h) = t.natural_size();
                            // a holder clips the grid when it is scrolled partly out of view
                            let holder = gtk::Fixed::builder().halign(gtk::Align::Start).valign(gtk::Align::Start).overflow(gtk::Overflow::Hidden).visible(false).build();
                            holder.put(&t.root, 0.0, 0.0);
                            self.editor_scroll.add_overlay(&holder);
                            self.editor_scroll.set_clip_overlay(&holder, true);
                            table = Some(t);
                            (holder.upcast(), w, h)
                        }
                        K::Image => {
                            let Some((pic, w, h)) = images::resolve(&r.src).and_then(|p| images::picture(&p)) else { continue };
                            (pic.upcast(), w, h)
                        }
                        K::Math | K::BlockMath => {
                            let label = gtk::Label::builder()
                                .label(math::render(r.src.trim()))
                                .css_classes(["math-label", if r.kind == K::BlockMath { "math-display" } else { "math-inline" }])
                                .halign(gtk::Align::Start)
                                .valign(gtk::Align::Start)
                                .build();
                            let (_, w, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
                            let (_, h, _, _) = label.measure(gtk::Orientation::Vertical, -1);
                            (label.upcast(), w, h)
                        }
                    };
                    if table.is_none() {
                        self.image_layer.put(&widget, 0.0, 0.0);
                        widget.set_opacity(0.0);
                    }
                    EmbedOverlay {
                        kind: r.kind,
                        key,
                        widget,
                        width,
                        height: Cell::new(height),
                        table,
                        span: r.span,
                        mark: RefCell::new(None),
                        last: Cell::new((i32::MIN, 0)),
                        spaced: Cell::new(false),
                        gap_tag: RefCell::new(None),
                    }
                }
            };
            let iter = self.buffer.iter_at_offset(r.offset);
            *img.mark.borrow_mut() = Some(self.buffer.create_mark(None, &iter, true));
            // the restyle just cleared the spacing: put it back before anything is drawn
            self.space_embed(&img, &iter);
            img.last.set((i32::MIN, 1));
            next.push(img);
        }
        for old in pool.drain(..) {
            if old.table.is_some() {
                self.editor_scroll.remove_overlay(&old.widget);
            } else {
                self.image_layer.remove(&old.widget);
            }
        }
        *pool = next;
    }

    fn space_embed(&self, img: &EmbedOverlay, it: &gtk::TextIter) {
        let (name, prop, value) = match img.kind {
            markdown::EmbedKind::Math => (format!("math-gap-{}", img.width), "letter-spacing", (img.width + 2) * pango::SCALE),
            _ => {
                let gap = img.height.get() + if img.table.is_some() { 4 } else { 12 };
                (format!("img-gap-{gap}"), "pixels-below-lines", gap)
            }
        };
        let table = self.buffer.tag_table();
        if table.lookup(&name).is_none() {
            let tag = gtk::TextTag::new(Some(&name));
            tag.set_property(prop, value);
            table.add(&tag);
        }
        let (a, b) = self.embed_tag_range(img, it);
        self.buffer.apply_tag_by_name(&name, &a, &b);
        *img.gap_tag.borrow_mut() = Some(name);
        img.spaced.set(true);
    }

    /// Put each embed where its source is.
    fn place_images(&self) -> bool {
        use markdown::EmbedKind as K;
        let mut moved = false;
        let view_h = self.view.height();
        for img in self.images.borrow().iter() {
            let Some(mark) = img.mark.borrow().clone() else { continue };
            if mark.is_deleted() {
                continue;
            }
            let it = self.buffer.iter_at_mark(&mark);
            if !img.spaced.get() {
                self.space_embed(img, &it);
                moved = true;
            }
            if let Some(t) = &img.table {
                // the grid sits where its (hidden) source starts; the holder clips what is scrolled out
                let (w, h) = t.natural_size();
                if h != img.height.get() {
                    img.height.set(h);
                    img.spaced.set(false); // the room reserved below changes with the height
                    moved = true;
                }
                let (y, _) = self.view.line_yrange(&it);
                let (wx, wy) = self.view.buffer_to_window_coords(gtk::TextWindowType::Widget, self.view.left_margin(), y);
                let (top, bottom) = (wy.max(0), (wy + h).min(view_h));
                let holder = img.widget.downcast_ref::<gtk::Fixed>().expect("table holder");
                if bottom <= top {
                    if img.last.get().0 != i32::MIN {
                        img.last.set((i32::MIN, 0));
                        holder.set_visible(false);
                        moved = true;
                    }
                    continue;
                }
                let pos = (wx, wy);
                if img.last.get() != pos || holder.height_request() != bottom - top || holder.width_request() != w {
                    img.last.set(pos);
                    holder.set_margin_start(wx.max(0));
                    holder.set_margin_top(top);
                    holder.set_size_request(w, bottom - top);
                    holder.move_(&t.root, 0.0, (wy - top) as f64);
                    holder.set_visible(true);
                    moved = true;
                }
                continue;
            }
            let (bx, by) = match img.kind {
                K::Math => {
                    // line geometry from a visible neighbour of the (collapsed) source
                    let rect = if !it.starts_line() {
                        let mut p = it;
                        p.backward_char();
                        Some(self.view.iter_location(&p))
                    } else {
                        let mut e = it;
                        e.forward_chars(img.span);
                        (!e.ends_line()).then(|| self.view.iter_location(&e))
                    };
                    let x = self.view.iter_location(&it).x();
                    match rect {
                        Some(r) => (x, r.y() + (r.height() - img.height.get()) / 2),
                        None => {
                            let (y, h) = self.view.line_yrange(&it);
                            (x, y + (h - img.height.get()) / 2)
                        }
                    }
                }
                _ => {
                    let (y, h) = self.view.line_yrange(&it);
                    (self.view.left_margin(), y + h - (img.height.get() + 12) + 6)
                }
            };
            let (wx, wy) = self.view.buffer_to_window_coords(gtk::TextWindowType::Widget, bx, by);
            let visible = wy + img.height.get() > 0 && wy < view_h;
            let pos = if visible { (wx, wy) } else { (i32::MIN, 0) };
            if img.last.get() != pos {
                moved = true;
                img.last.set(pos);
                if visible {
                    self.image_layer.move_(&img.widget, wx as f64, wy as f64);
                }
                img.widget.set_opacity(if visible { 1.0 } else { 0.0 });
            }
        }
        moved
    }

    fn new_overlay(self: &Rc<Self>) -> Overlay {
        let check = gtk::CheckButton::builder()
            .css_classes(["m3-check"])
            .focusable(false)
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Start)
            .visible(false)
            .build();
        check.set_focus_on_click(false);
        let mark: Rc<RefCell<Option<gtk::TextMark>>> = Rc::default();
        {
            let (ui, mark, syncing) = (self.clone(), mark.clone(), self.syncing.clone());
            check.connect_toggled(move |c| {
                if syncing.get() {
                    return;
                }
                // read before editing: the edit restyles and may remap this widget
                let checked = c.is_active();
                let Some(mark) = mark.borrow().clone() else { return };
                if mark.is_deleted() {
                    return;
                }
                // the mark sits on "[": flip the character after it between " " and "x"
                let off = ui.buffer.iter_at_mark(&mark).offset();
                ui.replace_range(off + 1, off + 2, if checked { "x" } else { " " });
            });
        }
        self.editor_scroll.add_overlay(&check);
        self.editor_scroll.set_clip_overlay(&check, true);
        Overlay { check, mark, last: Cell::new((-1, -1)), indent: Cell::new((-1, -1)), indent_tag: RefCell::new(None) }
    }

    /// Put each checkbox over the space reserved for its `[ ]` and give the task line a hanging
    /// indent, so wrapped text lines up under the first line's text instead of under the box.
    fn place_overlays(&self) -> bool {
        let mut moved = false;
        let view_h = self.view.height();
        for o in self.overlays.borrow().iter() {
            let Some(mark) = o.mark.borrow().clone() else { continue };
            if mark.is_deleted() || !o.check.is_visible() {
                continue;
            }
            let it = self.buffer.iter_at_mark(&mark);
            let r = self.view.iter_location(&it);
            let mut ls = it;
            ls.set_line_offset(0);
            let line_x = self.view.iter_location(&ls).x();
            let mut text = it;
            text.forward_chars(4); // "[ ] "
            let rt = self.view.iter_location(&text);
            if rt.y() == r.y() && o.indent.get() != (rt.x(), line_x) {
                self.set_task_indent(o, &ls, rt.x(), line_x);
                moved = true;
            }
            let mut e = it;
            e.forward_chars(3);
            let r2 = self.view.iter_location(&e);
            // measure() includes the margins that are used for positioning: take them back out
            let (_, mw, _, _) = o.check.measure(gtk::Orientation::Horizontal, -1);
            let (_, mh, _, _) = o.check.measure(gtk::Orientation::Vertical, -1);
            let w = mw - o.check.margin_start() - o.check.margin_end();
            let h = mh - o.check.margin_top() - o.check.margin_bottom();
            let span = if r2.y() == r.y() { r2.x() - r.x() } else { w };
            let (wx, wy) = self.view.buffer_to_window_coords(gtk::TextWindowType::Widget, r.x() + (span - w) / 2, r.y() + (r.height() - h) / 2);
            let inside = wx >= 0 && wy >= 0 && wy + h <= view_h;
            let pos = if inside { (wx, wy) } else { (i32::MIN, i32::MIN) };
            if o.last.get() != pos {
                moved = true;
                o.last.set(pos);
                if inside {
                    o.check.set_margin_start(wx);
                    o.check.set_margin_top(wy);
                }
                o.check.set_opacity(if inside { 1.0 } else { 0.0 });
                o.check.set_can_target(inside);
            }
        }
        moved
    }

    /// Hanging indent for one task line: the first line starts at `line_x`, wrapped ones at `text_x`.
    fn set_task_indent(&self, o: &Overlay, line_start: &gtk::TextIter, text_x: i32, line_x: i32) {
        let name = format!("ti-{text_x}-{line_x}");
        let table = self.buffer.tag_table();
        if table.lookup(&name).is_none() {
            let tag = gtk::TextTag::new(Some(&name));
            // GTK: the first line starts at `left-margin`, wrapped lines at `left-margin - indent`
            tag.set_property("left-margin", line_x);
            tag.set_property("indent", line_x - text_x);
            table.add(&tag);
        }
        let mut end = *line_start;
        if !end.ends_line() {
            end.forward_to_line_end();
        }
        if let Some(old) = o.indent_tag.borrow_mut().take() {
            self.buffer.remove_tag_by_name(&old, line_start, &end);
        }
        self.buffer.apply_tag_by_name(&name, line_start, &end);
        *o.indent_tag.borrow_mut() = Some(name);
        o.indent.set((text_x, line_x));
    }

    /// Reposition the checkboxes shortly after the layout changed, repeating until two passes in a
    /// row move nothing (the text view validates its layout lazily, so positions settle over a few
    /// frames). Never call `place_overlays` directly from a signal that GTK emits during its own
    /// layout pass (adjustment changes, size allocation): asking the text view for positions or
    /// touching tags there re-enters layout validation and corrupts memory. A main-loop timeout
    /// runs outside of it.
    fn settle(self: &Rc<Self>) {
        self.settle_left.set(40);
        self.settle_quiet.set(0);
        if !self.ticking.replace(true) {
            self.settle_step();
        }
    }

    fn settle_step(self: &Rc<Self>) {
        let ui = self.clone();
        glib::timeout_add_local_once(Duration::from_millis(25), move || {
            let moved = ui.place_overlays() | ui.place_images();
            ui.settle_quiet.set(if moved { 0 } else { ui.settle_quiet.get() + 1 });
            let left = ui.settle_left.get().saturating_sub(1);
            ui.settle_left.set(left);
            if left == 0 || ui.settle_quiet.get() >= 3 {
                ui.ticking.set(false);
            } else {
                ui.settle_step();
            }
        });
    }

    /// Replace `[start, end)` as one atomic edit. GTK invalidates text iterators on *any*
    /// buffer change (tag changes included), so nothing may restyle between the delete and the
    /// insert; the restyle/save bookkeeping runs once afterwards, outside the caller's event handler.
    pub fn replace_range(self: &Rc<Self>, start: i32, end: i32, text: &str) {
        self.suppress.set(true);
        self.buffer.begin_user_action();
        let (mut a, mut b) = (self.buffer.iter_at_offset(start), self.buffer.iter_at_offset(end));
        self.buffer.delete(&mut a, &mut b);
        let mut at = self.buffer.iter_at_offset(start);
        self.buffer.insert(&mut at, text);
        self.buffer.end_user_action();
        self.suppress.set(false);
        let ui = self.clone();
        glib::idle_add_local_once(move || ui.on_changed());
    }

    fn on_changed(self: &Rc<Self>) {
        if self.loading.get() || self.suppress.get() {
            return;
        }
        self.last_edit.set(std::time::Instant::now());
        self.restyle();
        self.schedule_preview();
        self.update_completion();
        let Some(id) = self.current.borrow().clone() else { return };
        let (s, e) = self.buffer.bounds();
        let text = self.buffer.text(&s, &e, false).to_string();
        if let Some(n) = self.notes.borrow_mut().iter_mut().find(|n| n.id == id) {
            n.set_text(text);
        }
        self.refresh_title();
        self.dirty.set(true);
        if let Some(src) = self.save_timer.borrow_mut().take() {
            src.remove();
        }
        let ui = self.clone();
        let src = glib::timeout_add_local_once(Duration::from_millis(600), move || {
            ui.save_timer.borrow_mut().take();
            if ui.flush() {
                ui.refresh_list();
            }
        });
        *self.save_timer.borrow_mut() = Some(src);
    }
}

// ---------- UI construction ----------

fn fmt_button(label: &str, markup: bool) -> gtk::Button {
    let b = gtk::Button::new();
    let l = gtk::Label::new(None);
    if markup {
        l.set_markup(label);
    } else {
        l.set_text(label);
    }
    b.set_child(Some(&l));
    b.add_css_class("fmt-btn");
    b
}

fn fmt_icon_button(glyph: char, fallback: &str, label: &str) -> gtk::Button {
    let content = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
    content.append(&icon(glyph, fallback));
    content.append(&gtk::Label::new(Some(label)));
    let b = gtk::Button::builder().child(&content).css_classes(["fmt-btn"]).build();
    b.set_halign(gtk::Align::Fill);
    b
}

fn fmt_group(buttons: &[&gtk::Button]) -> gtk::Box {
    let g = gtk::Box::builder().spacing(4).css_classes(["fmt-group"]).homogeneous(false).build();
    for b in buttons {
        g.append(*b);
    }
    g
}

fn build_format_popover(buffer: &gtk::TextBuffer) -> gtk::Popover {
    let buf = buffer.clone();
    let hook = |b: &gtk::Button, f: Box<dyn Fn(&gtk::TextBuffer)>| {
        let buf = buf.clone();
        b.connect_clicked(move |_| f(&buf));
    };

    let h1 = fmt_button("Title", false);
    let h2 = fmt_button("Heading", false);
    let h3 = fmt_button("Subheading", false);
    hook(&h1, Box::new(|b| format::toggle_prefix(b, "# ")));
    hook(&h2, Box::new(|b| format::toggle_prefix(b, "## ")));
    hook(&h3, Box::new(|b| format::toggle_prefix(b, "### ")));

    let bold = fmt_button("<b>B</b>", true);
    let italic = fmt_button("<i>I</i>", true);
    let strike = fmt_button("<s>S</s>", true);
    let code = fmt_button("<tt>`code`</tt>", true);
    hook(&bold, Box::new(|b| format::wrap(b, "**", "**", "bold")));
    hook(&italic, Box::new(|b| format::wrap(b, "*", "*", "italic")));
    hook(&strike, Box::new(|b| format::wrap(b, "~~", "~~", "strike")));
    hook(&code, Box::new(|b| format::wrap(b, "`", "`", "code")));

    let bullets = fmt_icon_button(MDI_LIST_BULLETED, "view-list-symbolic", "List");
    let numbers = fmt_icon_button(MDI_LIST_NUMBERED, "view-list-ordered-symbolic", "Numbered");
    let tasks = fmt_icon_button(MDI_LIST_CHECKS, "object-select-symbolic", "Tasks");
    hook(&bullets, Box::new(|b| format::toggle_prefix(b, "- ")));
    hook(&numbers, Box::new(|b| format::toggle_prefix(b, "1. ")));
    hook(&tasks, Box::new(|b| format::toggle_prefix(b, "- [ ] ")));

    let quote = fmt_icon_button(MDI_QUOTE, "format-indent-more-symbolic", "Quote");
    let block = fmt_icon_button(MDI_CODE_BRACES, "utilities-terminal-symbolic", "Code block");
    let link = fmt_icon_button(MDI_LINK, "insert-link-symbolic", "Link");
    hook(&quote, Box::new(|b| format::toggle_prefix(b, "> ")));
    hook(&block, Box::new(|b| format::wrap(b, "```\n", "\n```", "code")));
    hook(&link, Box::new(|b| format::wrap(b, "[", "](https://)", "text")));

    let col = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    col.append(&fmt_group(&[&h1, &h2, &h3]));
    col.append(&fmt_group(&[&bold, &italic, &strike, &code]));
    col.append(&fmt_group(&[&bullets, &numbers, &tasks]));
    col.append(&fmt_group(&[&quote, &block, &link]));

    let pop = gtk::Popover::new();
    pop.add_css_class("m3-popover");
    pop.set_child(Some(&col));
    pop
}

fn build_ui(app: &adw::Application) {
    gtk::Window::set_default_icon_name(APP_ID);
    if let Some(settings) = gtk::Settings::default() {
        // no beep when the cursor cannot move (e.g. Down on the last line)
        settings.set_gtk_error_bell(false);
    }
    // `cargo run` has no installed icon: look in the source tree too
    #[cfg(debug_assertions)]
    if let Some(d) = gdk::Display::default() {
        gtk::IconTheme::for_display(&d).add_search_path(concat!(env!("CARGO_MANIFEST_DIR"), "/data/icons"));
    }
    let css = gtk::CssProvider::new();
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("no display"),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_USER + 2,
    );

    // --- editor ---
    let buffer = gtk::TextBuffer::new(None);
    markdown::setup(&buffer);
    let view = gtk::TextView::with_buffer(&buffer);
    view.add_css_class("note-text");
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_left_margin(32);
    view.set_right_margin(32);
    view.set_top_margin(16);
    view.set_bottom_margin(48);
    view.set_pixels_below_lines(4);
    view.set_pixels_inside_wrap(4);
    let (comp_pop, comp_list) = complete::build_completion_popover();
    comp_pop.set_parent(&view);
    let sel_pop = complete::build_sel_toolbar(&buffer);
    sel_pop.set_parent(&view);
    let relative_numbers = Rc::new(Cell::new(store::load_settings().get("relative_numbers").is_some_and(|v| v == "true")));
    let gutter = chrome::build_gutter(&view, relative_numbers.clone());
    view.set_gutter(gtk::TextWindowType::Left, Some(&gutter));
    // overlay scrollbars take no width: a classic scrollbar appearing/disappearing re-wraps the
    // text, which flips the scrollbar again (flicker while typing on a wrapping line)
    let scroller = gtk::ScrolledWindow::builder().child(&view).vexpand(true).hexpand(true).overlay_scrolling(true).build();

    // rendered preview pane (read-only, own buffer)
    let preview_buf = gtk::TextBuffer::new(None);
    preview::setup(&preview_buf);
    let preview_view = gtk::TextView::with_buffer(&preview_buf);
    preview_view.add_css_class("preview-text");
    preview_view.set_editable(false);
    preview_view.set_cursor_visible(false);
    preview_view.set_wrap_mode(gtk::WrapMode::WordChar);
    preview_view.set_left_margin(32);
    preview_view.set_right_margin(32);
    preview_view.set_top_margin(16);
    preview_view.set_bottom_margin(48);
    let preview_scroll = gtk::ScrolledWindow::builder()
        .child(&preview_view)
        .vexpand(true)
        .hexpand(true)
        .visible(false)
        .css_classes(["preview-pane"])
        .build();
    let body = gtk::Box::builder().homogeneous(true).vexpand(true).build();
    let editor_overlay = gtk::Overlay::builder().child(&scroller).hexpand(true).vexpand(true).build();
    let image_layer = gtk::Fixed::builder().can_target(false).can_focus(false).overflow(gtk::Overflow::Hidden).build();
    editor_overlay.add_overlay(&image_layer);
    editor_overlay.set_clip_overlay(&image_layer, true);
    body.append(&editor_overlay);
    body.append(&preview_scroll);

    let empty = adw::StatusPage::builder()
        .icon_name("document-edit-symbolic")
        .title("No note selected")
        .description("Pick a note from the list, or start a new one")
        .build();
    let empty_new = gtk::Button::builder()
        .label("New note")
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    empty.set_child(Some(&empty_new));
    let stack = gtk::Stack::builder().transition_type(gtk::StackTransitionType::Crossfade).build();
    stack.add_named(&body, Some("editor"));
    stack.add_named(&empty, Some("empty"));

    let format_btn = gtk::MenuButton::builder()
        .child(&gtk::Label::new(Some("Aa")))
        .tooltip_text("Text formatting")
        .popover(&build_format_popover(&buffer))
        .css_classes(["tonal-circle"])
        .valign(gtk::Align::Center)
        .build();
    let preview_btn = gtk::ToggleButton::builder()
        .child(&icon(MDI_EYE_OFF, "view-conceal-symbolic"))
        .tooltip_text("Hide markup while editing (Ctrl+Shift+E)")
        .css_classes(["tonal-circle"])
        .valign(gtk::Align::Center)
        .active(true)
        .build();
    let mode_btns: Vec<gtk::ToggleButton> = [
        (MDI_PENCIL, "document-edit-symbolic", "Edit"),
        (MDI_SPLIT, "view-dual-symbolic", "Side by side (Ctrl+P)"),
        (MDI_EYE, "view-reveal-symbolic", "Preview (Ctrl+E)"),
    ]
    .iter()
    .enumerate()
    .map(|(i, (g, f, tip))| {
        gtk::ToggleButton::builder()
            .child(&icon(*g, f))
            .tooltip_text(*tip)
            .active(i == 0)
            .css_classes(["fmt-btn", "mode-btn"])
            .build()
    })
    .collect();
    let mode_group = gtk::Box::builder().spacing(2).css_classes(["fmt-group", "mode-group"]).valign(gtk::Align::Center).build();
    for b in &mode_btns {
        mode_group.append(b);
    }
    let ws_btn = gtk::MenuButton::builder()
        .css_classes(["ws-pill"])
        .valign(gtk::Align::Center)
        .tooltip_text("Move to a workspace")
        .build();
    ws_btn.set_child(Some(&workspaces::ws_icon("folder")));
    let ws_popover = gtk::Popover::builder().css_classes(["m3-popover"]).build();
    ws_btn.set_popover(Some(&ws_popover));
    let tags_btn = gtk::MenuButton::builder()
        .child(&gtk::Label::new(Some("# tags")))
        .tooltip_text("Tags")
        .css_classes(["ws-pill", "tags-pill"])
        .valign(gtk::Align::Center)
        .build();
    let tags_popover = gtk::Popover::builder().css_classes(["m3-popover"]).build();
    tags_btn.set_popover(Some(&tags_popover));
    let more_btn = gtk::MenuButton::builder()
        .child(&icon(MDI_DOTS, "view-more-symbolic"))
        .tooltip_text("More")
        .css_classes(["tonal-circle"])
        .valign(gtk::Align::Center)
        .build();
    let more_popover = gtk::Popover::builder().css_classes(["m3-popover"]).build();
    more_btn.set_popover(Some(&more_popover));
    let top_confirm = gtk::Label::new(Some("Click to confirm"));
    let top_content = gtk::Box::builder().spacing(8).halign(gtk::Align::Center).build();
    top_content.append(&icon(MDI_DELETE, "user-trash-symbolic"));
    top_content.append(&top_confirm);
    let delete_btn = gtk::Button::builder()
        .child(&top_content)
        .tooltip_text("Move note to trash")
        .css_classes(["tonal-circle", "danger"])
        .valign(gtk::Align::Center)
        .build();
    let title_label = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(pango::EllipsizeMode::End)
        .css_classes(["editor-title"])
        .build();
    let date = gtk::Label::builder().css_classes(["editor-date"]).halign(gtk::Align::Start).hexpand(true).build();

    let nav_btn = |g: char, f: &str, tip: &str| {
        gtk::Button::builder()
            .child(&icon(g, f))
            .tooltip_text(tip)
            .css_classes(["tonal-circle"])
            .valign(gtk::Align::Center)
            .sensitive(false)
            .build()
    };
    let back_btn = nav_btn(MDI_ARROW_LEFT, "go-previous-symbolic", "Back (Alt+Left)");
    let fwd_btn = nav_btn(MDI_ARROW_RIGHT, "go-next-symbolic", "Forward (Alt+Right)");
    let focus_btn = nav_btn(MDI_FULLSCREEN, "view-fullscreen-symbolic", "Distraction free (Ctrl+Shift+D)");
    focus_btn.set_sensitive(true);
    let spacer = || gtk::Box::builder().hexpand(true).build();

    let topbar = gtk::Box::builder().spacing(8).margin_top(12).margin_start(12).margin_end(12).build();
    topbar.append(&back_btn);
    topbar.append(&fwd_btn);
    topbar.append(&focus_btn);
    topbar.append(&spacer());
    topbar.append(&mode_group);
    topbar.append(&spacer());
    topbar.append(&format_btn);
    topbar.append(&more_btn);
    topbar.append(&delete_btn);
    topbar.append(&gtk::WindowControls::new(gtk::PackType::End));
    let topbar_handle = gtk::WindowHandle::new();
    topbar_handle.set_child(Some(&topbar));

    // metadata row under the toolbar: workspace pill + date
    let meta_row = gtk::Box::builder().spacing(12).css_classes(["meta-row"]).build();
    meta_row.append(&ws_btn);
    meta_row.append(&tags_btn);
    let images_btn = gtk::Button::builder()
        .child(&gtk::Label::new(Some("images")))
        .tooltip_text("View, add and delete images")
        .css_classes(["tag-chip"])
        .valign(gtk::Align::Center)
        .build();
    images_btn.set_visible(false); // reachable from the ⋮ menu
    meta_row.append(&images_btn);
    meta_row.append(&date);
    let vim_label = gtk::Label::builder().label("NORMAL").css_classes(["vim-mode"]).visible(false).valign(gtk::Align::Center).build();
    meta_row.append(&vim_label);

    let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).hexpand(true).css_classes(["editor-card"]).build();
    card.set_overflow(gtk::Overflow::Hidden);
    card.append(&topbar_handle);
    card.append(&title_label);
    card.append(&meta_row);
    let backlinks = gtk::Box::builder().spacing(8).css_classes(["backlinks"]).visible(false).build();
    // Vim "/" search bar
    let find_label = gtk::Label::builder().label("/").css_classes(["find-prefix"]).build();
    let find_entry = gtk::Entry::builder().placeholder_text("Search in note").hexpand(true).css_classes(["find-entry"]).build();
    let find_count = gtk::Label::builder().css_classes(["find-count"]).build();
    let find_bar = gtk::Box::builder().spacing(10).css_classes(["find-bar"]).visible(false).build();
    find_bar.append(&find_label);
    find_bar.append(&find_entry);
    find_bar.append(&find_count);
    card.append(&stack);
    card.append(&find_bar);
    card.append(&backlinks);

    // --- navigation pane: workspaces (like Inkdrop's notebooks) ---
    let controls = gtk::WindowControls::new(gtk::PackType::Start);
    let nav_title = gtk::Label::builder().label("Scribere").xalign(0.0).css_classes(["sidebar-title"]).build();
    let nav_head = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .margin_top(12)
        .margin_start(16)
        .margin_end(12)
        .margin_bottom(8)
        .build();
    nav_head.append(&controls);
    nav_title.set_visible(false); // the window already carries the name
    nav_head.append(&nav_title);
    let nav_handle = gtk::WindowHandle::new();
    nav_handle.set_child(Some(&nav_head));

    let all_bar = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).margin_start(8).margin_end(8).build();
    let ws_bar = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(2)
        .margin_start(8)
        .margin_end(8)
        .css_classes(["ws-bar"])
        .build();
    let edit_ws_btn = gtk::Button::builder()
        .child(&icon(workspaces::ICON_PENCIL, "document-edit-symbolic"))
        .tooltip_text("Edit workspace")
        .css_classes(["tonal-circle", "mini"])
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    let add_ws_btn = gtk::Button::builder()
        .child(&icon(MDI_PLUS, "list-add-symbolic"))
        .tooltip_text("New workspace")
        .css_classes(["tonal-circle", "mini"])
        .valign(gtk::Align::Center)
        .build();
    let section = gtk::Box::builder().spacing(6).margin_start(16).margin_end(8).margin_top(12).margin_bottom(4).build();
    section.append(&gtk::Label::builder().label("Workspaces").xalign(0.0).hexpand(true).css_classes(["nav-section"]).build());
    section.append(&edit_ws_btn);
    section.append(&add_ws_btn);
    let tag_bar = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).margin_start(8).margin_end(8).build();
    let tag_head = gtk::Box::builder().margin_start(16).margin_end(8).margin_top(12).margin_bottom(4).visible(false).build();
    tag_head.append(&gtk::Label::builder().label("Tags").xalign(0.0).hexpand(true).css_classes(["nav-section"]).build());
    let side = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
    side.append(&ws_bar);
    side.append(&tag_head);
    side.append(&tag_bar);
    let ws_scroll = gtk::ScrolledWindow::builder()
        .child(&side)
        .vexpand(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    let nav = gtk::Box::builder().orientation(gtk::Orientation::Vertical).width_request(170).css_classes(["nav-pane"]).build();
    nav.append(&nav_handle);
    nav.append(&all_bar);
    nav.append(&section);
    nav.append(&ws_scroll);

    // --- note list pane ---
    let list_title = gtk::Label::builder().label("All notes").xalign(0.0).css_classes(["sidebar-title"]).build();
    let count = gtk::Label::builder().xalign(0.0).css_classes(["sidebar-count"]).build();
    let search = gtk::SearchEntry::builder().placeholder_text("Search notes").css_classes(["m3-search"]).build();
    let new_btn = gtk::Button::builder()
        .child(&icon(MDI_PLUS, "list-add-symbolic"))
        .tooltip_text("New note (Ctrl+N)")
        .css_classes(["tonal-circle", "accent"])
        .valign(gtk::Align::Center)
        .build();
    let folder_btn = gtk::Button::builder()
        .child(&icon('\u{F0257}', "folder-new-symbolic"))
        .tooltip_text("New folder")
        .css_classes(["tonal-circle"])
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    let titles = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).hexpand(true).build();
    titles.append(&list_title);
    titles.append(&count);
    titles.set_halign(gtk::Align::Center);
    list_title.set_xalign(0.5);
    count.set_xalign(0.5);
    count.set_visible(false);
    let nav_toggle = gtk::Button::builder()
        .child(&icon(MDI_SIDEBAR, "sidebar-show-symbolic"))
        .tooltip_text("Show or hide the workspace list")
        .css_classes(["tonal-circle"])
        .valign(gtk::Align::Center)
        .build();
    let list_head = gtk::Box::builder().spacing(8).margin_top(12).margin_bottom(8).margin_start(8).margin_end(8).build();
    list_head.append(&nav_toggle);
    list_head.append(&titles);
    list_head.append(&folder_btn);
    list_head.append(&new_btn);
    let list_handle = gtk::WindowHandle::new();
    list_handle.set_child(Some(&list_head));

    search.set_margin_start(8);
    search.set_margin_end(8);
    search.set_margin_top(0);
    search.set_margin_bottom(8);

    let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Single).css_classes(["notes-list"]).build();
    list.set_margin_bottom(12);
    let list_scroll = gtk::ScrolledWindow::builder().child(&list).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).margin_top(6).build();
    let list_card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).width_request(250).css_classes(["list-card"]).build();
    list_card.set_overflow(gtk::Overflow::Hidden);
    list_card.append(&list_handle);
    list_card.append(&search);
    list_card.append(&list_scroll);

    // three resizable columns: [ nav | list ] | editor
    let st_panes = store::load_settings();
    let pane_pos = |key: &str, default: i32| st_panes.get(key).and_then(|v| v.parse::<i32>().ok()).filter(|v| *v > 100).unwrap_or(default);
    card.set_width_request(380);
    let sidebar = gtk::Paned::builder()
        .orientation(gtk::Orientation::Horizontal)
        .start_child(&nav)
        .end_child(&list_card)
        .resize_start_child(false)
        .resize_end_child(true)
        .shrink_start_child(false)
        .shrink_end_child(false)
        .wide_handle(true)
        .position(pane_pos("pane.nav", 228))
        .build();
    let root = gtk::Paned::builder()
        .orientation(gtk::Orientation::Horizontal)
        .start_child(&sidebar)
        .end_child(&card)
        .resize_start_child(false)
        .resize_end_child(true)
        .shrink_start_child(false)
        .shrink_end_child(false)
        .wide_handle(true)
        .position(pane_pos("pane.sidebar", 560))
        .build();
    {
        // remember the widths (debounced: dragging fires many notifications)
        let timer: Rc<RefCell<Option<glib::SourceId>>> = Rc::default();
        let save = {
            let (sidebar, root, timer) = (sidebar.clone(), root.clone(), timer.clone());
            Rc::new(move || {
                if let Some(s) = timer.borrow_mut().take() {
                    s.remove();
                }
                let (sidebar, root, timer2) = (sidebar.clone(), root.clone(), timer.clone());
                let id = glib::timeout_add_local_once(Duration::from_millis(400), move || {
                    timer2.borrow_mut().take();
                    store::save_settings(&[
                        ("pane.nav", sidebar.position().to_string()),
                        ("pane.sidebar", root.position().to_string()),
                    ]);
                });
                *timer.borrow_mut() = Some(id);
            })
        };
        let s1 = save.clone();
        sidebar.connect_position_notify(move |_| s1());
        root.connect_position_notify(move |_| save());
    }

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Scribere")
        .default_width(1320)
        .default_height(780)
        .content(&root)
        .build();
    window.add_css_class("notes-window");

    let st0 = store::load_settings();
    let flags: HashMap<String, bool> = settings_ui::FLAGS
        .iter()
        .map(|(k, _, _)| (k.to_string(), st0.get(&format!("ui.{k}")).map_or(!settings_ui::OFF_BY_DEFAULT.contains(k), |v| v == "true")))
        .collect();
    fn w<T: IsA<gtk::Widget>>(x: &T) -> gtk::Widget {
        x.clone().upcast()
    }
    let flag_widgets: Vec<(&'static str, Vec<gtk::Widget>)> = vec![
        ("nav", vec![w(&nav)]),
        ("list", vec![w(&list_card)]),
        ("nav_buttons", vec![w(&back_btn), w(&fwd_btn)]),
        ("focus", vec![w(&focus_btn)]),
        ("modes", vec![w(&mode_group)]),
        ("format", vec![w(&format_btn)]),
        ("more", vec![w(&more_btn)]),
        ("trash", vec![w(&delete_btn)]),
        ("title", vec![w(&title_label)]),
        ("meta", vec![w(&meta_row)]),
        ("search", vec![w(&search)]),
        ("new", vec![w(&new_btn)]),
    ];
    let theme_css = gtk::CssProvider::new();
    let ui = Rc::new(Ui {
        window: window.clone(),
        list: list.clone(),
        count,
        search: search.clone(),
        buffer: buffer.clone(),
        view: view.clone(),
        date,
        stack,
        format_btn,
        preview_btn: preview_btn.clone(),
        comp: RefCell::new(None),
        comp_pop: comp_pop.clone(),
        comp_list: comp_list.clone(),
        dismissed: Cell::new(-1),
        last_edit: Cell::new(std::time::Instant::now()),
        dismissed_len: Cell::new(0),
        accepting: Cell::new(false),
        sel_pop: sel_pop.clone(),
        sel_timer: RefCell::new(None),
        backlinks: backlinks.clone(),
        gutter: gutter.clone(),
        line_numbers: Cell::new(false),
        relative_numbers: relative_numbers.clone(),
        find: RefCell::new(vim::FindState::default()),
        find_bar: find_bar.clone(),
        find_entry: find_entry.clone(),
        find_label: find_label.clone(),
        find_count: find_count.clone(),
        sidebar: sidebar.clone(),
        app: app.clone(),
        theme_css: theme_css.clone(),
        user_themes: RefCell::new(themes::load_user()),
        theme_id: RefCell::new(st0.get("theme").cloned().unwrap_or_else(|| "system".into())),
        spell: RefCell::new(spell::Spell::default()),
        spell_on: Cell::new(st0.get("spell").is_some_and(|v| v == "true")),
        spell_langs: RefCell::new(st0.get("spell_langs").map(|s| s.split(',').filter(|c| !c.is_empty()).map(String::from).collect()).unwrap_or_default()),
        vim_on: Cell::new(st0.get("vim").is_some_and(|v| v == "true")),
        vim: RefCell::new(vim::Vim::default()),
        vim_label: vim_label.clone(),
        flags: RefCell::new(flags),
        flag_widgets,
        all_bar: all_bar.clone(),
        tag_bar: tag_bar.clone(),
        tag_head: tag_head.clone(),
        title_label: title_label.clone(),
        list_title: list_title.clone(),
        focus_mode: Cell::new(false),
        history: RefCell::new(Vec::new()),
        hist_pos: Cell::new(0),
        navigating: Cell::new(false),
        back_btn: back_btn.clone(),
        fwd_btn: fwd_btn.clone(),
        mode: Cell::new(ViewMode::Edit),
        mode_btns: mode_btns.clone(),
        editor_scroll: editor_overlay.clone(),
        preview_scroll: preview_scroll.clone(),
        preview_view: preview_view.clone(),
        preview_links: RefCell::new(Vec::new()),
        preview_timer: RefCell::new(None),
        ws_btn: ws_btn.clone(),
        ws_bar,
        ws_css: gtk::CssProvider::new(),
        edit_ws_btn: edit_ws_btn.clone(),
        workspaces: RefCell::new(store::load_workspaces()),
        selected_ws: RefCell::new(None),
        folders: RefCell::new(store::load_folders()),
        active_folder: RefCell::new(None),
        rows: RefCell::new(Vec::new()),
        folder_btn: folder_btn.clone(),
        collapsed: RefCell::new(
            store::load_settings().get("folders.collapsed").map(|s| s.split(',').filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default(),
        ),
        delete_btn: delete_btn.clone(),
        live: Cell::new(true),
        overlays: RefCell::new(Vec::new()),
        image_layer: image_layer.clone(),
        tag_defs: RefCell::new(store::load_tag_defs()),
        tag_color: Cell::new(0),
        tag_scoped: Cell::new(false),
        images: RefCell::new(Vec::new()),
        syncing: Rc::new(Cell::new(false)),
        ticking: Cell::new(false),
        settle_left: Cell::new(0),
        settle_quiet: Cell::new(0),
        last_cursor: Cell::new((0, 0)),
        css,
        top_disarm: RefCell::new(None),
        notes: RefCell::new(store::load_all()),
        current: RefCell::new(None),
        dirty: Cell::new(false),
        loading: Cell::new(false),
        suppress: Cell::new(false),
        save_timer: RefCell::new(None),
    });

    // "Pinned" / "Notes" headers, only while something is pinned
    {
        let ui = ui.clone();
        list.set_header_func(move |row, before| {
            let notes = ui.notes.borrow();
            let rows = ui.rows.borrow();
            let id = match rows.get(row.index() as usize) {
                Some(folders::Item::Note(id)) if !ui.tree_mode() => id,
                _ => return row.set_header(None::<&gtk::Widget>),
            };
            let Some(n) = notes.iter().find(|n| &n.id == id) else { return row.set_header(None::<&gtk::Widget>) };
            let prev = before
                .and_then(|b| match rows.get(b.index() as usize) {
                    Some(folders::Item::Note(id)) => notes.iter().find(|n| &n.id == id),
                    _ => None,
                })
                .map(|p| p.pinned);
            if notes.iter().any(|n| n.pinned) && prev != Some(n.pinned) {
                let l = gtk::Label::builder().label(if n.pinned { "Pinned" } else { "Notes" }).xalign(0.0).css_classes(["group-header"]).build();
                row.set_header(Some(&l));
            } else {
                row.set_header(None::<&gtk::Widget>);
            }
        });
    }
    // search + workspace filter
    {
        let ui = ui.clone();
        list.set_filter_func(move |row| {
            let notes = ui.notes.borrow();
            let q = ui.search.text().to_lowercase();
            let item = ui.rows.borrow().get(row.index() as usize).cloned();
            let n = match item {
                // folders show only while nothing is searched, and not inside a folded folder
                Some(folders::Item::Folder(id)) => {
                    let parent = ui.folders.borrow().iter().find(|f| f.id == id).and_then(|f| f.parent.clone());
                    return q.trim().is_empty() && !ui.under_collapsed(parent.as_deref());
                }
                Some(folders::Item::Note(id)) => match notes.iter().find(|n| n.id == id) {
                    Some(n) => n,
                    None => return false,
                },
                None => return false,
            };
            if !ui.in_view(n) {
                return false;
            }
            if q.trim().is_empty() && ui.under_collapsed(n.folder.as_deref()) {
                return false;
            }
            // `#tag` words select tags, the rest is searched in the text
            let mut words = Vec::new();
            for w in q.split_whitespace() {
                match w.strip_prefix('#').filter(|t| !t.is_empty()) {
                    Some(tag) if !n.tags.iter().any(|t| t.starts_with(tag)) => return false,
                    Some(_) => {}
                    None => words.push(w),
                }
            }
            let text = n.text.to_lowercase();
            words.iter().all(|w| text.contains(w))
        });
    }
    {
        // a filter hidden in the settings shows up while it is used, then hides again
        let focus = gtk::EventControllerFocus::new();
        let ui2 = ui.clone();
        let ui = ui.clone();
        focus.connect_leave(move |_| {
            if !ui.flag("search") && ui.search.text().is_empty() {
                ui.search.set_visible(false);
            }
        });
        search.add_controller(focus);
        let ui = ui2;
        search.connect_stop_search(move |_| {
            ui.view.grab_focus();
        });
    }
    {
        let ui = ui.clone();
        search.connect_search_changed(move |_| {
            ui.list.invalidate_filter();
            ui.list.invalidate_headers();
            ui.rebuild_tag_bar();
        });
    }
    {
        let ui = ui.clone();
        list.connect_row_selected(move |_, row| {
            if ui.loading.get() {
                return;
            }
            let Some(row) = row else { return };
            let Some(folders::Item::Note(id)) = ui.rows.borrow().get(row.index() as usize).cloned() else { return };
            if ui.current.borrow().as_deref() == Some(id.as_str()) {
                return;
            }
            if ui.select_note(&id) {
                let ui = ui.clone();
                glib::idle_add_local_once(move || ui.refresh_list());
            }
        });
    }
    {
        // a click on a folder row folds / unfolds it
        let u3 = ui.clone();
        list.connect_row_activated(move |_, row| {
            let ui = u3.clone();
            let Some(folders::Item::Folder(id)) = ui.rows.borrow().get(row.index() as usize).cloned() else { return };
            let ui = ui.clone();
            glib::idle_add_local_once(move || ui.toggle_folder(&id));
        });
        ui.install_root_drop();
        let u2 = ui.clone();
        folder_btn.connect_clicked(move |b| {
            let Some(ws) = u2.selected_ws.borrow().clone() else { return };
            u2.prompt_name(b.upcast_ref(), "New folder", "", move |ui, name| ui.create_folder(&name, None, &ws));
        });
    }
    {
        let ui = ui.clone();
        buffer.connect_changed(move |_| ui.on_changed());
    }
    {
        let ui = ui.clone();
        let ui2 = ui.clone();
        empty_new.connect_clicked(move |_| ui2.new_note());
        new_btn.connect_clicked(move |_| ui.new_note());
    }
    {
        let u2 = ui.clone();
        let disarm = arm_confirm(&delete_btn, &top_confirm, move || {
            let id = u2.current.borrow().clone();
            if let Some(id) = id {
                u2.delete_note(&id);
            }
        });
        *ui.top_disarm.borrow_mut() = Some(disarm);
    }
    {
        let ui = ui.clone();
        window.connect_close_request(move |_| {
            ui.flush();
            ui.discard_if_blank(None);
            glib::Propagation::Proceed
        });
    }

    for (i, b) in mode_btns.iter().enumerate() {
        let ui = ui.clone();
        b.connect_clicked(move |_| ui.set_mode([ViewMode::Edit, ViewMode::Split, ViewMode::Preview][i]));
    }
    {
        let click = gtk::GestureClick::new();
        let ui = ui.clone();
        click.connect_released(move |_, _, x, y| ui.preview_click(x, y));
        preview_view.add_controller(click);
    }

    {
        let ui2 = ui.clone();
        more_popover.connect_show(move |p| ui2.fill_more_popover(p));
        let ui2 = ui.clone();
        back_btn.connect_clicked(move |_| ui2.nav(-1));
        let ui2 = ui.clone();
        fwd_btn.connect_clicked(move |_| ui2.nav(1));
        // keep line numbers fresh
        let g = gutter.clone();
        buffer.connect_changed(move |_| g.queue_draw());
        let g = gutter.clone();
        scroller.vadjustment().connect_value_changed(move |_| g.queue_draw());
        let g = gutter.clone();
        buffer.connect_notify_local(Some("cursor-position"), move |_, _| g.queue_draw());
    }

    {
        // Ctrl+click follows [[note links]]
        let click = gtk::GestureClick::new();
        let ui2 = ui.clone();
        click.connect_pressed(move |g, _, x, y| {
            if g.current_event_state().contains(gdk::ModifierType::CONTROL_MASK) && ui2.editor_click(x, y) {
                g.set_state(gtk::EventSequenceState::Claimed);
            }
        });
        view.add_controller(click);
    }
    {
        let ui2 = ui.clone();
        comp_list.connect_row_activated(move |_, row| ui2.comp_accept_at(Some(row.index() as usize)));
        let ui2 = ui.clone();
        view.connect_has_focus_notify(move |v| {
            if !v.has_focus() && !ui2.accepting.get() {
                ui2.comp_hide();
            }
        });
    }

    {
        let ui2 = ui.clone();
        add_ws_btn.connect_clicked(move |_| ui2.open_workspace_dialog(None));
        let ui2 = ui.clone();
        focus_btn.connect_clicked(move |_| ui2.set_focus_mode(!ui2.focus_mode.get()));
    }

    {
        // Vim search bar: incremental search while typing, Enter keeps it, Escape cancels
        let ui2 = ui.clone();
        find_entry.connect_changed(move |e| ui2.find_changed(&e.text()));
        let ui2 = ui.clone();
        find_entry.connect_activate(move |_| ui2.find_commit());
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let ui2 = ui.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gdk::Key::Escape {
                ui2.find_cancel();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        find_entry.add_controller(keys);
    }

    // live preview: toggle, cursor-driven reveal, keep checkboxes aligned on resize
    {
        let ui = ui.clone();
        preview_btn.connect_toggled(move |b| {
            ui.live.set(b.is_active());
            ui.restyle();
        });
    }
    {
        let ui = ui.clone();
        buffer.connect_notify_local(Some("cursor-position"), move |_, _| {
            if !ui.loading.get() && !ui.suppress.get() {
                // completion opens on typing only; a pure cursor move just closes an open popup
                if ui.comp_visible() {
                    let ui2 = ui.clone();
                    glib::idle_add_local_once(move || {
                        if ui2.last_edit.get().elapsed() > Duration::from_millis(80) {
                            ui2.comp_hide();
                        }
                    });
                }
                ui.schedule_sel_toolbar();
            }
            if !ui.loading.get() && !ui.suppress.get() && ui.cursor_lines() != ui.last_cursor.get() {
                ui.restyle();
            }
        });
    }
    {
        // content height changes when the text reflows (window resize, edits)
        let ui = ui.clone();
        scroller.vadjustment().connect_changed(move |_| ui.settle());
    }
    {
        // the checkboxes live outside the text view now: follow it while scrolling
        let ui = ui.clone();
        scroller.vadjustment().connect_value_changed(move |_| ui.settle());
    }

    // drop images on the editor (files, pictures, paths or image URLs): copy into the images
    // folder and link them right away. An async target lets us pick the best format ourselves:
    // file managers also offer the file name as plain text, which must not win.
    {
        let formats = gdk::ContentFormatsBuilder::new()
            .add_type(gdk::FileList::static_type())
            .add_type(gdk::Texture::static_type())
            .add_mime_type("text/uri-list")
            .add_mime_type("text/plain;charset=utf-8")
            .add_mime_type("text/plain")
            .build();
        let drop = gtk::DropTargetAsync::new(Some(formats), gdk::DragAction::COPY);
        drop.set_propagation_phase(gtk::PropagationPhase::Capture);
        let ui = ui.clone();
        drop.connect_drop(move |_, drop, x, y| {
            let (ui, drop) = (ui.clone(), drop.clone());
            glib::spawn_future_local(async move {
                let links = images::links_from_drop(&drop).await;
                drop.finish(if links.is_empty() { gdk::DragAction::empty() } else { gdk::DragAction::COPY });
                if links.is_empty() {
                    return;
                }
                let (bx, by) = ui.view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
                let mut at = ui.view.iter_at_location(bx, by).unwrap_or_else(|| ui.buffer.end_iter());
                if !at.ends_line() {
                    at.forward_to_line_end();
                }
                // each image on its own line
                let text: String = links.iter().map(|l| format!("\n{l}\n")).collect();
                ui.buffer.insert(&mut at, &text);
            });
            true
        });
        view.add_controller(drop);
    }

    // Enter continues markdown lists
    {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let b = buffer.clone();
        let ui2 = ui.clone();
        keys.connect_key_pressed(move |_, key, _, state| {
            // completion popup captures navigation keys while it is open
            if ui2.comp_visible() {
                match key {
                    gdk::Key::Down => {
                        ui2.comp_move(1);
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::Up => {
                        ui2.comp_move(-1);
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::Tab => {
                        ui2.comp_accept();
                        return glib::Propagation::Stop;
                    }
                    gdk::Key::Escape => {
                        ui2.comp_dismiss();
                        return glib::Propagation::Stop;
                    }
                    _ => {}
                }
            }
            if ui2.vim_key(key, state) {
                return glib::Propagation::Stop;
            }
            let plain = !state.intersects(
                gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::SHIFT_MASK | gdk::ModifierType::ALT_MASK,
            );
            if plain && matches!(key, gdk::Key::Return | gdk::Key::KP_Enter) && format::handle_enter(&b) {
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        view.add_controller(keys);
    }

    // actions + shortcuts
    let add_action = |name: &str, accel: &str, f: Box<dyn Fn()>| {
        let a = gio::SimpleAction::new(name, None);
        a.connect_activate(move |_, _| f());
        window.add_action(&a);
        let _ = accel; // defaults live in keys.rs; apply_keybindings() sets the real ones
    };
    {
        let ui = ui.clone();
        add_action("new-note", "<Control>n", Box::new(move || ui.new_note()));
    }
    {
        let ui = ui.clone();
        add_action("settings", "<Control>comma", Box::new(move || ui.open_settings()));
    }
    {
        let ui = ui.clone();
        add_action("find", "<Control><Shift>f", Box::new(move || ui.focus_search()));
    }
    {
        let ui = ui.clone();
        add_action("switch-note", "<Control>f", Box::new(move || ui.open_note_switcher()));
    }
    {
        let ui = ui.clone();
        add_action("move-lines-up", "<Control>Up", Box::new(move || ui.move_lines(false)));
    }
    {
        let ui = ui.clone();
        add_action("move-lines-down", "<Control>Down", Box::new(move || ui.move_lines(true)));
    }
    {
        let ui = ui.clone();
        add_action("palette", "<Control>k", Box::new(move || ui.open_palette()));
    }
    {
        let ui = ui.clone();
        add_action("switch-workspace", "<Control>g", Box::new(move || ui.open_workspace_switcher()));
    }
    {
        let ui = ui.clone();
        add_action("nav-back", "<Alt>Left", Box::new(move || ui.nav(-1)));
    }
    {
        let ui = ui.clone();
        add_action("nav-forward", "<Alt>Right", Box::new(move || ui.nav(1)));
    }
    {
        let ui = ui.clone();
        add_action("focus-mode", "<Control><Shift>d", Box::new(move || ui.set_focus_mode(!ui.focus_mode.get())));
    }
    {
        let ui = ui.clone();
        add_action("mode-preview", "<Control>e", Box::new(move || ui.toggle_mode(ViewMode::Preview)));
    }
    {
        let ui = ui.clone();
        add_action("mode-split", "<Control>p", Box::new(move || ui.toggle_mode(ViewMode::Split)));
    }
    {
        let b = preview_btn.clone();
        add_action("live-preview", "<Control><Shift>e", Box::new(move || b.set_active(!b.is_active())));
    }
    {
        let b = buffer.clone();
        add_action("bold", "<Control>b", Box::new(move || format::wrap(&b, "**", "**", "bold")));
    }
    {
        let b = buffer.clone();
        add_action("italic", "<Control>i", Box::new(move || format::wrap(&b, "*", "*", "italic")));
    }

    ui.apply_keybindings();
    ui.install_spell_actions();

    // Colours come from the GTK theme. Watch the user's theme files and
    // re-apply on any change (also covers dark/light switches).
    ui.css.load_from_string(&theme::css());
    markdown::apply_theme(&view);
    preview::apply_theme(&preview_view);
    let watcher = {
        let v = view.clone();
        let pv = preview_view.clone();
        hotreload::ThemeWatcher::start(&gdk::Display::default().expect("no display"), move || {
            let (v, pv) = (v.clone(), pv.clone());
            // give GTK a moment to restyle before reading colours back
            glib::timeout_add_local_once(Duration::from_millis(60), move || {
                markdown::apply_theme(&v);
                preview::apply_theme(&pv);
            });
        })
    };
    // keep the watcher alive for the lifetime of the window
    window.connect_destroy(move |_| {
        let _ = &watcher;
    });
    view.connect_map(|v| markdown::apply_theme(v));
    preview_view.connect_map(|v| preview::apply_theme(v));

    // workspaces
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("no display"),
        &ui.ws_css,
        gtk::STYLE_PROVIDER_PRIORITY_USER + 3,
    );
    ui.apply_ws_css();
    {
        let ui2 = ui.clone();
        ws_popover.connect_show(move |p| ui2.fill_ws_popover(p));
        let ui2 = ui.clone();
        tags_popover.connect_show(move |p| ui2.fill_tags_popover(p));
        let ui2 = ui.clone();
        images_btn.connect_clicked(move |_| ui2.open_image_library());
    }
    {
        let ui = ui.clone();
        edit_ws_btn.connect_clicked(move |_| {
            let sel = ui.selected_ws.borrow().clone();
            let ws = sel.and_then(|id| ui.workspaces.borrow().iter().find(|w| w.id == id).cloned());
            if let Some(ws) = ws {
                ui.open_workspace_dialog(Some(ws));
            }
        });
    }
    ui.rebuild_ws_bar();

    // initial state
    let first = ui.notes.borrow().first().map(|n| n.id.clone());
    match first {
        Some(id) => {
            ui.select_note(&id);
        }
        None => ui.show_empty(),
    }
    ui.refresh_list();
    let _ = &ui.window;
    // theme override provider sits above everything else
    gtk::style_context_add_provider_for_display(
        &gdk::Display::default().expect("no display"),
        &theme_css,
        gtk::STYLE_PROVIDER_PRIORITY_USER + 4,
    );
    ui.apply_theme_choice();
    {
        let ui2 = ui.clone();
        nav_toggle.connect_clicked(move |_| ui2.set_flag("nav", !ui2.flag("nav")));
    }
    ui.apply_flags();
    if ui.spell_on.get() {
        let langs = ui.spell_langs.borrow().clone();
        ui.spell.borrow_mut().load(&langs);
        ui.restyle();
    }
    ui.update_vim_ui();
    // restore saved view settings
    let st = store::load_settings();
    if st.get("conceal").is_some_and(|v| v == "false") {
        preview_btn.set_active(false);
    }
    if st.get("line_numbers").is_some_and(|v| v == "true") {
        ui.set_line_numbers(true);
    }
    ui.set_mode(ViewMode::from_key(st.get("view_mode").map_or("edit", |s| s.as_str())));
    window.present();
}
