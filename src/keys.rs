//! Configurable keyboard shortcuts for the window actions.

use crate::store;

/// (action name, title, default accelerator)
pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("new-note", "New note", "<Control>n"),
    ("switch-note", "Go to note", "<Control>f"),
    ("find", "Search notes (sidebar filter)", "<Control><Shift>f"),
    ("palette", "Command palette", "<Control>k"),
    ("switch-workspace", "Go to workspace", "<Control>g"),
    ("settings", "Settings", "<Control>comma"),
    ("bold", "Bold", "<Control>b"),
    ("italic", "Italic", "<Control>i"),
    ("mode-preview", "Preview mode", "<Control>e"),
    ("mode-split", "Side by side mode", "<Control>p"),
    ("live-preview", "Hide markup while editing", "<Control><Shift>e"),
    ("focus-mode", "Distraction free", "<Control><Shift>d"),
    ("move-lines-up", "Move selected lines up", "<Control>Up"),
    ("move-lines-down", "Move selected lines down", "<Control>Down"),
    ("nav-back", "Back", "<Alt>Left"),
    ("nav-forward", "Forward", "<Alt>Right"),
];

pub fn default_for(action: &str) -> &'static str {
    ACTIONS.iter().find(|(a, _, _)| *a == action).map_or("", |(_, _, d)| *d)
}

/// The accelerator in use: the user's override (possibly empty = unbound) or the default.
pub fn accel_for(action: &str) -> String {
    match store::load_settings().get(&format!("key.{action}")) {
        Some(v) => v.clone(),
        None => default_for(action).to_string(),
    }
}

pub fn set_accel(action: &str, accel: &str) {
    store::save_settings(&[(&format!("key.{action}"), accel.to_string())]);
}

pub fn reset(action: &str) {
    let mut all = store::load_settings();
    all.remove(&format!("key.{action}"));
    let text: String = {
        let mut keys: Vec<_> = all.keys().cloned().collect();
        keys.sort();
        keys.iter().map(|k| format!("{k}\t{}\n", all[k])).collect()
    };
    let _ = std::fs::write(store::dir().join("settings.tsv"), text);
}

/// "<Control>n" -> "Ctrl+N" (empty for unbound).
pub fn label(accel: &str) -> String {
    match gtk::accelerator_parse(accel) {
        Some((key, mods)) => gtk::accelerator_get_label(key, mods).to_string(),
        None => String::new(),
    }
}

pub fn hint(action: &str) -> String {
    label(&accel_for(action))
}
