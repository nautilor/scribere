# Scribere

*Scribere* is Latin for "to write". It is a markdown note-taking app for the Linux desktop, built with
Rust, GTK4 and libadwaita, with a Material 3 Expressive look: pill-shaped controls, tonal colours and
springy motion.

Notes are plain `.md` files, so they are yours: no database, no lock-in, easy to back up or sync.

> Repository: <https://github.com/nautilor/scribere>

## Features

**Writing**
- Markdown is styled **while you type**: headings, bold, italic, strikethrough, inline code, quotes, links, lists,
  task lists, tables, fenced code blocks with **syntax highlighting**.
- **Live preview**: hide the markup everywhere except on the line you are editing, and get real **clickable
  checkboxes** for task lists.
- **View modes**: edit, side by side, or preview only, with a rendered preview (tables, GitHub alerts such as
  `> [!NOTE]`, colour swatches for `` `#ff8800` ``, `<mark>` highlights).
- **Images**: `![alt](path)` shows the picture under the line (absolute, `~/`, or relative to the notes folder);
  drag image files onto the editor to copy them into `images/` and link them.
- **Tables** render as real grids in the preview, and `$LaTeX$` / `$$LaTeX$$` math is rendered as Unicode
  (Greek, operators, super/subscripts, `\frac`, `\sqrt`).
- **Tags**: the `# tags` button adds tags to a note; type `#tag` in the note search to filter.
- **Slash commands**: type `/` on an empty line for headings, lists, tasks, code blocks, tables, alerts and more.
- **Floating toolbar** when you select text, `Aa` formatting menu, list continuation on Enter.
- **Emoji**: type `:rocket` and pick from the list.
- **Note links**: `[[Another note]]` with a picker, Ctrl+click to follow (missing notes are created), and a
  "Linked from" bar showing backlinks.
- Line numbers (optionally **relative**), distraction-free mode, back/forward through recently visited notes.

**Organising**
- **Workspaces** with your own colours and icons (work, personal, ...), shown in a navigation column with counts.
- **Folders and subfolders** inside each workspace, shown as a tree in the note list; drag notes and folders to reorganize, right-click a folder to add, rename or delete.
- Note list with relative time, task progress (`2 of 5`), workspace tags, instant filtering of the full text.
- **Command palette** (Ctrl+K): fuzzy search over commands, workspaces, notes and the headings of the open note.
- Three **resizable columns** (workspaces | notes | editor); widths are remembered.

**Settings** (Ctrl+,)
- **Themes**: follow your GTK theme, pick one of eight built-in themes (Material, Midnight, Nord, Catppuccin,
  Gruvbox, Solarized, Paper) or **create your own** with a live preview.
- **Spell checking** with Hunspell dictionaries, several languages at once, suggestions on right-click.
- **Vim motions**: normal / insert / visual modes, counts, `d` `c` `y` with motions, text objects `iw` / `aw`, and
  `/` `?` `n` `N` `*` `#` to search inside the note (incremental, with highlighting).
- **Customisable keybindings** for every action.
- **Show or hide** almost any part of the UI for a cleaner look.
- Themes also follow edits to `~/.config/gtk-4.0/gtk.css` live, without a restart.

## Keyboard shortcuts

These are the defaults; all of them can be changed in **Settings > Keys**.

| Shortcut | Action |
| --- | --- |
| `Ctrl+N` | New note |
| `Ctrl+F` | Search notes |
| `Ctrl+Up` / `Ctrl+Down` | Move selected lines up / down |
| `Ctrl+K` | Command palette |
| `Ctrl+,` | Settings |
| `Ctrl+B` / `Ctrl+I` | Bold / italic |
| `Ctrl+E` | Preview mode |
| `Ctrl+P` | Side by side mode |
| `Ctrl+Shift+E` | Hide markup while editing |
| `Ctrl+Shift+D` | Distraction free |
| `Alt+Left` / `Alt+Right` | Back / forward |

Also: `/` slash menu, `:` emoji, `[[` note picker, `Ctrl+click` on a `[[link]]` to follow it.

## Install

### NixOS / Nix (recommended)

The repository is a flake. It builds the app with its icon, desktop entry and spell-check dictionaries
(en_US, it_IT, es_ES, de_DE, pt_BR, nl_NL).

**Try it without installing**

```sh
nix run github:nautilor/scribere
```

**Install into your profile**

```sh
nix profile install github:nautilor/scribere
```

**NixOS (flake-based configuration)**

```nix
# flake.nix
{
  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    scribere.url = "github:nautilor/scribere";
    scribere.inputs.nixpkgs.follows = "nixpkgs";
  };

  outputs = { nixpkgs, scribere, ... }: {
    nixosConfigurations.myhost = nixpkgs.lib.nixosSystem {
      system = "x86_64-linux";
      modules = [
        ({ pkgs, ... }: {
          environment.systemPackages = [
            scribere.packages.${pkgs.stdenv.hostPlatform.system}.default
          ];
        })
      ];
    };
  };
}
```

**Home Manager**

```nix
home.packages = [
  inputs.scribere.packages.${pkgs.stdenv.hostPlatform.system}.default
];
```

**As an overlay** (gives you `pkgs.scribere`)

```nix
nixpkgs.overlays = [ inputs.scribere.overlays.default ];
environment.systemPackages = [ pkgs.scribere ];
```

To bundle more spell-check languages, add them to the `dicts` list at the top of `flake.nix`
(any `pkgs.hunspellDicts.<name>`).

### Other Linux distributions (build from source)

**Requirements**
- Rust 1.82 or newer (`rustup` or your distribution's package)
- GTK 4.12+ and libadwaita 1.5+ (with development headers) and `pkg-config`
- Optional: Hunspell dictionaries for spell checking
- Optional: [JetBrainsMono Nerd Font](https://www.nerdfonts.com/) for the intended look and icons. Without it the
  app falls back to your system font and standard icons.

| Distribution | Packages |
| --- | --- |
| Debian / Ubuntu | `sudo apt install build-essential pkg-config libgtk-4-dev libadwaita-1-dev hunspell-en-us hunspell-it` |
| Fedora | `sudo dnf install gcc pkgconf-pkg-config gtk4-devel libadwaita-devel hunspell-en hunspell-it` |
| Arch | `sudo pacman -S base-devel gtk4 libadwaita hunspell-en_us hunspell-it` |
| openSUSE | `sudo zypper install gcc pkgconf-pkg-config gtk4-devel libadwaita-devel hunspell-tools myspell-en_US myspell-it_IT` |

Swap the dictionary packages for the languages you want. Dictionaries are picked up from the standard
`hunspell` / `myspell` data directories.

**Build and install for your user**

```sh
git clone https://github.com/nautilor/scribere
cd scribere
cargo build --release

install -Dm755 target/release/scribere              ~/.local/bin/scribere
install -Dm644 data/dev.scribere.Scribere.desktop   ~/.local/share/applications/dev.scribere.Scribere.desktop
install -Dm644 data/icons/hicolor/scalable/apps/dev.scribere.Scribere.svg \
               ~/.local/share/icons/hicolor/scalable/apps/dev.scribere.Scribere.svg
```

Make sure `~/.local/bin` is in your `PATH`, then start it from your launcher or with `scribere`.
For a system-wide install, use `/usr/local/bin` and `/usr/local/share` instead (with `sudo`).

**Uninstall**

```sh
rm ~/.local/bin/scribere \
   ~/.local/share/applications/dev.scribere.Scribere.desktop \
   ~/.local/share/icons/hicolor/scalable/apps/dev.scribere.Scribere.svg
```

## Your data

Everything lives in `~/.local/share/scribere/` (or `$XDG_DATA_HOME/scribere/`):

| File | Content |
| --- | --- |
| `note-*.md` | one markdown file per note |
| `workspaces.tsv`, `assignments.tsv` | workspaces and which note belongs to which |
| `folders.tsv`, `placements.tsv` | folder tree per workspace and which note sits in which folder |
| `themes.tsv` | your custom themes |
| `settings.tsv` | settings, keybindings, pane widths |
| `spell-personal.txt` | words you added to the dictionary |

Back them up or sync them with any tool you like. Deleting a note moves its file to the trash.

If you used an earlier build called *Expressive Notes*, the old `expressive-notes` folder is renamed to
`scribere` automatically on first start.

## Development

```sh
git clone https://github.com/nautilor/scribere
cd scribere
nix develop          # Rust toolchain, GTK4, libadwaita, dictionaries
cargo run
cargo test
```

Without Nix, install the build requirements above and run `cargo run`.

Flakes only see files tracked by git, so run `git add -N <new file>` after creating one.

Where things live:

| Path | What |
| --- | --- |
| `src/main.rs` | window, state, note list, autosave |
| `src/markdown.rs`, `src/preview.rs` | live styling and the rendered preview |
| `src/chrome.rs`, `src/complete.rs`, `src/palette.rs` | view modes, popups, command palette |
| `src/workspaces.rs`, `src/store.rs` | workspaces and file storage |
| `src/settings_ui.rs`, `src/themes.rs`, `src/keys.rs` | settings window, themes, keybindings |
| `src/spell.rs`, `src/vim.rs` | spell checking and Vim mode |
| `SPEC.md` | a detailed description of every feature, useful for porting or re-implementing the app |

## Troubleshooting

- **Icons look wrong or are missing**: some icon themes lack a few symbolic icons. Install the
  Nerd Font above (the app uses its glyphs) or switch to a more complete icon theme such as Adwaita.
- **No spell-check languages listed**: no Hunspell dictionaries were found. Install some (see the table above)
  and restart the app.
- **Colours don't match my desktop**: Settings > Appearance > *System* follows your GTK theme; pick another theme
  there to override it.

## License

No license file has been added yet.
