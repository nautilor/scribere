//! Stylesheet. Every colour is derived from the user's GTK/libadwaita theme
//! (`window_bg_color`, `accent_bg_color`, ...), so the app follows the system theme.

/// Semantic tokens expressed in terms of the active theme's named colours.
pub const TOKENS: &str = r#"
@define-color m3_primary @accent_bg_color;
@define-color m3_on_primary @accent_fg_color;
@define-color m3_accent_text @accent_color;
@define-color m3_surface mix(@view_bg_color, @window_fg_color, 0.05);
@define-color m3_on_surface @window_fg_color;
@define-color m3_on_surface_variant mix(@window_fg_color, @window_bg_color, 0.2);
@define-color m3_container @window_bg_color;
@define-color m3_container_high mix(@window_bg_color, @window_fg_color, 0.08);
@define-color m3_container_highest mix(@window_bg_color, @window_fg_color, 0.13);
@define-color m3_primary_container mix(@window_bg_color, @accent_bg_color, 0.35);
@define-color m3_on_primary_container @window_fg_color;
@define-color m3_secondary_container mix(@window_bg_color, @accent_bg_color, 0.28);
@define-color m3_on_secondary_container @window_fg_color;
@define-color m3_tertiary_container mix(@window_bg_color, @destructive_bg_color, 0.4);
@define-color m3_on_tertiary_container @window_fg_color;
@define-color m3_outline mix(@window_fg_color, @window_bg_color, 0.55);
@define-color m3_curline mix(@window_bg_color, @window_fg_color, 0.09);
@define-color m3_search_bg mix(@window_bg_color, @accent_color, 0.5);
@define-color m3_mark_bg mix(@window_bg_color, @warning_color, 0.4);
@define-color m3_alert_note mix(@window_fg_color, @blue_3, 0.6);
@define-color m3_alert_tip mix(@window_fg_color, @green_3, 0.6);
@define-color m3_alert_important mix(@window_fg_color, @purple_3, 0.6);
@define-color m3_alert_warning mix(@window_fg_color, @orange_3, 0.6);
@define-color m3_alert_caution mix(@window_fg_color, @red_3, 0.6);
@define-color m3_alert_note_bg mix(@window_bg_color, @blue_3, 0.2);
@define-color m3_alert_tip_bg mix(@window_bg_color, @green_3, 0.2);
@define-color m3_alert_important_bg mix(@window_bg_color, @purple_3, 0.2);
@define-color m3_alert_warning_bg mix(@window_bg_color, @orange_3, 0.2);
@define-color m3_alert_caution_bg mix(@window_bg_color, @red_3, 0.2);
@define-color m3_syn_comment mix(@window_fg_color, @window_bg_color, 0.45);
@define-color m3_syn_keyword @accent_color;
@define-color m3_syn_string mix(@window_fg_color, @green_3, 0.55);
@define-color m3_syn_number mix(@window_fg_color, @orange_3, 0.6);
@define-color m3_syn_function mix(@window_fg_color, @blue_3, 0.55);
@define-color m3_syn_type mix(@window_fg_color, @purple_3, 0.55);
"#;

pub fn css() -> String {
    format!("{TOKENS}{STYLE}")
}

const STYLE: &str = r#"
/* Scale (DESIGN.md): radii 14 / 22 / 32 / 40, inner 8; type 12 / 14 / 15 / 19; 8px grid.
   Depth comes from lightness only: no borders, no shadows. */

.notes-window {
  background: @m3_container;
  color: @m3_on_surface;
  font-family: "JetBrainsMono Nerd Font Propo", sans-serif;
  font-size: 14px;
}
.glyph { font-family: "JetBrainsMono Nerd Font Propo"; font-size: 18px; }

/* ---------- sidebar ---------- */
.sidebar-title { font-size: 19px; font-weight: 800; }
.sidebar-count { font-size: 12px; font-weight: 500; color: @m3_on_surface_variant; }

searchentry.m3-search {
  background: @m3_container_highest;
  color: @m3_on_surface;
  border-radius: 24px;
  min-height: 48px;
  padding: 0 12px;
  border: none;
  box-shadow: none;
  outline: 2px solid transparent;
  outline-offset: -2px;
  font-size: 14px;
}
searchentry.m3-search:focus-within { outline-color: @m3_primary; }
searchentry.m3-search image { color: @m3_on_surface_variant; }

list.notes-list { background: transparent; }
list.notes-list > row {
  border-radius: 22px;
  margin: 4px 8px;
  padding: 8px 16px;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1),
              background-color 200ms cubic-bezier(0.2, 0, 0, 1);
}
list.notes-list > row:hover { background: alpha(@m3_on_surface, 0.07); }
list.notes-list > row:selected {
  background: @m3_secondary_container;
  color: @m3_on_secondary_container;
  border-radius: 32px;
}
.group-header {
  font-size: 15px;
  font-weight: 800;
  color: @m3_on_surface;
  margin: 16px 24px 8px 24px;
}
.note-row-title   { font-size: 14px; font-weight: 700; }
.note-row-time    { font-size: 12px; font-weight: 600; }
.note-row-snippet { font-size: 12px; color: @m3_on_surface_variant; }
list.notes-list > row:selected .note-row-snippet {
  color: mix(@m3_on_secondary_container, @m3_secondary_container, 0.12);
}

/* hover delete: x, then a pill asking for a second press */
button.row-delete {
  min-width: 32px;
  min-height: 32px;
  padding: 0;
  border-radius: 16px;
  border: none;
  background-image: none;
  background: transparent;
  color: inherit;
  box-shadow: none;
  font-size: 12px;
  font-weight: 700;
  opacity: 0;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1),
              transform 200ms cubic-bezier(0.34, 1.56, 0.64, 1),
              background-color 200ms cubic-bezier(0.2, 0, 0, 1),
              opacity 200ms cubic-bezier(0.2, 0, 0, 1);
}
button.row-delete .glyph { font-size: 16px; }
list.notes-list > row:hover button.row-delete,
button.row-delete:focus-visible { opacity: 0.72; }
list.notes-list > row:hover button.row-delete:hover {
  opacity: 1;
  background: alpha(@destructive_bg_color, 0.25);
  color: @destructive_color;
}
button.row-delete:active { transform: scale(0.96); border-radius: 8px; }
button.row-delete.confirming,
list.notes-list > row:hover button.row-delete.confirming {
  opacity: 1;
  padding: 0 12px;
  background: alpha(@destructive_bg_color, 0.3);
  color: @destructive_color;
}

button.fab {
  background: @m3_primary;
  color: @m3_on_primary;
  border: none;
  background-image: none;
  border-radius: 32px;
  min-height: 64px;
  padding: 0 24px;
  font-weight: 700;
  font-size: 14px;
  box-shadow: none;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1),
              transform 200ms cubic-bezier(0.34, 1.56, 0.64, 1),
              background-color 200ms cubic-bezier(0.2, 0, 0, 1);
}
button.fab:hover  { background: mix(@m3_primary, @m3_on_primary, 0.12); border-radius: 22px; }
button.fab:active { background: mix(@m3_primary, @m3_on_primary, 0.2); border-radius: 14px; transform: scale(0.96); }

/* ---------- editor card ---------- */
.editor-card {
  background: @m3_surface;
  border-radius: 40px;
  margin: 12px 12px 12px 4px;
}
.editor-date { font-size: 12px; font-weight: 500; color: @m3_on_surface_variant; }

button.tonal-circle,
menubutton.tonal-circle > button {
  min-width: 48px;
  min-height: 48px;
  padding: 0;
  border-radius: 24px;
  border: none;
  background-image: none;
  background: @m3_container_high;
  color: @m3_on_surface;
  box-shadow: none;
  font-weight: 700;
  font-size: 15px;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1),
              transform 200ms cubic-bezier(0.34, 1.56, 0.64, 1),
              background-color 200ms cubic-bezier(0.2, 0, 0, 1),
              color 200ms cubic-bezier(0.2, 0, 0, 1);
}
button.tonal-circle:hover,
menubutton.tonal-circle > button:hover { background: @m3_container_highest; border-radius: 14px; }
button.tonal-circle:active,
menubutton.tonal-circle > button:active { transform: scale(0.96); border-radius: 8px; }
menubutton.tonal-circle > button:checked { background: @m3_primary; color: @m3_on_primary; border-radius: 14px; }
button.tonal-circle:checked { background: @m3_primary; color: @m3_on_primary; border-radius: 14px; }
button.tonal-circle:disabled,
menubutton.tonal-circle > button:disabled { opacity: 0.38; }
button.tonal-circle.danger:hover { background: alpha(@destructive_bg_color, 0.2); color: @destructive_color; }
button.tonal-circle.danger.confirming {
  padding: 0 24px;
  background: alpha(@destructive_bg_color, 0.3);
  color: @destructive_color;
  border-radius: 24px;
}

.gutter { color: @m3_outline; background: transparent; }
textview.note-text border { background: transparent; }
textview.preview-text, textview.preview-text text { background: transparent; color: @m3_on_surface; }
textview.preview-text { font-size: 16px; }
textview.note-text, textview.note-text text { background: transparent; color: @m3_on_surface; }
textview.note-text { font-size: 16px; }
.md-table {
  border: 1px solid alpha(@m3_outline, 0.5);
  border-radius: 10px;
  margin: 4px 0;
}
.md-cell { padding: 10px 18px; border-right: 1px solid alpha(@m3_outline, 0.4); border-bottom: 1px solid alpha(@m3_outline, 0.4); }
.md-cell.md-last-col { border-right: none; }
.md-cell.md-last-row { border-bottom: none; }
.md-cell.md-th { background: @m3_container_highest; font-weight: 700; }
.md-cell.md-td { background: @m3_container_high; }
.md-cell link { color: @m3_accent_text; }
.math-label { font-size: 16px; font-style: italic; color: @m3_on_surface; }
.math-label.math-display { font-size: 20px; }
.md-image { border-radius: 8px; }
.m3-check { padding: 0; margin: 0; min-width: 0; min-height: 0; }
.m3-check check {
  min-width: 14px;
  min-height: 14px;
  margin: 0;
  padding: 0;
  border-radius: 5px;
  border: 2px solid @m3_outline;
  background: transparent;
  box-shadow: none;
  -gtk-icon-size: 14px;
  transition: background-color 200ms cubic-bezier(0.2, 0, 0, 1), border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1);
}
.m3-check check:hover   { border-color: @m3_primary; }
.m3-check check:checked { background: @m3_primary; border-color: @m3_primary; color: @m3_on_primary; border-radius: 4px; }
textview.note-text text selection { background: alpha(@m3_primary, 0.28); }

/* ---------- formatting popover ---------- */
popover.m3-popover > contents {
  background: @m3_container_high;
  border-radius: 32px;
  padding: 12px;
  border: none;
  box-shadow: none;
}
popover.m3-popover > arrow { background: transparent; border: none; box-shadow: none; }
.fmt-group { margin-bottom: 8px; }
.fmt-btn {
  background-image: none;
  background: @m3_container_highest;
  color: @m3_on_surface;
  border: none;
  box-shadow: none;
  border-radius: 8px;
  min-height: 48px;
  min-width: 48px;
  padding: 0 16px;
  font-size: 14px;
  font-weight: 600;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1),
              transform 200ms cubic-bezier(0.34, 1.56, 0.64, 1),
              background-color 200ms cubic-bezier(0.2, 0, 0, 1);
}
.fmt-group > .fmt-btn:first-child { border-radius: 24px 8px 8px 24px; }
.fmt-group > .fmt-btn:last-child  { border-radius: 8px 24px 24px 8px; }
.fmt-group > .fmt-btn:only-child  { border-radius: 24px; }
.fmt-btn:checked { background: @m3_primary; color: @m3_on_primary; }
.fmt-btn:hover  { background: @m3_secondary_container; color: @m3_on_secondary_container; }
.fmt-btn:active { background: @m3_primary; color: @m3_on_primary; border-radius: 24px; transform: scale(0.96); }

/* ---------- workspaces ---------- */
.ws-bar { padding: 2px 0; }
button.ws-chip {
  min-height: 48px;
  min-width: 48px;
  padding: 0;
  border-radius: 24px;
  border: none;
  background-image: none;
  box-shadow: none;
  font-size: 14px;
  font-weight: 700;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1),
              transform 200ms cubic-bezier(0.34, 1.56, 0.64, 1),
              background-color 200ms cubic-bezier(0.2, 0, 0, 1),
              color 200ms cubic-bezier(0.2, 0, 0, 1);
}
button.ws-chip:checked { padding: 0 20px; }
button.ws-chip:hover   { border-radius: 14px; }
button.ws-chip:active  { border-radius: 8px; transform: scale(0.96); }
button.ws-chip.ws-all { background: @m3_container_high; color: @m3_on_surface; }
button.ws-chip.ws-all:hover { background: @m3_container_highest; }
button.ws-chip.ws-all:checked { background: @m3_primary; color: @m3_on_primary; }
button.ws-chip.ws-add { background: transparent; color: @m3_on_surface_variant; }
button.ws-chip.ws-add:hover { background: @m3_container_high; }
.ws-mark { font-size: 14px; }

button.ws-row {
  background: transparent;
  color: @m3_on_surface;
  border: none;
  box-shadow: none;
  background-image: none;
  border-radius: 22px;
  min-height: 48px;
  padding: 0 16px;
  font-weight: 600;
}
button.ws-row:hover { background: alpha(@m3_on_surface, 0.08); }

/* workspace dialog */
.section-label { font-size: 12px; font-weight: 700; color: @m3_on_surface_variant; margin-top: 8px; }
entry.m3-field {
  background: @m3_container_highest;
  color: @m3_on_surface;
  border-radius: 24px;
  min-height: 48px;
  padding: 0 16px;
  border: none;
  box-shadow: none;
  outline: 2px solid transparent;
  outline-offset: -2px;
  font-size: 14px;
}
entry.m3-field:focus-within { outline-color: @m3_primary; }
entry.m3-field.error { outline-color: @destructive_color; }
button.swatch {
  min-width: 36px;
  min-height: 36px;
  padding: 0;
  border-radius: 18px;
  border: none;
  box-shadow: none;
  background-image: none;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1);
}
button.swatch:hover { border-radius: 10px; }
button.swatch:checked { outline: 3px solid @m3_on_surface; outline-offset: 2px; }
button.icon-pick {
  min-width: 48px;
  min-height: 48px;
  padding: 0;
  border-radius: 14px;
  border: none;
  box-shadow: none;
  background-image: none;
  background: @m3_container_highest;
  color: @m3_on_surface;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1), background-color 200ms cubic-bezier(0.2, 0, 0, 1);
}
button.icon-pick:hover { background: @m3_secondary_container; }
button.icon-pick:checked { background: @m3_primary; color: @m3_on_primary; border-radius: 24px; }
button.pill-primary {
  min-height: 48px;
  padding: 0 28px;
  border-radius: 24px;
  border: none;
  box-shadow: none;
  background-image: none;
  background: @m3_primary;
  color: @m3_on_primary;
  font-weight: 700;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1), transform 200ms cubic-bezier(0.34, 1.56, 0.64, 1);
}
button.pill-primary:hover  { border-radius: 14px; }
button.pill-primary:active { transform: scale(0.96); border-radius: 8px; }
button.ws-delete {
  min-height: 48px;
  padding: 0 16px;
  border-radius: 24px;
  border: none;
  box-shadow: none;
  background-image: none;
  background: transparent;
  color: @destructive_color;
  font-weight: 700;
}
button.ws-delete:hover { background: alpha(@destructive_bg_color, 0.2); }
button.ws-delete.confirming { background: alpha(@destructive_bg_color, 0.3); }

/* ---------- completion popup + selection toolbar ---------- */
popover.completion > contents { padding: 6px; border-radius: 24px; }
list.comp-list { background: transparent; }
list.comp-list > row {
  border-radius: 16px;
  padding: 8px 14px;
  font-size: 14px;
  font-weight: 600;
  min-height: 24px;
}
list.comp-list > row:hover { background: alpha(@m3_on_surface, 0.07); }
list.comp-list > row:selected { background: @m3_secondary_container; color: @m3_on_secondary_container; }
.comp-hint { font-size: 12px; font-weight: 500; color: @m3_on_surface_variant; }
popover.sel-toolbar > contents { padding: 6px; border-radius: 28px; }
popover.sel-toolbar .fmt-btn { min-width: 40px; min-height: 40px; padding: 0; }

/* ---------- backlinks ---------- */
.backlinks { padding: 8px 16px 12px 16px; }
.backlinks-label { font-size: 12px; font-weight: 700; color: @m3_on_surface_variant; }
button.backlink-chip {
  min-height: 32px;
  padding: 0 14px;
  border-radius: 16px;
  border: none;
  box-shadow: none;
  background-image: none;
  background: @m3_container_high;
  color: @m3_accent_text;
  font-size: 12px;
  font-weight: 600;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1), background-color 200ms cubic-bezier(0.2, 0, 0, 1);
}
button.backlink-chip:hover { background: @m3_secondary_container; border-radius: 10px; }
list.palette-list > row { padding: 10px 14px; }

/* ---------- three-pane layout (navigation | note list | editor) ---------- */
.nav-section { font-size: 12px; font-weight: 700; color: @m3_on_surface_variant; }
button.nav-row {
  min-height: 44px;
  padding: 0 14px;
  border-radius: 22px;
  border: none;
  box-shadow: none;
  background-image: none;
  background: transparent;
  color: @m3_on_surface;
  font-size: 14px;
  font-weight: 600;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1),
              background-color 200ms cubic-bezier(0.2, 0, 0, 1);
}
button.nav-row:hover   { background: alpha(@m3_on_surface, 0.07); border-radius: 14px; }
button.nav-row:checked { background: @m3_secondary_container; color: @m3_on_secondary_container; }
.nav-count { font-size: 12px; font-weight: 600; color: @m3_on_surface_variant; }
button.nav-row:checked .nav-count { color: @m3_on_secondary_container; }

.list-card {
  background: mix(@window_bg_color, @window_fg_color, 0.035);
  border-radius: 32px;
  margin: 12px 4px 12px 8px;
}
button.tonal-circle.mini { min-width: 36px; min-height: 36px; border-radius: 18px; padding: 0; }
button.tonal-circle.accent { background: @m3_primary; color: @m3_on_primary; }
button.tonal-circle.accent:hover { background: mix(@m3_primary, @m3_on_primary, 0.12); }

.meta-row { padding: 4px 20px 8px 20px; }
menubutton.ws-pill > button {
  min-height: 36px;
  padding: 0 14px;
  border-radius: 18px;
  border: none;
  box-shadow: none;
  background-image: none;
  background: @m3_container_high;
  color: @m3_on_surface;
  font-size: 13px;
  font-weight: 700;
  transition: border-radius 300ms cubic-bezier(0.34, 1.56, 0.64, 1), background-color 200ms cubic-bezier(0.2, 0, 0, 1);
}
menubutton.ws-pill > button:hover { border-radius: 10px; }
.tag-chip { font-size: 12px; font-weight: 600; padding: 2px 10px; min-height: 0; border-radius: 12px; background: @m3_container_high; color: @m3_on_surface; border: none; box-shadow: none; }
.tag-chip:hover { background: @m3_container_highest; }
.image-unused { color: @warning_color; }
.tag-chip-row { font-size: 11px; padding: 1px 8px; color: @m3_accent_text; }
.ws-tag { font-size: 11px; font-weight: 700; padding: 1px 9px; border-radius: 10px; background: @m3_container_high; }
.note-row-time { color: @m3_accent_text; }
list.notes-list > row:selected .note-row-time { color: @m3_on_secondary_container; }
.note-row-tasks { font-size: 12px; font-weight: 600; color: @m3_on_surface_variant; }
progressbar.task-bar trough { min-height: 6px; min-width: 36px; border-radius: 3px; background: @m3_container_highest; }
progressbar.task-bar progress { min-height: 6px; border-radius: 3px; background: @m3_primary; }
list.notes-list > row { padding: 10px 14px; }

/* ---------- flatter, Inkdrop-like panes ---------- */
.list-card { margin: 0; border-radius: 0; }
.editor-card { margin: 0; border-radius: 0; }
list.notes-list > row,
list.notes-list > row:hover,
list.notes-list > row:selected {
  margin: 0;
  border-radius: 0;
  padding: 12px 20px;
}
list.notes-list > row { border-bottom: 1px solid alpha(@m3_on_surface, 0.06); }
button.nav-row, button.nav-row:hover { border-radius: 10px; }
.list-title-box { margin: 0 8px; }
.editor-title { font-size: 22px; font-weight: 800; margin: 6px 20px 0 20px; }

/* ---------- compact toolbar controls ---------- */
button.tonal-circle,
menubutton.tonal-circle > button {
  min-width: 36px;
  min-height: 36px;
  border-radius: 18px;
  font-size: 13px;
}
button.tonal-circle:hover,
menubutton.tonal-circle > button:hover,
menubutton.tonal-circle > button:checked,
button.tonal-circle:checked { border-radius: 10px; }
button.tonal-circle.mini { min-width: 32px; min-height: 32px; border-radius: 16px; }
button.tonal-circle .glyph,
menubutton.tonal-circle .glyph,
.mode-btn .glyph { font-size: 15px; }
button.tonal-circle.danger.confirming { padding: 0 14px; }
button.mode-btn { min-width: 36px; min-height: 36px; padding: 0 10px; }
.fmt-group > .mode-btn:first-child { border-radius: 18px 6px 6px 18px; }
.fmt-group > .mode-btn:last-child  { border-radius: 6px 18px 18px 6px; }
.fmt-group > .mode-btn:not(:first-child):not(:last-child) { border-radius: 6px; }
menubutton.ws-pill > button { min-height: 32px; padding: 0 12px; font-size: 12px; }

/* ---------- alignment + compact menus ---------- */
.fmt-group.mode-group { margin-bottom: 0; }
popover.m3-popover > contents { padding: 8px; border-radius: 22px; }
button.ws-row {
  min-height: 32px;
  padding: 0 12px;
  border-radius: 16px;
  font-size: 13px;
}
button.ws-row .glyph { font-size: 15px; }

.vim-mode { font-size: 11px; font-weight: 800; padding: 2px 10px; border-radius: 10px; background: @m3_primary; color: @m3_on_primary; }
.vim-mode.vim-normal { background: @m3_primary; color: @m3_on_primary; }
.vim-mode.vim-insert { background: @success_color; color: @window_bg_color; }
.vim-mode.vim-visual { background: @warning_color; color: @window_bg_color; }
.vim-mode.vim-vline  { background: mix(@destructive_color, @accent_color, 0.5); color: @window_bg_color; }

/* ---------- resizable pane handles ---------- */
paned > separator,
paned.wide > separator {
  min-width: 4px;
  min-height: 4px;
  background: alpha(@m3_on_surface, 0.08);
  border: none;
  box-shadow: none;
  transition: background-color 200ms cubic-bezier(0.2, 0, 0, 1);
}
paned > separator:hover,
paned > separator:active { background: alpha(@m3_primary, 0.55); }

/* ---------- vim search bar ---------- */
.find-bar { padding: 8px 16px; background: @m3_container_high; }
.find-prefix { font-weight: 800; font-size: 15px; color: @m3_accent_text; }
.find-count { font-size: 12px; font-weight: 600; color: @m3_on_surface_variant; }
entry.find-entry {
  background: @m3_container_highest;
  color: @m3_on_surface;
  border-radius: 16px;
  min-height: 32px;
  padding: 0 12px;
  border: none;
  box-shadow: none;
  outline: 2px solid transparent;
  outline-offset: -2px;
  font-size: 13px;
}
entry.find-entry:focus-within { outline-color: @m3_primary; }
"#;
