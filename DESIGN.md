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
  inner: "8px"
  sm: "14px"
  md: "22px"
  lg: "32px"
spacing:
  xs: "4px"
  sm: "8px"
  md: "16px"
  lg: "24px"
components:
  fab:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.on-primary}"
    rounded: "{rounded.lg}"
    height: "64px"
    padding: "0 24px"
  fab-hover:
    rounded: "{rounded.md}"
  tonal-circle:
    backgroundColor: "{colors.container-high}"
    textColor: "{colors.on-surface}"
    rounded: "18px"
    size: "36px"
  tonal-circle-checked:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.on-primary}"
    rounded: "{rounded.sm}"
  note-row-selected:
    backgroundColor: "{colors.secondary-container}"
    textColor: "{colors.on-surface}"
    rounded: "0"
    padding: "12px 20px"
  search:
    backgroundColor: "{colors.container-highest}"
    textColor: "{colors.on-surface}"
    rounded: "24px"
    height: "48px"
  editor-card:
    backgroundColor: "{colors.surface}"
    rounded: "0"
---

# Design System: Scribere

## Overview

**Creative North Star: "The Quiet Tonal Desk"**

Scribere is a calm desk of flat, same-material panes. Nothing casts a shadow; the navigation column, the note list, and the editor differ only in how light they are, and the panes meet edge to edge (an Inkdrop-like layout). Controls are generous pills and a little playful, but they move only when you touch them. At rest the app is still, so the note you are writing is the loudest thing on screen.

Every colour is derived from the user's GTK/libadwaita theme (or one of the built-in themes), so the app sits natively among the user's other apps and survives theme changes live. Material 3 Expressive supplies the shape language (pills, squircles, springy morphing); the system supplies the palette.

The system rejects Electron-style custom chrome, hard borders, drop shadows, and neon or gradient decoration.

**Key Characteristics:**
- Depth by lightness steps only: surface, container, high, highest; a single 6% hairline separates note rows.
- Flat, edge-to-edge panes (radius 0); controls use pill radii (8 / 14 / 22 / 32px, or full pill) and morph shape on hover and press.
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

An 8px grid. A navigation column (workspaces), a notes list, and the editor, edge to edge with no margins or radii on the panes, and resizable column widths that persist (4px drag handles, accent tint on hover). Hit targets are at least 32px; toolbar controls are 36px, form controls and chips 48px. Note rows have 12px 20px padding and no margin.

## Elevation & Depth

Flat with tonal layering, no shadows. Depth steps: window container, then editor surface, then high, then highest for interactive fills. Popovers use `popover_bg_color` (window bg mixed 8% toward foreground).

## Shapes

Panes are square (radius 0). Controls are pills or squircles: radius scale 8 / 14 / 22 / 32 (popovers 22), or a full half-height pill. Type sizes stay on 12 / 14 / 15 / 16 / 19 / 22. Segmented groups use asymmetric ends (24px outer, 8px inner). Shapes tighten on hover and press, and the pressed state scales to 0.96.

## Components

### FAB (New note)
Extended pill, accent fill, 64px tall, 32px radius, bold 14px label. Hover tightens to 22px with a slightly lighter fill; press tightens to 14px and scales to 0.96.

### Tonal Circle Buttons
36px round buttons (`mini` 32px; the distraction-free button is hidden by default, see Settings) on container-high, for toolbar actions (format, view mode, workspace, trash). Hover goes to the highest tone and a 10px radius; press 8px; checked uses the accent with a 10px radius. Delete shows a destructive pill asking for a second press.

### Note Row
Square, full-width, 12px 20px padding, separated by a 1px hairline (foreground alpha 0.06). Hover: foreground alpha 0.07. Selected: secondary container tint. Title 14px/700, time 12px/600 (accent text, on-container colour when selected), snippet 12px in Quiet Ink, optional task progress bar (6px, fully rounded).

### Search Field
Highest-tone fill, 24px radius, 48px tall, no border; a 2px accent outline appears on focus.

### Chips and Tags
Workspace chips and nav rows are full-height pills (44px nav rows, 22px radius); tag chips 12px radius, 12px/600 text on container-high; backlink chips 16px radius that tighten on hover.

### Popovers (completion, selection toolbar, menus)
Window-tinted surface, 22 to 28px radius with 6 to 8px padding; items 16px radius, 24px minimum height.

### Editor
Markdown is styled in place; markup dims to Outline and hides away from the cursor in live preview. Task markers become clickable checkboxes (14px, 5px radius). Inline code uses the tertiary container tint; images get 8px radius.

## Do's and Don'ts

### Do:
- **Do** derive every colour from the theme's named colours with `mix()` or `alpha()`.
- **Do** separate panes by lightness step; the only line allowed is the 6% hairline between note rows and the table cell borders in rendered markdown.
- **Do** use the springy ease `cubic-bezier(0.34, 1.56, 0.64, 1)` (300ms) for shape changes and `cubic-bezier(0.2, 0, 0, 1)` (200ms) for colour and opacity.
- **Do** keep hit targets at least 32px, mostly 48px, on the 8px grid.
- **Do** make hover tighten the radius, press tighten further and scale to 0.96.

### Don't:
- **Don't** add borders or box shadows for depth, or round the panes.
- **Don't** hard-code hex colours in component styles.
- **Don't** animate anything that the user did not touch.
- **Don't** add custom window chrome or decoration that fights the system look.
- **Don't** use the accent for anything but primary action, checked state, and focus.
