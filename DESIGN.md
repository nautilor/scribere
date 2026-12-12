---
name: Scribere
description: Markdown notes for the Linux desktop, in calm tonal surfaces that follow the system theme.
colors:
  primary: "#D0BCFF"
  on-primary: "#381E72"
  surface: "#1D1B20"
  container: "#141218"
  container-high: "#2B2930"
  container-highest: "#36343B"
  on-surface: "#E6E0E9"
  on-surface-variant: "#C9C4CE"
  secondary-container: "#38334A"
  destructive: "#F2B8B5"
typography:
  title:
    fontFamily: "JetBrainsMono Nerd Font Propo, sans-serif"
    fontSize: "19px"
    fontWeight: 800
  editor-title:
    fontFamily: "JetBrainsMono Nerd Font Propo, sans-serif"
    fontSize: "22px"
    fontWeight: 800
  body:
    fontFamily: "JetBrainsMono Nerd Font Propo, sans-serif"
    fontSize: "14px"
    fontWeight: 400
  editor:
    fontFamily: "JetBrainsMono Nerd Font Propo, sans-serif"
    fontSize: "16px"
    fontWeight: 400
  label:
    fontFamily: "JetBrainsMono Nerd Font Propo, sans-serif"
    fontSize: "12px"
    fontWeight: 600
rounded:
  xs: "2px"
  sm: "6px"
  md: "8px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "16px"
  lg: "24px"
components:
  fab:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.on-primary}"
    rounded: "{rounded.md}"
    size: "32px"
  tonal-circle:
    backgroundColor: "{colors.container-high}"
    textColor: "{colors.on-surface}"
    rounded: "{rounded.md}"
    size: "32px"
  tonal-circle-checked:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.on-primary}"
    rounded: "{rounded.md}"
  note-row-selected:
    backgroundColor: "{colors.secondary-container}"
    textColor: "{colors.on-surface}"
    rounded: "0"
    padding: "8px 12px"
  search:
    backgroundColor: "{colors.container-highest}"
    textColor: "{colors.on-surface}"
    rounded: "{rounded.md}"
    height: "32px"
  editor-card:
    backgroundColor: "{colors.surface}"
    rounded: "0"
---

# Design System: Scribere

## Overview

**Creative North Star: "The Quiet Tonal Desk"**

Scribere is a calm desk of flat, same-material panes. Nothing casts a shadow; the navigation column, the note list, and the editor differ only in how light they are, and the panes meet edge to edge (an Inkdrop-like layout). Controls are small, quiet rounded rectangles in the spirit of Obsidian: dense, scannable, and fast. Motion is brief and functional. At rest the app is still, so the note you are writing is the loudest thing on screen.

Every colour is derived from the user's GTK/libadwaita theme (or one of the built-in themes), so the app sits natively among the user's other apps and survives theme changes live. The density and restraint come from Obsidian-style desktop tools; the system supplies the palette.

The system rejects Electron-style custom chrome, hard borders, drop shadows, and neon or gradient decoration.

**Key Characteristics:**
- Depth by lightness steps only: surface, container, high, highest; a single 6% hairline separates note rows.
- Dense desktop density: 32px controls, 8px 12px list rows, 12px section labels.
- Flat, edge-to-edge panes (radius 0); controls use small radii (6 / 8px, 2px inside segmented groups).
- One proportional font (JetBrainsMono Nerd Font Propo) for text and icons.
- Colours always derived from the active theme, never hard-coded in components.
- Motion only in response to interaction.

## Colors

A theme-relative tonal palette: one accent, one destructive colour, and neutrals mixed from the window foreground and background. The hex values in the frontmatter are the Material Dark preset, shown as a reference instance; the real values are formulas over the active theme.

### Primary
- **Accent Lilac** (#D0BCFF in Material Dark; theme `accent_bg_color`): the extended FAB, checked toggles, focused search outline, task progress fill, syntax keywords.

### Neutral
- **Window Dusk** (#141218; theme `window_bg_color`): the window and sidebar background, the `container` tone.
- **Editor Surface** (#1D1B20; `view_bg` mixed 5% toward foreground): the editor card.
- **Raised Dusk / High** (window bg mixed 8% toward foreground): tonal buttons, tag chips, current-line highlight (9%).
- **Raised Dusk / Highest** (13%): search field, pressed or hovered tonal buttons.
- **Quiet Ink** (foreground mixed 20% toward background): secondary text, counts, snippets.
- **Selected Tint** (window bg mixed 28% toward accent): the selected note row.
- **Outline** (foreground mixed 55% toward background): dimmed markup characters.

### Semantic
- **Destructive** (`destructive_bg_color`): delete confirmation tint (alpha 0.25 to 0.3).
- **Alert tones**: note / tip / important / warning / caution mix blue_3 / green_3 / purple_3 / orange_3 / red_3 into foreground (60%) and background (20%).
- **Syntax**: comment (fg 45% toward bg), string (green 55%), number (orange 60%), function (blue 55%), type (purple 55%).

### Named Rules
**The Theme-Relative Rule.** Never write a literal colour in component styles; derive it with `mix()` or `alpha()` from the theme's named colours.
**The One Accent Rule.** The accent marks only the primary action, the checked state, and focus. Everything else is tonal.

## Typography

**Fonts:** UI chrome uses the system UI font, so the app matches the desktop. The editor and rendered preview use JetBrainsMono Nerd Font Propo (monospace fallback), and the same font supplies Material Design Icons (glyphs at 18px); a symbolic-icon fallback applies when it is missing.

### Hierarchy
- **Title** (800, 19px): sidebar title.
- **Editor title** (800, 22px): note title above the text.
- **Group header** (800, 15px): note list groups.
- **Body / UI** (400 to 700, 14px): rows, buttons, search.
- **Editor** (400, 16px): note text; math labels 16px italic, display math 20px.
- **Label** (500 to 700, 12px): counts, dates, snippets, section labels, chips (11px for tag chips).

Labels use sentence case. Weight carries hierarchy more than size.

## Layout

An 8px grid, dense. A navigation column (workspaces, then tags with counts), a notes list (pinned notes first under a "Pinned" header), and the editor, edge to edge with no margins or radii on the panes, and resizable column widths that persist (4px drag handles, accent tint on hover). Controls and nav rows are 32px; note rows have 8px 12px padding and no margin. Right-clicking a note opens a menu: pin, duplicate, move to a workspace, move to trash.

## Elevation & Depth

Flat with tonal layering, no shadows. Depth steps: window container, then editor surface, then high, then highest for interactive fills. Popovers use `popover_bg_color` (window bg mixed 8% toward foreground).

## Shapes

Panes are square (radius 0). Controls and chips use 6 to 8px radii (popovers 8px); segmented groups use 6px outer and 2px inner corners. Type sizes stay on 12 / 14 / 15 / 16 / 19 / 22. Segmented groups use asymmetric ends (24px outer, 8px inner). 

## Components

### FAB (New note)
32px accent button (the "new note" plus), 8px radius, bold 14px label. Hover lightens the fill slightly.

### Tonal Circle Buttons
Ghost buttons: 32px, transparent at rest with Quiet Ink icons; hover raises to container-high, checked (mode switch, toggles) to container-highest. Hidden by default, each switchable in Settings: back/forward, the Aa button, delete (it lives in the note right-click menu), distraction-free, the filter field (Ctrl+F or the tag list brings it up), the tags and workspace labels in note rows, the app name, the note count and the line numbers. The only filled accent button is "new note".

### Note Row
Square, full-width, 12px 20px padding, separated by a 1px hairline (foreground alpha 0.06). Hover: foreground alpha 0.07. Selected: secondary container tint. Title 14px/700, time 12px/600 (accent text, on-container colour when selected), snippet 12px in Quiet Ink, optional task progress bar (6px, fully rounded).

### Search Field
Highest-tone fill, 8px radius, 32px tall, no border; a 2px accent outline appears on focus.

### Chips and Tags
Nav rows (workspaces and tags) are 32px with an 8px radius. Workspace, tag and date labels in note rows and the editor header are plain coloured text with no chip background; hover shows a faint tint. Time stamps are Quiet Ink.

### Settings
An Obsidian-style dialog: a 220px category list on the left (tonal background, 32px rows, 6px radius, accent-tint selection) with a search field that filters every page, and a flat row list on the right. Rows are 40px minimum with a name and quiet description on the left, the control on the right, and a 1px hairline between rows; group titles are 12px/700 in Quiet Ink. No boxed cards.

### Popovers (completion, selection toolbar, menus)
Window-tinted surface, 22 to 28px radius with 6 to 8px padding; items 16px radius, 24px minimum height.

### Editor
Markdown is styled in place; markup dims to Outline and hides away from the cursor in live preview. Task markers become clickable checkboxes (14px, 5px radius). Inline code uses the tertiary container tint; images get 8px radius.

## Do's and Don'ts

### Do:
- **Do** derive every colour from the theme's named colours with `mix()` or `alpha()`.
- **Do** separate panes by lightness step; the only line allowed is the 6% hairline between note rows and the table cell borders in rendered markdown.
- **Do** keep transitions to 120ms with `cubic-bezier(0.2, 0, 0, 1)` for colour and opacity.
- **Do** keep hit targets at least 32px on the 8px grid.
- **Do** group note-list rows under quiet "Pinned" and "Notes" headers, and list tags with counts in the sidebar.

### Don't:
- **Don't** add borders or box shadows for depth, or round the panes.
- **Don't** hard-code hex colours in component styles.
- **Don't** animate anything that the user did not touch, or use springy or overshoot motion.
- **Don't** add custom window chrome or decoration that fights the system look.
- **Don't** use the accent for anything but primary action, checked state, and focus.
