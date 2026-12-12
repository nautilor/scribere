# Product

<!-- impeccable:product-schema 1 -->

## Platform

Native Linux desktop app (GTK4 / libadwaita, Rust). Not web, not mobile.

## Users
Broader audience than Linux power users: anyone who wants to keep notes on a Linux desktop. Confirmed as broader; exact segments undecided. Repo evidence also shows vim-motion users and people who value owning plain files.

## Product Purpose
Markdown note-taking app. Notes are plain `.md` files in a folder (no database, no lock-in, easy to back up or sync). Success: writing and organising notes feels easy.

## Positioning
Ease of use (user-confirmed). Supporting facts from repo: markdown styled while typing, live preview, slash commands, command palette, workspaces, native GTK4 app following the system theme.

## Operating Context
Desktop window with three resizable columns (workspaces | notes | editor), command palette (Ctrl+K), settings (Ctrl+,), customisable keybindings, optional vim motions, spell checking, themes (system plus eight built-in plus custom).

## Capabilities and Constraints
- Plain `.md` files only; no proprietary storage.
- Stack: Rust, gtk4 0.10, libadwaita 0.8, pulldown-cmark, syntect, spellbook.
- Nix flake and desktop entry (`dev.scribere.Scribere`) present.
- Repository: github.com/nautilor/scribere.
- Undecided: target audience segments beyond "broader".

## Brand Commitments
Name: Scribere (Latin, "to write"). README states a Material 3 Expressive look: pill-shaped controls, tonal colours, springy motion. Recorded as an existing commitment, not expanded.

## Evidence on Hand
README.md and SPEC.md in repo; app icon at `data/icons/hicolor/scalable/apps/dev.scribere.Scribere.svg`. No testimonials, usage data or screenshots confirmed; do not fabricate.

## Product Principles
- Your notes are your files: plain markdown, no lock-in.
- Ease of use first; power features (vim, keybindings, palette) stay optional.
- Feel native to the Linux desktop and follow the user's theme.
- Show every part of the UI only if it earns its place; most parts can be hidden.
