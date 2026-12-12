//! The settings window (Ctrl+, by default): appearance / editor / interface / keybindings.

use crate::themes::{self, Theme};
use crate::{keys, spell, store, Ui};
use adw::prelude::*;
use gtk::{gdk, glib};
use std::{cell::RefCell, rc::Rc};

/// (key, label, group) for the show/hide switches on the Interface page.
pub const FLAGS: &[(&str, &str, &str)] = &[
    ("nav", "Workspace list", "Panes"),
    ("list", "Note list", "Panes"),
    ("nav_buttons", "Back and forward buttons", "Toolbar"),
    ("focus", "Distraction-free button", "Toolbar"),
    ("modes", "Edit / split / preview switch", "Toolbar"),
    ("format", "Formatting button (Aa)", "Toolbar"),
    ("more", "More menu (\u{22EE})", "Toolbar"),
    ("trash", "Delete button", "Toolbar"),
    ("title", "Note title", "Editor header"),
    ("meta", "Workspace and date row", "Editor header"),
    ("backlinks", "\u{201c}Linked from\u{201d} bar", "Editor header"),
    ("search", "Filter field", "Note list"),
    ("row_tags", "Workspace and tags in note rows", "Note list"),
    ("new", "New note button", "Note list"),
];

/// Parts of the window that stay hidden until the person asks for them.
pub const OFF_BY_DEFAULT: &[&str] = &["focus", "trash", "nav_buttons", "format", "search", "row_tags"];

fn switch_row(title: &str, subtitle: &str, active: bool, f: impl Fn(bool) + 'static) -> adw::SwitchRow {
    let r = adw::SwitchRow::builder().title(title).subtitle(subtitle).active(active).build();
    r.connect_active_notify(move |r| f(r.is_active()));
    r
}

fn hex(c: &gdk::RGBA) -> String {
    let p = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02X}{:02X}{:02X}", p(c.red()), p(c.green()), p(c.blue()))
}

/// Show only the rows of `w` whose title or subtitle contains `q` (everything when `q` is empty).
/// Groups with no visible row are hidden. Returns the number of matching rows.
fn filter_tree(w: &gtk::Widget, q: &str) -> usize {
    if let Some(row) = w.downcast_ref::<adw::PreferencesRow>() {
        let mut hay = row.title().to_lowercase();
        if let Some(a) = w.downcast_ref::<adw::ActionRow>() {
            hay.push(' ');
            hay.push_str(&a.subtitle().map(|s| s.to_lowercase()).unwrap_or_default());
        }
        let hit = q.is_empty() || hay.contains(q);
        w.set_visible(hit);
        return hit as usize;
    }
    let mut n = 0;
    let mut child = w.first_child();
    while let Some(c) = child {
        n += filter_tree(&c, q);
        child = c.next_sibling();
    }
    if w.is::<adw::PreferencesGroup>() {
        w.set_visible(q.is_empty() || n > 0);
    }
    n
}

fn clear_rows(group: &adw::PreferencesGroup, rows: &RefCell<Vec<gtk::Widget>>) {
    for r in rows.borrow_mut().drain(..) {
        group.remove(&r);
    }
}

impl Ui {
    pub fn open_settings(self: &Rc<Self>) {
        self.build_settings().present(Some(&self.window));
    }

    /// Obsidian-style settings: a category list on the left, the page on the right, and a search
    /// box that filters the rows of every page.
    pub fn build_settings(self: &Rc<Self>) -> adw::Dialog {
        let d = adw::Dialog::builder().title("Settings").content_width(860).content_height(640).build();
        let pages = [self.page_appearance(), self.page_editor(), self.page_interface(), self.page_keys()];

        let stack = gtk::Stack::builder().hexpand(true).vexpand(true).transition_type(gtk::StackTransitionType::Crossfade).build();
        let list = gtk::ListBox::builder().selection_mode(gtk::SelectionMode::Single).build();
        let mut entries: Vec<(gtk::ListBoxRow, adw::PreferencesPage)> = Vec::new();
        for page in &pages {
            let name = page.name().map(|n| n.to_string()).unwrap_or_default();
            stack.add_named(page, Some(&name));
            let content = gtk::Box::builder().spacing(10).build();
            content.append(&gtk::Image::from_icon_name(page.icon_name().as_deref().unwrap_or("emblem-system-symbolic")));
            content.append(&gtk::Label::builder().label(page.title().as_str()).xalign(0.0).hexpand(true).build());
            let row = gtk::ListBoxRow::builder().child(&content).build();
            list.append(&row);
            entries.push((row, page.clone()));
        }
        let entries = Rc::new(entries);
        {
            let (stack, entries) = (stack.clone(), entries.clone());
            list.connect_row_selected(move |_, row| {
                let Some(row) = row else { return };
                if let Some((_, page)) = entries.iter().find(|(r, _)| r == row) {
                    stack.set_visible_child(page);
                }
            });
        }
        if let Some((first, _)) = entries.first() {
            list.select_row(Some(first));
        }

        let search = gtk::SearchEntry::builder().placeholder_text("Search settings").css_classes(["m3-search"]).build();
        {
            let (entries, list) = (entries.clone(), list.clone());
            search.connect_search_changed(move |e| {
                let q = e.text().trim().to_lowercase();
                let mut first_hit: Option<gtk::ListBoxRow> = None;
                for (row, page) in entries.iter() {
                    let n = filter_tree(page.upcast_ref(), &q);
                    row.set_visible(q.is_empty() || n > 0);
                    if n > 0 && first_hit.is_none() {
                        first_hit = Some(row.clone());
                    }
                }
                let selected_hidden = list.selected_row().is_none_or(|r| !r.is_visible());
                if !q.is_empty() && selected_hidden {
                    if let Some(r) = first_hit {
                        list.select_row(Some(&r));
                    }
                }
            });
        }

        {
            // the entry eats Escape: first press clears the query, the next one closes the dialog
            let d = d.clone();
            search.connect_stop_search(move |e| {
                if e.text().is_empty() {
                    d.close();
                } else {
                    e.set_text("");
                }
            });
        }
        let side = gtk::Box::builder().orientation(gtk::Orientation::Vertical).width_request(220).css_classes(["settings-sidebar"]).build();
        search.set_margin_start(8);
        search.set_margin_end(8);
        search.set_margin_top(12);
        search.set_margin_bottom(8);
        side.append(&search);
        side.append(&list);
        let root = gtk::Box::builder().css_classes(["settings-dialog"]).build();
        root.append(&side);
        root.append(&stack);
        d.set_child(Some(&root));
        d
    }

    // ------------------------------------------------------------ appearance

    pub fn set_theme(&self, id: &str) {
        *self.theme_id.borrow_mut() = id.to_string();
        store::save_settings(&[("theme", id.to_string())]);
        self.apply_theme_choice();
    }

    pub fn apply_theme_choice(&self) {
        let id = self.theme_id.borrow().clone();
        let found = themes::find(&id, &self.user_themes.borrow());
        self.apply_theme_value(found.as_ref());
    }

    /// Apply a theme (or the system look for `None`) without saving anything.
    fn apply_theme_value(&self, t: Option<&Theme>) {
        let sm = adw::StyleManager::default();
        match t {
            Some(t) => {
                self.theme_css.load_from_string(&themes::css(t));
                sm.set_color_scheme(if t.dark { adw::ColorScheme::ForceDark } else { adw::ColorScheme::ForceLight });
            }
            None => {
                self.theme_css.load_from_string("");
                sm.set_color_scheme(adw::ColorScheme::Default);
            }
        }
        self.refresh_tag_colors();
    }

    fn page_appearance(self: &Rc<Self>) -> adw::PreferencesPage {
        let page = adw::PreferencesPage::builder().name("appearance").title("Appearance").icon_name("color-select-symbolic").build();
        let group = adw::PreferencesGroup::builder()
            .title("Theme")
            .description("Pick a theme or create your own. \u{201c}System\u{201d} follows your GTK theme.")
            .build();
        let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::default();
        self.fill_theme_group(&group, &rows);
        page.add(&group);
        page
    }

    fn fill_theme_group(self: &Rc<Self>, group: &adw::PreferencesGroup, rows: &Rc<RefCell<Vec<gtk::Widget>>>) {
        clear_rows(group, rows);
        let current = self.theme_id.borrow().clone();
        let refill = {
            let (ui, group, rows) = (self.clone(), group.clone(), rows.clone());
            Rc::new(move || ui.fill_theme_group(&group, &rows))
        };
        let check = || gtk::Image::from_icon_name("object-select-symbolic");
        let add = |row: adw::ActionRow| {
            group.add(&row);
            rows.borrow_mut().push(row.upcast());
        };

        let sys = adw::ActionRow::builder()
            .title("System")
            .subtitle("Follow the GTK / libadwaita theme")
            .activatable(true)
            .build();
        sys.add_prefix(&crate::icon('\u{F0493}', "preferences-system-symbolic"));
        if current == "system" {
            sys.add_suffix(&check());
        }
        {
            let (ui, refill) = (self.clone(), refill.clone());
            sys.connect_activated(move |_| {
                ui.set_theme("system");
                refill();
            });
        }
        add(sys);

        let all: Vec<Theme> = themes::builtin().into_iter().chain(self.user_themes.borrow().iter().cloned()).collect();
        for t in all {
            let row = adw::ActionRow::builder()
                .title(&t.name)
                .subtitle(format!("{} \u{b7} {}", if t.dark { "Dark" } else { "Light" }, if t.builtin { "built-in" } else { "custom" }))
                .activatable(true)
                .build();
            row.add_prefix(&swatch(&t));
            if t.id == current {
                row.add_suffix(&check());
            }
            if !t.builtin {
                let edit = gtk::Button::builder().child(&crate::icon('\u{F03EB}', "document-edit-symbolic")).tooltip_text("Edit").valign(gtk::Align::Center).css_classes(["flat"]).build();
                let del = gtk::Button::builder().child(&crate::icon('\u{F01B4}', "user-trash-symbolic")).tooltip_text("Delete").valign(gtk::Align::Center).css_classes(["flat"]).build();
                {
                    let (ui, t, refill) = (self.clone(), t.clone(), refill.clone());
                    edit.connect_clicked(move |_| ui.open_theme_editor(Some(t.clone()), refill.clone()));
                }
                {
                    let (ui, id, refill) = (self.clone(), t.id.clone(), refill.clone());
                    del.connect_clicked(move |_| {
                        ui.user_themes.borrow_mut().retain(|x| x.id != id);
                        themes::save_user(&ui.user_themes.borrow());
                        if *ui.theme_id.borrow() == id {
                            ui.set_theme("system");
                        }
                        refill();
                    });
                }
                row.add_suffix(&edit);
                row.add_suffix(&del);
            }
            let (ui, id, refill2) = (self.clone(), t.id.clone(), refill.clone());
            row.connect_activated(move |_| {
                ui.set_theme(&id);
                refill2();
            });
            add(row);
        }

        let new = adw::ActionRow::builder().title("New theme\u{2026}").subtitle("Start from the current colours").activatable(true).build();
        new.add_prefix(&crate::icon('\u{F0415}', "list-add-symbolic"));
        {
            let (ui, refill) = (self.clone(), refill.clone());
            new.connect_activated(move |_| ui.open_theme_editor(None, refill.clone()));
        }
        add(new);
    }

    fn open_theme_editor(self: &Rc<Self>, editing: Option<Theme>, on_done: Rc<dyn Fn()>) {
        let creating = editing.is_none();
        let base = editing.unwrap_or_else(|| {
            let mut t = themes::find(&self.theme_id.borrow(), &self.user_themes.borrow())
                .unwrap_or_else(|| themes::builtin().remove(0));
            t.id = themes::new_id();
            t.name = "My theme".into();
            t.builtin = false;
            t
        });
        let state = Rc::new(RefCell::new(base.clone()));
        let saved = Rc::new(std::cell::Cell::new(false));

        let dialog = adw::Dialog::builder().title(if creating { "New theme" } else { "Edit theme" }).content_width(460).build();
        let group = adw::PreferencesGroup::new();
        let name = adw::EntryRow::builder().title("Name").text(&base.name).build();
        {
            let state = state.clone();
            name.connect_changed(move |e| state.borrow_mut().name = e.text().to_string());
        }
        group.add(&name);
        let preview = {
            let (ui, state) = (self.clone(), state.clone());
            Rc::new(move || ui.apply_theme_value(Some(&state.borrow())))
        };
        let dark = adw::SwitchRow::builder().title("Dark theme").subtitle("Also sets the toolkit's dark/light mode").active(base.dark).build();
        {
            let (state, preview) = (state.clone(), preview.clone());
            dark.connect_active_notify(move |s| {
                state.borrow_mut().dark = s.is_active();
                preview();
            });
        }
        group.add(&dark);

        type Setter = fn(&mut Theme, String);
        let colors: [(&str, &str, String, Setter); 5] = [
            ("Window background", "Sidebars and the area around the editor", base.window_bg.clone(), |t, v| t.window_bg = v),
            ("Text", "Main text colour", base.window_fg.clone(), |t, v| t.window_fg = v),
            ("Editor background", "The page you write on", base.view_bg.clone(), |t, v| t.view_bg = v),
            ("Accent", "Buttons, links and selections", base.accent.clone(), |t, v| t.accent = v),
            ("Destructive", "Delete actions and spelling errors", base.destructive.clone(), |t, v| t.destructive = v),
        ];
        for (title, sub, initial, setter) in colors {
            let row = adw::ActionRow::builder().title(title).subtitle(sub).build();
            let btn = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::builder().with_alpha(false).build()));
            btn.set_valign(gtk::Align::Center);
            if let Ok(c) = gdk::RGBA::parse(&initial) {
                btn.set_rgba(&c);
            }
            let (state, preview) = (state.clone(), preview.clone());
            btn.connect_rgba_notify(move |b| {
                setter(&mut state.borrow_mut(), hex(&b.rgba()));
                preview();
            });
            row.add_suffix(&btn);
            group.add(&row);
        }

        let save = gtk::Button::builder().label("Save").css_classes(["suggested-action"]).build();
        let cancel = gtk::Button::builder().label("Cancel").build();
        {
            let d = dialog.clone();
            cancel.connect_clicked(move |_| {
                d.close();
            });
        }
        {
            let (ui, state, saved, d, name, on_done) = (self.clone(), state.clone(), saved.clone(), dialog.clone(), name.clone(), on_done.clone());
            save.connect_clicked(move |_| {
                let mut t = state.borrow().clone();
                t.name = t.name.trim().to_string();
                if t.name.is_empty() {
                    name.add_css_class("error");
                    return;
                }
                {
                    let mut list = ui.user_themes.borrow_mut();
                    match list.iter_mut().find(|x| x.id == t.id) {
                        Some(x) => *x = t.clone(),
                        None => list.push(t.clone()),
                    }
                    themes::save_user(&list);
                }
                saved.set(true);
                ui.set_theme(&t.id);
                d.close();
                on_done();
            });
        }
        let header = adw::HeaderBar::builder().show_end_title_buttons(false).show_start_title_buttons(false).build();
        header.pack_start(&cancel);
        header.pack_end(&save);
        let body = gtk::Box::builder().margin_top(12).margin_bottom(24).margin_start(24).margin_end(24).build();
        body.append(&group);
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&body));
        dialog.set_child(Some(&toolbar));
        {
            // closing without saving puts the previous look back
            let (ui, saved) = (self.clone(), saved.clone());
            dialog.connect_closed(move |_| {
                if !saved.get() {
                    ui.apply_theme_choice();
                }
            });
        }
        preview();
        dialog.present(Some(&self.window));
    }

    // ---------------------------------------------------------------- editor

    fn page_editor(self: &Rc<Self>) -> adw::PreferencesPage {
        let page = adw::PreferencesPage::builder().name("editor").title("Editor").icon_name("view-list-symbolic").build();

        // spell checking
        let spell_group = adw::PreferencesGroup::builder().title("Spell checking").build();
        let langs_group = adw::PreferencesGroup::builder()
            .title("Languages")
            .description("Words are accepted when any selected language knows them. Right-click a misspelled word for suggestions.")
            .build();
        let avail = spell::available();
        langs_group.set_sensitive(self.spell_on.get());
        {
            let (ui, langs_group) = (self.clone(), langs_group.clone());
            spell_group.add(&switch_row("Check spelling while typing", "Misspelled words get a red underline", self.spell_on.get(), move |on| {
                ui.set_spell(on);
                langs_group.set_sensitive(on);
            }));
        }
        if avail.is_empty() {
            langs_group.add(
                &adw::ActionRow::builder()
                    .title("No dictionaries found")
                    .subtitle("Install Hunspell dictionaries (for example nixpkgs hunspellDicts.en_US) and restart")
                    .build(),
            );
        }
        for d in avail {
            let code = d.code.clone();
            let row = adw::SwitchRow::builder()
                .title(spell::language_name(&d.code))
                .subtitle(&d.code)
                .active(self.spell_langs.borrow().contains(&d.code))
                .build();
            let ui = self.clone();
            row.connect_active_notify(move |r| {
                {
                    let mut l = ui.spell_langs.borrow_mut();
                    l.retain(|c| *c != code);
                    if r.is_active() {
                        l.push(code.clone());
                    }
                }
                ui.reload_spell();
            });
            langs_group.add(&row);
        }
        page.add(&spell_group);
        page.add(&langs_group);

        // vim
        let vim_group = adw::PreferencesGroup::builder().title("Vim").build();
        {
            let ui = self.clone();
            vim_group.add(&switch_row(
                "Vim keybindings",
                "Modal editing: h j k l w b e 0 ^ $ gg G f t, d c y with motions and iw/aw, v / V, x p P u J r ~ o O i a I A, counts, Ctrl+r, and / ? n N * # to search the note",
                self.vim_on.get(),
                move |on| ui.set_vim(on),
            ));
        }
        page.add(&vim_group);

        // display
        let disp = adw::PreferencesGroup::builder().title("Display").build();
        {
            let ui = self.clone();
            let rel = {
                let ui = self.clone();
                let r = switch_row(
                    "Relative line numbers",
                    "Show the distance from the cursor line (like Vim's relativenumber); the cursor line keeps its real number",
                    self.relative_numbers.get(),
                    move |on| ui.set_relative_numbers(on),
                );
                r.set_sensitive(self.line_numbers.get());
                r
            };
            let line_row = {
                let rel = rel.clone();
                switch_row("Line numbers", "Show a gutter with line numbers", self.line_numbers.get(), move |on| {
                    ui.set_line_numbers(on);
                    rel.set_sensitive(on);
                })
            };
            disp.add(&line_row);
            disp.add(&rel);
        }
        {
            let ui = self.clone();
            disp.add(&switch_row("Hide markup while editing", "Only show #, ** and friends on the line you are editing", self.live.get(), move |on| {
                ui.preview_btn.set_active(on);
            }));
        }
        page.add(&disp);
        page
    }

    pub fn set_spell(self: &Rc<Self>, on: bool) {
        self.spell_on.set(on);
        if on && self.spell_langs.borrow().is_empty() {
            let avail = spell::available();
            let sys = std::env::var("LANG").unwrap_or_default();
            let pick = avail
                .iter()
                .find(|d| sys.starts_with(&d.code))
                .or_else(|| avail.iter().find(|d| d.code == "en_US"))
                .or_else(|| avail.first());
            if let Some(d) = pick {
                self.spell_langs.borrow_mut().push(d.code.clone());
            }
        }
        store::save_settings(&[("spell", on.to_string())]);
        self.reload_spell();
    }

    pub fn reload_spell(self: &Rc<Self>) {
        let langs = self.spell_langs.borrow().clone();
        store::save_settings(&[("spell_langs", langs.join(","))]);
        if self.spell_on.get() {
            self.spell.borrow_mut().load(&langs);
        }
        self.restyle();
    }

    // ------------------------------------------------------------- interface

    fn page_interface(self: &Rc<Self>) -> adw::PreferencesPage {
        let page = adw::PreferencesPage::builder().name("interface").title("Interface").icon_name("view-grid-symbolic").build();
        let mut groups: Vec<(&str, adw::PreferencesGroup)> = Vec::new();
        for (key, label, group) in FLAGS {
            let g = match groups.iter().find(|(n, _)| n == group) {
                Some((_, g)) => g.clone(),
                None => {
                    let g = adw::PreferencesGroup::builder().title(*group).build();
                    if *group == "Panes" {
                        g.set_description(Some("Hide parts of the window for a cleaner look. Ctrl+Shift+D hides the sidebar entirely."));
                    }
                    page.add(&g);
                    groups.push((group, g.clone()));
                    g
                }
            };
            let (ui, key) = (self.clone(), key.to_string());
            g.add(&switch_row(label, "", self.flag(&key), move |on| {
                ui.set_flag(&key, on);
                if key == "row_tags" {
                    ui.refresh_list();
                }
            }));
        }
        page
    }

    pub fn flag(&self, key: &str) -> bool {
        *self.flags.borrow().get(key).unwrap_or(&true)
    }

    pub fn set_flag(&self, key: &str, on: bool) {
        self.flags.borrow_mut().insert(key.to_string(), on);
        store::save_settings(&[(&format!("ui.{key}"), on.to_string())]);
        self.apply_flags();
    }

    /// Focus the note filter, showing it first when it is switched off in the settings.
    pub fn focus_search(&self) {
        if !self.flag("list") {
            return;
        }
        self.search.set_visible(true);
        self.search.grab_focus();
    }

    pub fn apply_flags(&self) {
        for (key, widgets) in &self.flag_widgets {
            let v = self.flag(key);
            for w in widgets {
                w.set_visible(v);
            }
        }
        if !self.flag("backlinks") {
            self.backlinks.set_visible(false);
        }
    }

    // ----------------------------------------------------------- keybindings

    pub fn apply_keybindings(&self) {
        for (action, _, _) in keys::ACTIONS {
            let accel = keys::accel_for(action);
            let list: Vec<&str> = if accel.is_empty() { vec![] } else { vec![accel.as_str()] };
            self.app.set_accels_for_action(&format!("win.{action}"), &list);
        }
    }

    fn page_keys(self: &Rc<Self>) -> adw::PreferencesPage {
        let page = adw::PreferencesPage::builder().name("keys").title("Keys").icon_name("emblem-system-symbolic").build();
        let group = adw::PreferencesGroup::builder()
            .title("Shortcuts")
            .description("Click Change, then press the new combination. Backspace unbinds, Escape cancels.")
            .build();
        let reset_all = gtk::Button::builder().label("Reset all").css_classes(["flat"]).valign(gtk::Align::Center).build();
        group.set_header_suffix(Some(&reset_all));
        let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::default();
        self.fill_key_group(&group, &rows);
        {
            let (ui, group, rows) = (self.clone(), group.clone(), rows.clone());
            reset_all.connect_clicked(move |_| {
                for (a, _, _) in keys::ACTIONS {
                    keys::reset(a);
                }
                ui.apply_keybindings();
                ui.fill_key_group(&group, &rows);
            });
        }
        page.add(&group);
        page
    }

    fn fill_key_group(self: &Rc<Self>, group: &adw::PreferencesGroup, rows: &Rc<RefCell<Vec<gtk::Widget>>>) {
        clear_rows(group, rows);
        let refill = {
            let (ui, group, rows) = (self.clone(), group.clone(), rows.clone());
            Rc::new(move || ui.fill_key_group(&group, &rows))
        };
        for (action, title, default) in keys::ACTIONS {
            let accel = keys::accel_for(action);
            let row = adw::ActionRow::builder().title(*title).build();
            if accel.is_empty() {
                row.add_suffix(&gtk::Label::builder().label("Not set").css_classes(["dim-label"]).build());
            } else {
                row.add_suffix(&gtk::ShortcutLabel::new(&accel));
            }
            let change = gtk::Button::builder().label("Change").valign(gtk::Align::Center).build();
            {
                let (ui, action, refill) = (self.clone(), action.to_string(), refill.clone());
                change.connect_clicked(move |_| ui.record_shortcut(&action, refill.clone()));
            }
            row.add_suffix(&change);
            if accel != *default {
                let reset = gtk::Button::builder().label("Reset").tooltip_text("Reset to default").valign(gtk::Align::Center).css_classes(["flat"]).build();
                let (ui, action, refill) = (self.clone(), action.to_string(), refill.clone());
                reset.connect_clicked(move |_| {
                    keys::reset(&action);
                    ui.apply_keybindings();
                    refill();
                });
                row.add_suffix(&reset);
            }
            group.add(&row);
            rows.borrow_mut().push(row.upcast());
        }
    }

    fn record_shortcut(self: &Rc<Self>, action: &str, on_done: Rc<dyn Fn()>) {
        let title = keys::ACTIONS.iter().find(|(a, _, _)| *a == action).map_or("", |(_, t, _)| *t);
        let dialog = adw::Dialog::builder().title("Set shortcut").content_width(380).build();
        let msg = gtk::Label::builder().label("Press the new shortcut\u{2026}").css_classes(["title-3"]).build();
        let err = gtk::Label::builder().css_classes(["error"]).wrap(true).build();
        let body = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(24)
            .margin_bottom(24)
            .margin_start(24)
            .margin_end(24)
            .build();
        body.append(&gtk::Label::new(Some(title)));
        body.append(&msg);
        body.append(&err);
        dialog.set_child(Some(&body));

        let keyc = gtk::EventControllerKey::new();
        keyc.set_propagation_phase(gtk::PropagationPhase::Capture);
        let (ui, action, d) = (self.clone(), action.to_string(), dialog.clone());
        keyc.connect_key_pressed(move |_, key, _, state| {
            use gdk::Key as K;
            let mods = state & gtk::accelerator_get_default_mod_mask();
            if matches!(
                key,
                K::Control_L | K::Control_R | K::Shift_L | K::Shift_R | K::Alt_L | K::Alt_R | K::Super_L | K::Super_R | K::Meta_L | K::Meta_R | K::Caps_Lock | K::ISO_Level3_Shift
            ) {
                return glib::Propagation::Stop;
            }
            if key == K::Escape && mods.is_empty() {
                d.close();
                return glib::Propagation::Stop;
            }
            if key == K::BackSpace && mods.is_empty() {
                keys::set_accel(&action, "");
                ui.apply_keybindings();
                d.close();
                on_done();
                return glib::Propagation::Stop;
            }
            let has_mod = mods.intersects(gdk::ModifierType::CONTROL_MASK | gdk::ModifierType::ALT_MASK | gdk::ModifierType::SUPER_MASK);
            let is_fkey = key >= K::F1 && key <= K::F12;
            if !has_mod && !is_fkey {
                err.set_text("Use Ctrl, Alt or Super with a key (or an F-key).");
                return glib::Propagation::Stop;
            }
            let accel = gtk::accelerator_name(key, mods).to_string();
            if let Some((_, t, _)) = keys::ACTIONS.iter().find(|(a, _, _)| *a != action && keys::accel_for(a) == accel) {
                err.set_text(&format!("Already used by \u{201c}{t}\u{201d}."));
                return glib::Propagation::Stop;
            }
            keys::set_accel(&action, &accel);
            ui.apply_keybindings();
            d.close();
            on_done();
            glib::Propagation::Stop
        });
        dialog.add_controller(keyc);
        dialog.present(Some(&self.window));
    }
}

/// Four colour chips previewing a theme.
fn swatch(t: &Theme) -> gtk::DrawingArea {
    let colors: Vec<gdk::RGBA> = [&t.window_bg, &t.view_bg, &t.accent, &t.window_fg]
        .iter()
        .filter_map(|c| gdk::RGBA::parse(c.as_str()).ok())
        .collect();
    let area = gtk::DrawingArea::builder().content_width(76).content_height(28).valign(gtk::Align::Center).build();
    area.set_draw_func(move |_, cr, w, h| {
        let n = colors.len().max(1) as f64;
        let cw = (w as f64 - 3.0 * (n - 1.0)) / n;
        for (i, c) in colors.iter().enumerate() {
            cr.set_source_rgba(c.red() as f64, c.green() as f64, c.blue() as f64, 1.0);
            let x = i as f64 * (cw + 3.0);
            cr.rectangle(x, 0.0, cw, h as f64);
            let _ = cr.fill();
        }
    });
    area
}

// ------------------------------------------------------------- spelling ui

impl Ui {
    /// Re-read the theme colours used by text tags once GTK has restyled.
    pub fn refresh_tag_colors(&self) {
        let (v, pv) = (self.view.clone(), self.preview_view.clone());
        glib::timeout_add_local_once(std::time::Duration::from_millis(80), move || {
            crate::markdown::apply_theme(&v);
            crate::preview::apply_theme(&pv);
        });
    }

    /// Underline misspelled words (called after every restyle).
    pub fn apply_spell(&self) {
        if !self.spell_on.get() || !self.spell.borrow().is_active() {
            crate::markdown::sync_tag(&self.buffer, "misspelled", Vec::new());
            return;
        }
        let (s, e) = self.buffer.bounds();
        let text = self.buffer.text(&s, &e, false).to_string();
        let cursor_char = self.buffer.iter_at_mark(&self.buffer.get_insert()).offset() as usize;
        let cursor_byte = text.char_indices().nth(cursor_char).map_or(text.len(), |(b, _)| b);
        let ranges = spell::find_misspelled(&mut self.spell.borrow_mut(), &text, Some(cursor_byte));
        let mut map: Vec<i32> = Vec::with_capacity(text.len() + 1);
        let mut n = 0;
        for ch in text.chars() {
            for _ in 0..ch.len_utf8() {
                map.push(n);
            }
            n += 1;
        }
        map.push(n);
        let ranges = ranges.into_iter().map(|(b0, b1)| (map[b0], map[b1])).collect();
        crate::markdown::sync_tag(&self.buffer, "misspelled", ranges);
    }

    /// Right-click: add spelling suggestions to the editor's context menu.
    pub fn spell_context(self: &Rc<Self>, x: f64, y: f64) {
        self.view.set_extra_menu(None::<&gtk::gio::MenuModel>);
        if !self.spell_on.get() {
            return;
        }
        let (bx, by) = self.view.window_to_buffer_coords(gtk::TextWindowType::Widget, x as i32, y as i32);
        let Some(mut start) = self.view.iter_at_location(bx, by) else { return };
        let Some(tag) = self.buffer.tag_table().lookup("misspelled") else { return };
        if !start.has_tag(&tag) {
            return;
        }
        let mut end = start;
        if !start.starts_tag(Some(&tag)) {
            start.backward_to_tag_toggle(Some(&tag));
        }
        end.forward_to_tag_toggle(Some(&tag));
        let word = self.buffer.text(&start, &end, false).to_string();
        let menu = gtk::gio::Menu::new();
        let section = gtk::gio::Menu::new();
        for s in self.spell.borrow().suggest(&word) {
            let item = gtk::gio::MenuItem::new(Some(&s), None);
            item.set_action_and_target_value(Some("spell.fix"), Some(&format!("{}:{}:{}", start.offset(), end.offset(), s).to_variant()));
            section.append_item(&item);
        }
        let add = gtk::gio::MenuItem::new(Some("Add to dictionary"), None);
        add.set_action_and_target_value(Some("spell.add"), Some(&word.to_variant()));
        section.append_item(&add);
        let ignore = gtk::gio::MenuItem::new(Some("Ignore"), None);
        ignore.set_action_and_target_value(Some("spell.ignore"), Some(&word.to_variant()));
        section.append_item(&ignore);
        menu.append_section(Some(&format!("Misspelled: {word}")), &section);
        self.view.set_extra_menu(Some(&menu));
    }

    pub fn install_spell_actions(self: &Rc<Self>) {
        use gtk::gio;
        let group = gio::SimpleActionGroup::new();
        let fix = gio::SimpleAction::new("fix", Some(glib::VariantTy::STRING));
        {
            let ui = self.clone();
            fix.connect_activate(move |_, p| {
                let Some(s) = p.and_then(|p| p.str().map(String::from)) else { return };
                let mut it = s.splitn(3, ':');
                let (Some(a), Some(b), Some(rep)) = (it.next(), it.next(), it.next()) else { return };
                let (Ok(a), Ok(b)) = (a.parse::<i32>(), b.parse::<i32>()) else { return };
                ui.replace_range(a, b, rep);
            });
        }
        let add = gio::SimpleAction::new("add", Some(glib::VariantTy::STRING));
        {
            let ui = self.clone();
            add.connect_activate(move |_, p| {
                if let Some(w) = p.and_then(|p| p.str().map(String::from)) {
                    ui.spell.borrow_mut().add_personal(&w);
                    ui.restyle();
                }
            });
        }
        let ign = gio::SimpleAction::new("ignore", Some(glib::VariantTy::STRING));
        {
            let ui = self.clone();
            ign.connect_activate(move |_, p| {
                if let Some(w) = p.and_then(|p| p.str().map(String::from)) {
                    ui.spell.borrow_mut().ignore(&w);
                    ui.restyle();
                }
            });
        }
        group.add_action(&fix);
        group.add_action(&add);
        group.add_action(&ign);
        self.view.insert_action_group("spell", Some(&group));
        // build the menu just before GTK pops its own context menu up
        let click = gtk::GestureClick::builder().button(3).propagation_phase(gtk::PropagationPhase::Capture).build();
        let ui = self.clone();
        click.connect_pressed(move |_, _, x, y| ui.spell_context(x, y));
        self.view.add_controller(click);
    }
}
