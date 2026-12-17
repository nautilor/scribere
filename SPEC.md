# Scribere — product & implementation spec

A markdown note-taking app with a Material 3 Expressive look. The current build is a GTK4 / libadwaita
desktop app in Rust. This document describes **what it does and how**, independent of the toolkit, so it can
be re-implemented (for example as a terminal app). Section 9 covers the terminal port specifically.

Contents: 1 Overview · 2 Storage · 3 Notes & sidebar · 4 Editor · 5 Markdown · 6 Workspaces ·
7 Interaction · 8 Visual design · 9 Terminal port · 10 Architecture · 11 Gotchas · 12 Packaging · 13 Checklist

---

## 1. Overview

- Two panes: **sidebar** (title, workspace chips, search, grouped note list, "New note" button) and
  **editor** (toolbar + text area).
- Notes are plain `.md` files. The first line is the title.
- Markdown is styled **while typing** in the same text area (no separate preview pane). A **live preview**
  mode hides the markup away from the cursor and turns task markers into clickable checkboxes.
- Notes can be grouped into user-defined **workspaces** with a colour and an icon (work, personal, …).
- Colours follow the user's system theme and update live when the theme files change.
- Autosave, no "save" button. Nothing is ever lost on quit.

Stack used: Rust, `gtk4` 0.10, `libadwaita` 0.8 (feature `v1_5`), `pulldown-cmark` 0.13 (markdown events with
byte offsets), `syntect` 5 (parsing only, `regex-fancy`, default syntaxes). Nix flake for build and install.

---

## 2. Storage

Data directory: `$XDG_DATA_HOME/scribere/` (default `~/.local/share/scribere/`; an old `expressive-notes/` folder is renamed on first start).

| File | Content |
| --- | --- |
| `note-<unix-ms>.md` | One note. Plain UTF-8 markdown. ID = file stem. `modified` = file mtime. |
| `workspaces.tsv` | One workspace per line: `id<TAB>name<TAB>#RRGGBB<TAB>icon-key`. IDs look like `w<unix-ms>`. Tabs/newlines in names are replaced by spaces. |
| `assignments.tsv` | `note-id<TAB>workspace-id`, only for notes that are in a workspace. Rewritten whole on every change. |
| `.initialized` | Empty marker. Created on first launch. |

Rules:

- **Welcome note** is created only if `.initialized` does not exist *and* the folder has no notes. After that,
  an empty folder stays empty (deleting the last note must not bring the welcome note back).
- Missing / corrupt `workspaces.tsv` or `assignments.tsv` lines are ignored (`filter_map` on parse).
- **Delete = move to trash** (`gio::File::trash`), falling back to `remove_file`. Then rewrite `assignments.tsv`.
- A note the user left **blank** (only whitespace) is deleted silently when they switch away from it or close
  the window.
- Saving writes the whole file and sets `modified = now`. List order is `modified` descending.

Welcome note text (shown once, doubles as a feature demo):

````md
# Welcome to Scribere

Write in **Markdown** and watch it style itself as you type.

## Try it
- **Bold**, *italic*, ~~strikethrough~~ and `inline code`
- [x] Checklists work
- [ ] Press Enter to continue a list

> Quotes stay calm and readable.

```sh
echo "fenced code blocks look like this"
```

Use the **Aa** button to format and **Ctrl+N** for a new note.
Press **Ctrl+K** for every command, or **Ctrl+F** to jump to a note.
````

---

## 3. Notes & sidebar

### 3.1 Title and snippet (derived, never stored)

From the note text, take non-empty trimmed lines:

- **title** = first line, **snippet** = second non-empty line.
- Clean each: strip leading `#`s, then one list/quote prefix (`- [ ] `, `- [x] `, `- [X] `, `- `, `* `, `+ `,
  `> `), then remove `**`, `~~` and backticks. Trim.
- Empty title → `New note`. Empty snippet → `No additional text`.

### 3.2 Date grouping (local time)

`days_ago(ts)`: 0 if `ts` is after today's local midnight, else `ceil((midnight - ts) / 86400)`.

| days_ago | Group header |
| --- | --- |
| 0 | Today |
| 1 | Yesterday |
| 2–7 | Previous 7 days |
| 8–30 | Previous 30 days |
| more | Older |

A header is drawn above a row when it is the first visible row or its group differs from the previous *visible*
row (so filtering/search keeps headers correct).

### 3.3 Row

Title (bold, 1 line, ellipsized), then a second line: **time label** + snippet (ellipsized).

Time label: today → `3:10 PM`; 1–6 days → weekday name (`Monday`); older → `Oct 28`, or `Oct 28, 2025` if not
the current year. Editor header date: `November 27, 2026 at 6:31 PM`.

- In the **All** view, a row whose note belongs to a workspace shows that workspace's icon (in its colour)
  before the title.
- On hover a small **×** appears at the right of the title line (see 7.2 for the delete flow).
- Selected row has a distinct tonal background and a rounder shape.

### 3.4 Search

Live filter, case-insensitive substring over the **full note text** (not just title). Combined (AND) with the
workspace filter. Hides rows; group headers recompute.

### 3.5 Counter

Under the "Notes" title: `N note` / `N notes`, counting notes in the selected workspace (not the search).

### 3.6 New note

Creates an empty note in the **selected workspace** (none when "All"), puts it first, selects it, clears the
search, focuses the editor. If the current note is still empty, reuse it instead of creating another.

### 3.7 Empty state

No note selected (or workspace empty): editor area shows "No note selected / Create a note to get started";
toolbar actions (format, preview, workspace, delete) are disabled.

---

## 4. Editor

- Plain multi-line text area, word wrap, margins ~32 px, comfortable line spacing.
- **First line is styled as the title** (very large, heavy), whatever markup it contains.
- **Autosave**: every change updates the in-memory note immediately (so title/snippet are fresh), and a
  **600 ms debounce** writes the file. Switching notes, creating, deleting, quitting → flush first.
- After a flush the list is re-sorted and rebuilt (selection preserved by note ID).
- **Selecting a note** loads text, puts the cursor at the start, restyles, shows the date.
- Undo/redo: the toolkit's own; programmatic edits (format buttons, checkbox toggle) are grouped as one
  user action each.

### 4.1 Formatting actions (`Aa` popover + shortcuts)

Two primitives:

1. **wrap(prefix, suffix, placeholder)** — wrap the selection (or insert `placeholder`) and select the inner
   text. Used for bold `**`, italic `*`, strike `~~`, inline code `` ` ``, code block ```` ```\n … \n``` ````,
   link `[text](https://)`.
2. **toggle_prefix(prefix)** — for every selected line (or the cursor line): if the line already starts with
   `prefix`, remove the block marker; otherwise replace any existing block marker with `prefix`.
   Block markers recognised: `# `…`###### `, `- [ ] `, `- [x] `, `- `, `* `, `+ `, `> `, `N. `.
   Used for `# `, `## `, `### `, `- `, `1. `, `- [ ] `, `> `.
   A selection ending at column 0 of a line does not include that line.

Popover layout (grouped pill buttons): Title/Heading/Subheading · **B** *I* ~~S~~ `code` ·
List/Numbered/Tasks · Quote/Code block/Link.

### 4.2 List continuation (Enter)

On Enter with no selection and the cursor at or after the list marker of the current line:

- Line is `- `, `* `, `+ `, `- [ ] `/`- [x] ` (task) or `N. `:
  - If there is **no text after the marker** and the cursor is at line end → delete the marker (ends the list).
  - Else insert newline + same indent + next marker (`- [ ] ` for tasks, `N+1. ` for numbers, same bullet).
- Otherwise normal Enter. Shift/Ctrl/Alt+Enter are never intercepted.

---

## 5. Markdown

### 5.1 Parsing

Parse the whole buffer on every change with `pulldown-cmark` (options: strikethrough, task lists), iterating
`(event, byte_range)`. Build a `byte → char offset` table once per pass (text widgets address by character).
The whole styling pass is: remove all styles, then re-apply. (Fast enough for notes; no incremental parsing.)

### 5.2 Elements and styling

| Element | Style on content | Markup chars |
| --- | --- | --- |
| First line | huge, extra bold (title) | — |
| `#` / `##` / `###`+ | h1 ×1.6 / h2 ×1.35 / h3 ×1.15, bold | `#`s + spaces dimmed |
| `**x**` | bold | `**` dimmed |
| `*x*` | italic | `*` dimmed |
| `~~x~~` | strikethrough | `~~` dimmed |
| `` `x` `` | monospace, tinted background | backticks dimmed |
| ```` ``` ```` block | monospace, full-width tinted block | fence lines dimmed |
| `> x` | italic, secondary colour | `>` dimmed |
| `[t](u)` | accent colour + underline | `[` and `](u)` dimmed |
| list item | marker bold + accent colour | — |
| task `[ ]`/`[x]` | marker accent | — |
| `---` | dimmed | — |

Style priority = creation order, later wins: quote, bold, italic, strike, link, listmark, code, codeblock,
syntax colours, h3, h2, h1, firstline, marker, task, hidden.

### 5.3 Code block syntax highlighting

For fenced blocks whose info string's first word (split on whitespace, `,`, `{`) names a known syntax
(`find_syntax_by_token`: `sh`, `js`, `python`, `rust`, `c`, `go`, `json`, `html`, `css`, `yaml`, …):
run `ParseState` line by line over the block's `Text` events, keep a `ScopeStack`, and for each span classify
the **innermost matching scope** (first hit wins, empty = uncoloured):

| Scope prefix | Category |
| --- | --- |
| `comment` | comment (italic) |
| `string` | string |
| `constant.numeric`, `constant.language`, `constant.character.escape` | number |
| `keyword.operator` | none |
| `keyword`, `storage.type.function`, `storage.modifier` | keyword |
| `storage.type`, `entity.name.type/class/struct/enum`, `support.type/class`, `entity.other.inherited-class` | type |
| `entity.name.function`, `support.function`, `variable.function` | function |

Only trust a `Text` event slice if its length equals its source range length. Do not colour the trailing
newline. Unknown language → plain block. Colours come from the theme (see 8.2).

### 5.4 Live preview (toggle: eye button / Ctrl+E, default **on**)

Same text, same styles, plus:

- **Hide markup** (`#`, `**`, `*`, `~~`, backticks, `>`, link `[`/`](url)`, fence lines) **unless the cursor
  (or selection) touches that line**. Code-block fences are revealed while the cursor is anywhere inside the
  block. This is the "Obsidian-style" reveal and is what makes editing predictable.
- Hidden means *collapsed to ~zero width and painted in the page colour* (font scale 0.05). Fence lines are
  collapsed together with their newline so no blank lines remain.
- **Task items** (`- [ ]` / `- [x]`) on lines the cursor is not on: hide the `- `, and replace `[ ]` with a
  **real checkbox**. Clicking it flips the character between the brackets (` ` ↔ `x`) in the buffer —
  so the file stays plain markdown and the change autosaves like any edit.
- When the cursor moves to a different line (or selection lines change) restyle again; skip the work if the
  touched line range did not change.
- Bullets (`-`, `*`) and numbered markers stay visible (accent, bold).
- Toggling preview off shows the raw styled markup and removes all checkboxes.

---

## 6. Workspaces

A workspace = `{ id, name, color, icon }`. A note belongs to **zero or one** workspace.

### 6.1 Palette

Colours: `#00897B #1E88E5 #5C6BC0 #8E24AA #D81B60 #E53935 #FB8C00 #F9A825 #43A047 #8D6E63`.
Text colour on a solid workspace colour: black-ish (`#1C1B1F`) if luma `(299R+587G+114B)/1000 > 150`, else white.

Icons (key → Material Design Icons code point): folder F024B, briefcase F00D6, home F02DC, account F0004,
school F0474, heart F02D1, star F04CE, book F14F7, code F0174, cart F0110, airplane F001D, music F075A,
flask F0093, lightbulb F0335, palette F03D8, gamepad F0297, dumbbell F01E6, camera F0100.
Extras: "All" chip F06B8 (note-multiple), edit F03EB (pencil). Fallback when the icon font is missing: a
generic folder symbol.

### 6.2 Chip bar (under the "Notes" title)

`[All] [workspace…] [+]`. Idle chips are circles with just the icon, tinted with the workspace colour
(~22 % alpha background, colour as icon). The **selected** chip is a filled pill (solid colour, contrast text)
that also shows the workspace **name**. `All` is neutral when idle and uses the primary colour when selected.
`+` opens the create dialog. The bar scrolls horizontally when it overflows.

### 6.3 Behaviour

- **Select workspace** (`None` = All): flush pending save; set filter. Keep the current note if it belongs to
  the view; else select the first note in the view; else blank-discard + show empty state. Rebuild chips and
  list, refresh the toolbar workspace button.
- **Edit button** (pencil, next to the "Notes" title) is visible only when a workspace is selected.
- **Create / edit dialog**: name field (max 40 chars; empty name → error state, no save), colour swatches,
  icon grid, `Create`/`Save`. Edit dialog also has **Delete** (two-press confirm, see 7.2).
  Create → new id, persist, select it. Default colour = palette[count % 10], default icon = folder.
- **Delete workspace**: remove it; notes **keep existing** but become unassigned; persist both files; if it
  was selected, go to All.
- **Move note**: toolbar button shows the note's workspace icon (in its colour; folder if none). Its popover
  lists `No workspace` + all workspaces. Assigning while a *different* workspace is selected switches the view
  to the target so the note stays visible.

### 6.4 Folders

Each workspace can hold a tree of **folders** (nesting is unlimited). Notes stay flat files; the tree is metadata:

- `folders.tsv`: `id<TAB>name<TAB>parent-id (or empty)<TAB>workspace-id`.
- `placements.tsv`: `note-id<TAB>folder-id`, only for notes inside a folder.
- With a workspace selected, the **note list** (middle column) is a tree: folders first (by name), then the notes
  of that level; children are indented. Clicking a folder row folds / unfolds it (`folders.collapsed` in
  `settings.tsv`). The count on a folder includes its subfolders. "All notes" stays a flat list.
- Searching or filtering by tag flattens the tree: matching notes show, folder rows hide.
- **New folder** button in the list header (only with a workspace selected). Right-click a folder: New subfolder,
  Rename, Delete. Deleting moves its notes and subfolders up to the parent; no note is deleted.
- **Drag and drop**: drag a note or a folder onto a folder to move it in; onto a note to file it beside that
  note; onto empty space to move it to the top level. A folder cannot go into itself or its own subfolders.
- A note's right-click menu also has a **Folder** section (paths of the workspace's folders).
- New notes land in the folder last clicked or last opened. Changing a note's workspace clears its folder;
  deleting a workspace deletes its folders.

---

## 7. Interaction

### 7.1 Shortcuts

| Key | Action |
| --- | --- |
| Ctrl+N | New note |
| Ctrl+F | Focus search (shows the filter again if it is switched off in the settings; it hides when focus leaves and it is empty) |
| Ctrl+Up / Ctrl+Down | Move the selected lines (or the cursor line) up / down; in V-LINE the selection follows |
| Ctrl+B / Ctrl+I | Bold / italic (wrap selection) |
| Ctrl+E | Toggle live preview |
| Enter | Continue/end a list (4.2) |

### 7.2 Destructive actions: two-press confirm (no dialogs)

Used for delete-note (row ×, toolbar trash) and delete-workspace.

1. First press: button changes to a red pill with a label (`Delete?` / `Tap to confirm`), stays armed.
2. Second press within **3 s**: perform the action. Otherwise it reverts.
3. The toolbar trash is **disarmed whenever the selected note changes** (so it can never delete a different
   note than the one it was armed for).

Deleting a note moves it to the trash (recoverable). If it was the open note, select the next note *inside the
current workspace view*, or show the empty state.

### 7.3 Window close

Flush pending save; delete the current note if blank.

---

## 8. Visual design

Reference look: Material 3 Expressive on a dark base. Principles (also in `DESIGN.md` if present):

- **Shapes**: everything is a pill or a squircle. Radius scale 14 / 22 / 32 / 40, inner 8, or full pill.
  Buttons **morph**: round at rest → tighter on hover → tighter still and scaled to ~0.96 on press; toggled-on
  buttons use the tight shape + primary colour.
- **No borders, no shadows.** Depth is only tonal lightness steps (surface < container < high < highest).
- **Motion**: shape changes use a springy ease with slight overshoot (`cubic-bezier(0.34, 1.56, 0.64, 1)`,
  ~300 ms); colour/opacity use a plain ease (`cubic-bezier(0.2, 0, 0, 1)`, ~200 ms). Nothing animates on its own.
- **Type**: UI 12 / 14 / 15 / 19 px scale; editor body 16 px; one proportional font
  (JetBrainsMono Nerd Font Propo here) + Material Design Icons from the same font; sentence case labels.
- **Spacing**: 8 px grid; hit targets ≥ 32 px (mostly 48).
- **Layout**: sidebar 380 px wide on the window background; editor is a rounded card (radius 40) inset 12 px;
  "New note" is an extended FAB (pill, accent colour) pinned bottom-right of the sidebar; the editor toolbar has
  `Aa` · eye · workspace · centred date · trash · window controls.

### 8.1 Colour tokens (derived from the system theme, never hard-coded)

Everything derives from the theme's named colours (`window_bg`, `window_fg`, `view_bg`, `accent_bg/fg/color`,
`destructive_*`, `success`, `warning`, palette `green_3` `orange_3` `blue_3` `purple_3`):

| Token | Definition |
| --- | --- |
| primary / on-primary | accent bg / accent fg |
| surface (editor card) | view bg mixed 5 % toward window fg |
| container (window) | window bg |
| container-high / highest | window bg mixed 8 % / 13 % toward window fg |
| on-surface-variant | window fg mixed 20 % toward window bg |
| secondary-container (selected row) | window bg mixed 28 % toward accent |
| tertiary-container (inline code bg) | window bg mixed 40 % toward destructive |
| outline | window fg mixed 55 % toward window bg |
| syntax comment / string / number / keyword / function / type | fg·bg 45 % / fg+green 55 % / fg+orange 60 % / accent / fg+blue 55 % / fg+purple 55 % |

Light and dark both work because the tokens are relative to the theme. Dim markup uses `outline`;
`hidden` and the `[ ]` under a checkbox use `surface`.

### 8.2 Theme hot reload

Watch `~/.config/gtk-4.0/gtk.css`, `gtk-dark.css`, every `@import`ed file (recursively), symlink targets, and
their parent directories. On change (200 ms debounce, also on dark/light switch) reload the stylesheet and
re-read the colours used by text styles. Invalid CSS must log, not crash.

### 8.3 App icon

Teal squircle (`#00695C`, tonal blobs `#00897B` / `#005046`), white page with a title bar, a checked task and
an open task (`data/icons/hicolor/scalable/apps/dev.scribere.Scribere.svg`).

---

## 9. Porting to a terminal app

Suggested stack (Rust): `ratatui` + `crossterm`, `pulldown-cmark`, `syntect` (parsing; map scopes with the table
in 5.3), `ratatui-textarea`/`tui-textarea` or a custom editor widget, `dirs` for paths. Keep the storage
format (section 2) identical so both apps can share the same notes folder.

### 9.1 Feature mapping

| GUI | Terminal equivalent |
| --- | --- |
| Two panes | Left list (≈ 32–40 cols) + right editor; collapse to one pane under ~80 cols |
| Window background / card | Two background shades; rounded corners via box-drawing (`╭╮╰╯`) |
| Workspace chips | Single row of `[icon name]` tabs; selected = reverse/filled with workspace RGB; use Nerd Font glyphs, fall back to the first letter of the name |
| Colour tokens | Read terminal palette via ANSI 0–15, or use truecolor derived from a configurable base; keep the same *roles* (primary, container-high, dim, …) |
| Styled text | Text attributes: bold, italic, strikethrough (`CROSSED_OUT`), underline, dim; code bg = a tinted background |
| Larger headings | Not possible: use bold + accent colour, optionally underline `═══` rule below h1 / the title |
| Hidden markup (live preview) | Do not render the concealed spans (skip them when drawing) — keep a mapping from *display column* to *source column* for the cursor. Reveal the line under the cursor exactly like 5.4 |
| Checkbox widget | Draw `☐` / `☑` (or ` `/`󰄵` Nerd glyphs) in place of `- [ ]`; toggle with **Space/Enter when the cursor is on the line** (or **mouse click**, or a `Ctrl+Space` binding) — flips the char in the source |
| Hover × to delete | Press `d` / `Delete` in the list; use the same two-press confirm (status bar shows `Press d again to delete`, 3 s timeout) |
| Popover for formatting | Command mode / `Ctrl+K` palette, or direct bindings (below) |
| Dialog for workspace | A modal: name input, colour row (←/→), icon grid (arrows), Enter = save |
| Animations / morphing | Drop them (optionally a short 1-frame highlight); not worth the complexity |
| Hot reload | Re-read the config/theme file on change (`notify` crate) |
| Search | `/` in the list focuses a filter prompt; same full-text substring rule |

### 9.2 Suggested keymap

| Context | Key | Action |
| --- | --- | --- |
| Global | `Tab` / `Ctrl+W` | Switch focus list ⇄ editor |
| Global | `Ctrl+N` | New note |
| Global | `Ctrl+E` | Toggle live preview |
| Global | `Ctrl+Q` | Quit (flush first) |
| List | `j k` / arrows | Move |
| List | `/` | Search |
| List | `d` | Delete (two-press) |
| List | `[` `]` or `1-9` | Previous/next workspace, jump to workspace (0 = All) |
| List | `m` | Move note to workspace (picker) |
| List | `w` / `W` | New / edit workspace |
| Editor | `Ctrl+B` `Ctrl+I` | Bold / italic |
| Editor | `Ctrl+K` | Format palette (headings, lists, quote, code block, link) |
| Editor | `Enter` | List continuation (4.2) |
| Editor | `Space` on a task line | Toggle checkbox (only when not typing text; or use `Ctrl+Space`) |

### 9.3 Editor engine notes for a TUI

- Store the buffer as lines of `String`; re-run the markdown pass per change (the same approach is fine).
- Produce for each line a list of **spans** `(start_col, end_col, style)` and a list of **concealed ranges**.
  Rendering = walk the source line, skip concealed ranges when not on the cursor line, apply span styles.
- Use **grapheme clusters / display width** (`unicode-width`, `unicode-segmentation`), not bytes, for columns.
- Word-wrap in display columns; the wrap must be computed *after* concealment so lines don't wrap early.
- Convert `pulldown-cmark` byte offsets → (line, byte-in-line) → column. Keep helper `line_starts[]`.
- Code-block highlighting: run syntect per block; cache by (block text, language) to keep typing fast.

---

## 10. Architecture (current code)

| File | Responsibility |
| --- | --- |
| `src/main.rs` | App shell, `Ui` state, window building, note list, autosave, checkbox overlay pool, actions/shortcuts |
| `src/store.rs` | `Note`, `Workspace`, all file I/O, title/snippet derivation, welcome note |
| `src/markdown.rs` | Tag setup, theme colours for tags, the parse→style pass, syntect integration, task-box output |
| `src/format.rs` | `wrap`, `toggle_prefix`, list continuation |
| `src/workspaces.rs` | Palette/icons, generated per-workspace CSS, chip bar, dialog, assignment logic |
| `src/theme.rs` | Token definitions + the whole stylesheet |
| `src/hotreload.rs` | Theme file watcher |
| `data/` | `.desktop` file, SVG icon |
| `flake.nix` | `packages.default`, `apps.default`, `overlays.default`, `devShells.default` |

Core state (`Ui`): `notes: Vec<Note>` (sorted by `modified` desc), `current: Option<id>`, `selected_ws`,
`workspaces`, `dirty`, `loading` (suppresses change handlers while loading a note), `save_timer`, `live`,
`last_cursor`, overlay pool.

Key flows:

- **on_changed** → restyle → update in-memory note → `dirty = true` → (re)start 600 ms save timer.
- **flush** → write file if dirty → `modified = now` → re-sort → return "list order changed".
- **select_note(id)** → flush → drop blank previous note → load text, cursor to start, restyle → returns
  "list needs rebuild" (rebuild is deferred when called from the list's own selection handler).
- **restyle** → run markdown pass with `(live, cursor_lines)` → sync checkbox overlays.

---

## 11. Gotchas learned (worth keeping in any port)

- **Don't rebuild a list from inside its own selection/click handler** — defer with an idle callback.
- **GTK `invisible` text tag crashed** the layout code ("byte index off the end of the line") in combination
  with other tags. Collapsing markup by shrinking it (scale 0.05) + painting it in the page colour is robust.
- **Don't use `GtkTextView`'s own overlay-child API for checkboxes** (`gtk_text_view_remove` warns and the children
  misbehave). Put them in a normal `GtkOverlay` wrapped around the scrolled editor, positioned with margins from
  `buffer_to_window_coords(iter_location(mark))`, in a *pool* (create once, hide the unused, re-point the rest). Hide a
  box instead of using negative margins when it is scrolled out.
- **Foreground alpha 0 is ignored** by text tags — paint hidden text in the background colour instead.
- **Read widget state before mutating the buffer** in a checkbox handler: the edit triggers a restyle that
  remaps the widget to another task.
- **Never hold a `RefCell` borrow while calling something that can re-enter** (set_active → toggled → restyle).
- Use **marks**, not iterators, for anything that outlives a buffer edit; delete stale marks.
- Don't call the same tool that mutates the buffer inside `changed` without a re-entrancy guard (`loading`).
- Debounced writes + flush-on-switch/quit; blank notes must not accumulate.
- Fonts: check the icon font exists at startup (`has_icon_font`) and fall back to plain icons/letters.

---

## 12. Packaging (Nix)

- `nix develop` → shell with Rust toolchain, GTK4, libadwaita, schemas, icon themes; `cargo run`.
- `nix build` / `nix run` → `bin/scribere`, `share/applications/dev.scribere.Scribere.desktop`,
  `share/icons/hicolor/scalable/apps/dev.scribere.Scribere.svg`; the build runs `desktop-file-validate`.
- `overlays.default` exposes `pkgs.scribere` for `environment.systemPackages` / home-manager.
- App ID `dev.scribere.Scribere` (matches the desktop file and `StartupWMClass`).
- Flakes only see **git-tracked** files: `git add -N` new files.

---

## 13. Acceptance checklist for a re-implementation

Storage & notes
- [ ] Notes are `.md` files in the data dir; list sorted by modified desc; grouped Today/Yesterday/…
- [ ] Title/snippet derivation (3.1) and time labels (3.3) match
- [ ] Autosave 600 ms, flush on switch/quit, blank notes removed
- [ ] Welcome note only on first run; deleting everything stays empty after restart
- [ ] Delete = trash with two-press confirm; works from list and from the editor

Editor & markdown
- [ ] First line styled as title
- [ ] Headings, bold, italic, strike, inline code, fenced code, quote, links, lists, task markers styled
- [ ] Code block syntax highlighting with the scope table
- [ ] Format actions (`wrap`, `toggle_prefix`) incl. multi-line and toggle-off
- [ ] Enter continues / ends lists (bullet, number, task)
- [ ] Live preview: markup hidden except on cursor line; fences revealed while inside the block
- [ ] Checkboxes render and toggle `[ ]` ⇄ `[x]` in the source; file stays plain markdown

Workspaces
- [ ] Create/edit/delete with name, 10 colours, 18 icons; persisted in the two TSV files
- [ ] Chip bar with All + workspaces; selected chip shows its name; list/counter filtered
- [ ] New notes go to the selected workspace; assign via picker; view follows the note
- [ ] Deleting a workspace keeps its notes (unassigned)
- [ ] Workspace icon shown on rows in the All view

Quality
- [ ] Search filters by full text and keeps group headers correct
- [ ] Colours derive from the active theme; live reload on change
- [ ] No crashes when toggling preview, moving the cursor, or clicking checkboxes rapidly

---

## 14. Additions inspired by Inkdrop (second iteration)

### 14.1 View modes and the rendered preview
- Toolbar segmented control: **Edit / Side by side / Preview**. Ctrl+E toggles preview-only, Ctrl+P toggles split.
  The mode is persisted (`settings.tsv`, key `view_mode`).
- The preview is a **read-only second text view** with its own buffer, rebuilt from the markdown (120 ms
  debounce while typing, scroll position kept). It renders: headings, bold/italic/strike, `<mark>` highlights,
  inline code (with a **colour swatch** when the code is a CSS colour), links (click opens the URL), nested
  bullet/numbered lists, **task items with real checkboxes** (clicking one flips `[ ]`/`[x]` in the note),
  quotes, **GitHub alerts** (`> [!NOTE|TIP|IMPORTANT|WARNING|CAUTION]` as tinted blocks), tables (monospace,
  aligned per column alignment), fenced code with syntax colours, horizontal rules, `[[note links]]` (click
  follows). Images are shown as a link-styled `▣ alt` only.
- The old "hide markup while editing" toggle (live conceal, section 5.4) is now the eye-off button / Ctrl+Shift+E.

### 14.2 Editor chrome
- **Line numbers** (⋮ menu, persisted): a gutter drawn per logical line; the cursor line is brighter.
- **Distraction free** (Ctrl+Shift+D): hides the sidebar.
- **Back / forward** through recently viewed notes (buttons beside the title, Alt+Left / Alt+Right). History is
  a list of note IDs (max 100); deleted notes are skipped; new visits truncate the forward part.

### 14.3 Writing helpers
- **Slash commands**: `/` as the first thing on a line opens a filterable menu (headings, lists, task list,
  quote, code block, divider, table, image, note link, five alerts). Up/Down move, Enter/Tab insert, Esc
  dismisses (not reopened for that trigger).
- **Emoji**: `:ro` (≥ 2 chars, after whitespace/line start) lists matching shortcodes; accepting inserts the
  character. Table lives in `src/emoji.rs`.
- **Floating toolbar** on text selection (350 ms debounce): bold, italic, strike, code, link, highlight (`<mark>`),
  heading, list, task list, quote.
- **GitHub alerts in the editor**: the block is coloured per kind.
- **Note links** `[[Title]]`: typing `[[` opens a note picker (plus "Create “…”"); links are styled (brackets
  dimmed/hidden like other markup); **Ctrl+click** follows (ignores links inside inline code); following a
  title that doesn't exist **creates** the note in the current workspace. A **"Linked from"** bar under the
  editor lists notes that link to the current one (matched by title).

### 14.4 Command palette (Ctrl+K)
Fuzzy search (subsequence, with bonuses for consecutive letters, word starts and a contiguous substring) over
commands, workspaces, the current note's headings (jump to line) and all notes. Empty query lists commands first.
Up/Down move, Enter runs, Esc closes.

### 14.5 New files / modules
`chrome.rs` (view modes, gutter, history, backlinks, note opening) · `preview.rs` (renderer) ·
`complete.rs` (slash/emoji/note-link popup + selection toolbar) · `emoji.rs` · `palette.rs`.
Settings (`settings.tsv`: `view_mode`, `conceal`, `line_numbers`) are stored next to the notes.

### 14.6 New shortcuts
Ctrl+K palette · Ctrl+E preview · Ctrl+P split · Ctrl+Shift+E hide markup · Ctrl+Shift+D distraction free ·
Alt+Left/Right back/forward · Ctrl+click follow `[[link]]` · `/` slash menu · `:` emoji · `[[` note picker.

### 14.7 Not done (Inkdrop ideas left out)
Tags and note status, pinned notes, trash view, revision history, templates, search qualifiers, export,
math/Mermaid, nested notebooks, images inside the preview, multiple cursors.

### 14.8 Three-pane layout (supersedes parts of sections 3 and 6.2)
- **Navigation pane** (left, 228 px): "All notes" row, then a "Workspaces" section with a `+` and (when one is
  selected) a pencil button. Each row = icon (workspace colour) + name + **note count**; the selected row is a
  tonal pill. This replaces the horizontal chip bar.
- **Note list pane** (middle card, 332 px): title = current workspace name (or "All notes"), `N notes`, a round
  accent **new-note button** (replaces the FAB), a "Filter" field, then the list. **No date group headers**;
  each row shows: title (up to 2 lines), a meta line, one-line snippet.
  - Meta line: **relative time** in the accent colour (`just now`, `5 minutes ago`, `2 hours ago`, `3 days ago`,
    `1 week ago`, then a date), a **task progress** bar with `done of total` when the note has task items
    (outside code fences), and — in the All view — a small **workspace tag** pill in the workspace colour.
- **Editor card** (right): toolbar `back · forward · distraction-free ··· [edit|split|preview] ··· Aa · ⋮ ·
  trash · window controls`, then a **metadata row** with the workspace pill (icon + name + chevron, tinted with the
  workspace colour; click to move the note) and the full date. Hide-markup toggle lives in the ⋮ menu.
- Lightness steps left to right: window background < list card < editor card.
- Note ids are timestamps made unique (never reuse an existing file name).

### 14.9 Flatter, Inkdrop-like finish (supersedes the card look in 14.8)
- The three panes are **flat, edge-to-edge columns** (no gaps, no inner rounded corners): window bg < list < editor,
  separated by hairlines; list rows are full-width with a 1px separator and a flat tinted selected row.
- List header is centred: `[workspace-list toggle] [title + count] [new note]`.
- Editor header: the **note title** as its own large label, then the workspace pill + date; the first line in the
  text is only mildly emphasised. Headings are coloured with the accent colour.
- **Line numbers are on by default**; the line under the cursor gets a subtle band (`curline` tag, lowest priority).

---

## 15. Settings window (Ctrl+, by default)

`adw::PreferencesDialog` with four pages (`settings_ui.rs`). Everything applies live and is persisted in
`settings.tsv` (and `themes.tsv`).

- **Appearance**: "System" (follow the GTK theme) plus built-in themes (Material Dark/Light, Midnight, Nord,
  Catppuccin Mocha, Gruvbox Dark, Solarized Light, Paper) and **custom themes** (new / edit / delete). A theme is
  `{name, dark, window_bg, window_fg, view_bg, accent, destructive}`; it is applied by redefining libadwaita's
  named colours in a provider above everything else (every other colour in the app derives from those) and by
  forcing the toolkit's dark/light mode. The editor shows a live preview and reverts on cancel.
- **Editor**: spell checking (switch + one switch per installed Hunspell dictionary, several at once), Vim
  keybindings, line numbers, hide-markup-while-editing (these last two moved here from the ⋮ menu).
- **Interface**: switches to show/hide the workspace list, note list, back/forward, distraction-free button,
  mode switch, formatting button, ⋮ menu, delete button, note title, workspace/date row, backlinks bar, filter
  field and new-note button (keys `ui.<name>`).
- **Keys**: every window action has a configurable accelerator (`key.<action>` in `settings.tsv`, empty = unbound).
  Click Change then press the combination; Backspace unbinds, Escape cancels; at least one of Ctrl/Alt/Super (or
  an F-key) is required and duplicates are rejected. Per-row reset and "Reset all". Palette and menu hints show the
  current bindings.

### 15.1 Spell checking
Pure-Rust Hunspell (`spellbook`). Dictionaries are found in `hunspell`/`myspell` under `XDG_DATA_DIRS`, `/usr/share`,
`/run/current-system/sw/share` and `~/.local/share` (the flake bundles en_US, it_IT, es_ES, de_DE, pt_BR, nl_NL).
After every restyle, words are checked (per-word cache) and misspelled ones get an error underline. Skipped: fenced
and inline code, URLs, paths, e-mail addresses, words with digits/underscores, words under 3 letters and the word
being typed. Right-click a misspelled word: up to 6 suggestions, "Add to dictionary" (`spell-personal.txt`), "Ignore".

### 15.2 Vim mode (`vim.rs`)
Normal / insert / visual / visual-line with a mode badge in the metadata row and a block cursor outside insert mode.
Motions `h j k l w W b B e E 0 ^ $ gg G { } f t F T` with counts; operators `d c y` (doubled `dd cc yy`, `cw` = `ce`,
`iw`/`aw`); `x X s D C S Y p P u Ctrl+r J r ~ o O i a I A v V`. Not supported: macros, named registers, `/` search,
ex commands, `.` repeat. Tested with 35 key-sequence cases.
Arrow keys, Home and End act as `h j k l 0 $` in normal and visual modes (left to the toolkit they collapse the visual
selection). Enter on a task line (`- [ ]`, `1. [x]`) in normal mode toggles it; elsewhere it is `j`. The badge colour
follows the mode (accent / green / amber / pink for normal / insert / visual / V-LINE).

### 15.3 Resizable columns
The three columns are two nested `GtkPaned`s: `[ workspace list | note list ] | editor` with a 4 px handle that
tints with the accent on hover. Minimum widths: 170 / 250 / 380 px; the editor takes any extra window width.
Positions are saved (debounced) as `pane.nav` and `pane.sidebar` in `settings.tsv` (defaults 228 and 560).

---

## 16. Name

The app is called **Scribere** (Latin, "to write"). App id `dev.scribere.Scribere`, binary `scribere`, data in
`~/.local/share/scribere/`.

### 15.4 Relative line numbers
Settings > Editor > Display: "Relative line numbers" (needs line numbers on; key `relative_numbers`). Every line shows its
distance from the cursor line, and the cursor line keeps its real number (Vim's hybrid `number` + `relativenumber`).

### 15.5 Vim search
In normal mode `/` (forward) and `?` (backward) open a search bar under the editor: the view jumps to the first match
**while you type** and a `current/total` counter is shown. Enter keeps the position and remembers the search, Escape
returns to where it started; an empty Enter repeats the previous search. All matches are highlighted (accent tint)
until Escape is pressed in normal mode. `n` / `N` repeat in the same / opposite direction (with counts, wrapping around);
`*` / `#` search the word under the cursor as a whole word. Matching is literal text, case-insensitive unless the
pattern contains an uppercase letter (smartcase). `n`/`N` work as motions, so `dn` deletes up to the next match.

### 15.6 Crash and alignment lessons (checkboxes)
- **Never ask the text view for layout positions, or touch tags, from a signal GTK emits during its own layout pass**
  (scroll-adjustment `changed` / `value-changed`, size allocation). It aborts with
  `gtk_text_view_validate_onscreen: assertion failed` or corrupts memory (segfault after a few checkbox clicks).
  Schedule the work with a short main-loop timeout and repeat until two passes in a row move nothing
  (`settle`/`settle_step`); the layout is validated lazily so positions settle over several frames.
- **Text iterators are invalid after any buffer change, tag changes included.** After a `delete`, re-create the iterator
  from an offset before the `insert`. Multi-step edits go through `replace_range`: `suppress` blocks restyles in between,
  and the restyle/save bookkeeping runs once, from an idle callback.
- **`GtkWidget::measure` includes the widget's margins**; if positions are applied as margins, subtract them when measuring
  or the box drifts further every pass.
- **Hanging indent for task lines**: a tag with `left-margin = line_x` and `indent = line_x - text_x` (first line at
  `left-margin`, wrapped lines at `left-margin - indent`), both measured from the layout, applied per task line.
- `MALLOC_CHECK_` / `free(): invalid pointer` lines at exit can come from other processes in a `dbus-run-session`; use
  `gdb -batch -ex run -ex bt` and the real exit status instead.
