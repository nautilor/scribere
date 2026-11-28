//! Colour themes: built-in presets, user-made themes, and the stylesheet that
//! overrides libadwaita's named colours (every other colour in the app derives from those).

use crate::store;
use crate::workspaces::on_color;
use std::fs;

#[derive(Clone, Debug)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub dark: bool,
    pub window_bg: String,
    pub window_fg: String,
    pub view_bg: String,
    pub accent: String,
    pub destructive: String,
    pub builtin: bool,
}

fn t(id: &str, name: &str, dark: bool, wb: &str, wf: &str, vb: &str, acc: &str, des: &str) -> Theme {
    Theme {
        id: id.into(),
        name: name.into(),
        dark,
        window_bg: wb.into(),
        window_fg: wf.into(),
        view_bg: vb.into(),
        accent: acc.into(),
        destructive: des.into(),
        builtin: true,
    }
}

pub fn builtin() -> Vec<Theme> {
    vec![
        t("material-dark", "Material Dark", true, "#141218", "#E6E0E9", "#1D1B20", "#D0BCFF", "#F2B8B5"),
        t("material-light", "Material Light", false, "#F3EDF7", "#1D1B20", "#FEF7FF", "#6750A4", "#B3261E"),
        t("midnight", "Midnight", true, "#0B0E14", "#D6DAE3", "#10141C", "#7AA2F7", "#F7768E"),
        t("nord", "Nord", true, "#2E3440", "#ECEFF4", "#3B4252", "#88C0D0", "#BF616A"),
        t("catppuccin", "Catppuccin Mocha", true, "#181825", "#CDD6F4", "#1E1E2E", "#CBA6F7", "#F38BA8"),
        t("gruvbox", "Gruvbox Dark", true, "#1D2021", "#EBDBB2", "#282828", "#D79921", "#FB4934"),
        t("solarized-light", "Solarized Light", false, "#EEE8D5", "#586E75", "#FDF6E3", "#268BD2", "#DC322F"),
        t("paper", "Paper", false, "#EFEDE8", "#2B2B2B", "#FFFFFF", "#2F6FED", "#D32F2F"),
    ]
}

/// `themes.tsv`: `id name dark window_bg window_fg view_bg accent destructive`, tab separated.
pub fn load_user() -> Vec<Theme> {
    let text = fs::read_to_string(store::dir().join("themes.tsv")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f.len() >= 8).then(|| Theme {
                id: f[0].into(),
                name: f[1].into(),
                dark: f[2] == "true",
                window_bg: f[3].into(),
                window_fg: f[4].into(),
                view_bg: f[5].into(),
                accent: f[6].into(),
                destructive: f[7].into(),
                builtin: false,
            })
        })
        .collect()
}

pub fn save_user(list: &[Theme]) {
    let text: String = list
        .iter()
        .map(|t| {
            format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                t.id,
                t.name.replace(['\t', '\n'], " "),
                t.dark,
                t.window_bg,
                t.window_fg,
                t.view_bg,
                t.accent,
                t.destructive
            )
        })
        .collect();
    let _ = fs::write(store::dir().join("themes.tsv"), text);
}

pub fn new_id() -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("t{ms}")
}

pub fn find(id: &str, user: &[Theme]) -> Option<Theme> {
    builtin().into_iter().chain(user.iter().cloned()).find(|t| t.id == id)
}

/// Stylesheet that redefines libadwaita's named colours from the theme.
pub fn css(t: &Theme) -> String {
    let on_acc = on_color(&t.accent);
    let on_des = on_color(&t.destructive);
    let (success, warning) = if t.dark { ("#8FD5A6", "#F5C26B") } else { ("#1E8E3E", "#B26A00") };
    let (wb, wf, vb) = (&t.window_bg, &t.window_fg, &t.view_bg);
    format!(
        "@define-color window_bg_color {wb};
@define-color window_fg_color {wf};
@define-color view_bg_color {vb};
@define-color view_fg_color {wf};
@define-color accent_bg_color {a};
@define-color accent_fg_color {on_acc};
@define-color accent_color {a};
@define-color destructive_bg_color {d};
@define-color destructive_fg_color {on_des};
@define-color destructive_color {d};
@define-color error_bg_color {d};
@define-color error_fg_color {on_des};
@define-color error_color {d};
@define-color success_bg_color {success};
@define-color success_color {success};
@define-color warning_bg_color {warning};
@define-color warning_color {warning};
@define-color card_bg_color mix({wb}, {wf}, 0.06);
@define-color card_fg_color {wf};
@define-color popover_bg_color mix({wb}, {wf}, 0.08);
@define-color popover_fg_color {wf};
@define-color dialog_bg_color {wb};
@define-color dialog_fg_color {wf};
@define-color headerbar_bg_color {wb};
@define-color headerbar_fg_color {wf};
@define-color sidebar_bg_color {wb};
@define-color sidebar_fg_color {wf};
",
        a = t.accent,
        d = t.destructive,
    )
}
