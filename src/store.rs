//! Notes are plain `.md` files in `$XDG_DATA_HOME/scribere`.

use gtk::{gio::prelude::FileExt, glib};
use std::{
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub snippet: String,
    pub text: String,
    pub modified: i64,
    pub workspace: Option<String>,
    /// folder inside the workspace (always one of that workspace's folders)
    pub folder: Option<String>,
    pub tags: Vec<String>,
    pub pinned: bool,
}

/// Pinned notes first, then newest first.
pub fn sort_notes(notes: &mut [Note]) {
    notes.sort_by(|a, b| b.pinned.cmp(&a.pinned).then(b.modified.cmp(&a.modified)));
}

pub fn dir() -> PathBuf {
    let base = glib::user_data_dir();
    let d = base.join("scribere");
    // the app used to be called "Expressive Notes": carry the notes over
    let old = base.join("expressive-notes");
    if !d.exists() && old.exists() {
        let _ = fs::rename(&old, &d);
    }
    let _ = fs::create_dir_all(&d);
    d
}

pub fn path_of(id: &str) -> PathBuf {
    dir().join(format!("{id}.md"))
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn derive(text: &str) -> (String, String) {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    // show plain text in the sidebar: drop block markers and emphasis marks
    let clean = |l: &str| {
        let mut t = l.trim_start_matches('#').trim();
        for p in ["- [ ] ", "- [x] ", "- [X] ", "- ", "* ", "+ ", "> "] {
            if let Some(r) = t.strip_prefix(p) {
                t = r.trim_start();
                break;
            }
            if t == p.trim_end() {
                t = ""; // a bare marker with nothing after it
                break;
            }
        }
        t.replace("**", "").replace("~~", "").replace('`', "")
    };
    let title = lines
        .next()
        .map(clean)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "New note".into());
    let snippet = lines
        .next()
        .map(clean)
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "No additional text".into());
    (title, snippet)
}

impl Note {
    fn build(id: String, text: String, modified: i64) -> Note {
        let (title, snippet) = derive(&text);
        Note { id, title, snippet, text, modified, workspace: None, folder: None, tags: Vec::new(), pinned: false }
    }

    pub fn set_text(&mut self, text: String) {
        let (title, snippet) = derive(&text);
        self.title = title;
        self.snippet = snippet;
        self.text = text;
    }

    pub fn save(&mut self) {
        self.modified = now();
        let _ = fs::write(path_of(&self.id), &self.text);
    }
}

pub fn load_all() -> Vec<Note> {
    let mut notes: Vec<Note> = fs::read_dir(dir())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "md" {
                return None;
            }
            let id = p.file_stem()?.to_string_lossy().into_owned();
            let text = fs::read_to_string(&p).ok()?;
            let modified = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            Some(Note::build(id, text, modified))
        })
        .collect();
    let assigned = load_assignments();
    let tags = load_tags();
    let pinned = load_pinned();
    let placed = load_placements();
    for n in notes.iter_mut() {
        n.folder = placed.get(&n.id).cloned();
        n.pinned = pinned.contains(&n.id);
        n.workspace = assigned.get(&n.id).cloned();
        n.tags = tags.get(&n.id).cloned().unwrap_or_default();
    }
    // Seed the welcome note on the very first run only; once the marker exists,
    // an empty folder means the user deleted everything on purpose.
    let marker = dir().join(".initialized");
    if !marker.exists() {
        if notes.is_empty() {
            notes.push(create_with(WELCOME));
        }
        let _ = fs::write(marker, "");
    }
    sort_notes(&mut notes);
    notes
}

fn create_with(text: &str) -> Note {
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    // ids are timestamps; never reuse one that already has a file
    let mut ms = ms;
    while path_of(&format!("note-{ms}")).exists() {
        ms += 1;
    }
    let mut n = Note::build(format!("note-{ms}"), text.to_string(), now());
    n.save();
    n
}

pub fn create() -> Note {
    create_with("")
}

/// A new note holding a copy of `text`.
pub fn duplicate(text: &str) -> Note {
    create_with(text)
}

/// Move to trash when possible, otherwise delete.
pub fn remove(id: &str) {
    let p = path_of(id);
    let f = gtk::gio::File::for_path(&p);
    if f.trash(gtk::gio::Cancellable::NONE).is_err() {
        let _ = fs::remove_file(p);
    }
}

const WELCOME: &str = "# Welcome to Scribere

Write in **Markdown** and watch it style itself as you type.

## Try it
- **Bold**, *italic*, ~~strikethrough~~ and `inline code`
- [x] Checklists work
- [ ] Press Enter to continue a list

> Quotes stay calm and readable.

```sh
echo \"fenced code blocks look like this\"
```

Use the **Aa** button to format and **Ctrl+N** for a new note.
Press **Ctrl+K** for every command, or **Ctrl+F** to jump to a note.
";

// ---------- workspaces ----------

#[derive(Clone, Debug)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    pub color: String,
    pub icon: String,
}

fn clean(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

pub fn new_workspace_id() -> String {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    format!("w{ms}")
}

/// `workspaces.tsv`: one `id<TAB>name<TAB>color<TAB>icon` line per workspace.
pub fn load_workspaces() -> Vec<Workspace> {
    let text = fs::read_to_string(dir().join("workspaces.tsv")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Workspace {
                id: f.next()?.to_string(),
                name: f.next()?.to_string(),
                color: f.next()?.to_string(),
                icon: f.next()?.to_string(),
            })
        })
        .collect()
}

pub fn save_workspaces(list: &[Workspace]) {
    let text: String = list
        .iter()
        .map(|w| format!("{}\t{}\t{}\t{}\n", w.id, clean(&w.name), w.color, w.icon))
        .collect();
    let _ = fs::write(dir().join("workspaces.tsv"), text);
}

/// `assignments.tsv`: `note-id<TAB>workspace-id`, only for notes inside a workspace.
fn load_assignments() -> std::collections::HashMap<String, String> {
    let text = fs::read_to_string(dir().join("assignments.tsv")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let (n, w) = l.split_once('\t')?;
            Some((n.to_string(), w.to_string()))
        })
        .collect()
}

pub fn save_assignments(notes: &[Note]) {
    let text: String = notes
        .iter()
        .filter_map(|n| Some(format!("{}\t{}\n", n.id, n.workspace.as_ref()?)))
        .collect();
    let _ = fs::write(dir().join("assignments.tsv"), text);
    save_tags(notes);
    let pins: String = notes.iter().filter(|n| n.pinned).map(|n| format!("{}\n", n.id)).collect();
    let _ = fs::write(dir().join("pinned.tsv"), pins);
    let placed: String = notes.iter().filter_map(|n| Some(format!("{}\t{}\n", n.id, n.folder.as_ref()?))).collect();
    let _ = fs::write(dir().join("placements.tsv"), placed);
}

// ---------- folders ----------

/// A folder inside a workspace. Folders nest through `parent`; notes stay flat files on disk.
#[derive(Clone, Debug)]
pub struct Folder {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    pub workspace: String,
}

pub fn new_folder_id(existing: &[Folder]) -> String {
    let mut ms = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    while existing.iter().any(|f| f.id == format!("f{ms}")) {
        ms += 1;
    }
    format!("f{ms}")
}

/// `folders.tsv`: `id<TAB>name<TAB>parent-id (or empty)<TAB>workspace-id`.
pub fn load_folders() -> Vec<Folder> {
    let text = fs::read_to_string(dir().join("folders.tsv")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            Some(Folder {
                id: f.next()?.to_string(),
                name: f.next()?.to_string(),
                parent: f.next().filter(|p| !p.is_empty()).map(String::from),
                workspace: f.next()?.to_string(),
            })
        })
        .collect()
}

pub fn save_folders(list: &[Folder]) {
    let text: String = list
        .iter()
        .map(|f| format!("{}\t{}\t{}\t{}\n", f.id, clean(&f.name), f.parent.as_deref().unwrap_or(""), f.workspace))
        .collect();
    let _ = fs::write(dir().join("folders.tsv"), text);
}

/// `placements.tsv`: `note-id<TAB>folder-id`, only for notes inside a folder.
fn load_placements() -> std::collections::HashMap<String, String> {
    let text = fs::read_to_string(dir().join("placements.tsv")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let (n, f) = l.split_once('\t')?;
            Some((n.to_string(), f.to_string()))
        })
        .collect()
}

/// `pinned.tsv`: one note id per line.
fn load_pinned() -> std::collections::HashSet<String> {
    fs::read_to_string(dir().join("pinned.tsv")).unwrap_or_default().lines().map(String::from).collect()
}

/// Tags are lowercase, without spaces or commas.
pub fn clean_tag(raw: &str) -> String {
    raw.trim().trim_start_matches('#').to_lowercase().split_whitespace().collect::<Vec<_>>().join("-").replace(',', "")
}

/// `tags.tsv`: `note-id<TAB>tag,tag`, only for notes that have tags.
fn load_tags() -> std::collections::HashMap<String, Vec<String>> {
    let text = fs::read_to_string(dir().join("tags.tsv")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let (n, t) = l.split_once('\t')?;
            Some((n.to_string(), t.split(',').map(clean_tag).filter(|t| !t.is_empty()).collect()))
        })
        .collect()
}

fn save_tags(notes: &[Note]) {
    let text: String = notes
        .iter()
        .filter(|n| !n.tags.is_empty())
        .map(|n| format!("{}\t{}\n", n.id, n.tags.join(",")))
        .collect();
    let _ = fs::write(dir().join("tags.tsv"), text);
}

// ---------- settings ----------

/// `settings.tsv`: `key<TAB>value` lines (view mode, toggles).
pub fn load_settings() -> std::collections::HashMap<String, String> {
    let text = fs::read_to_string(dir().join("settings.tsv")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('\t')?;
            Some((k.to_string(), v.to_string()))
        })
        .collect()
}

pub fn save_settings(pairs: &[(&str, String)]) {
    let mut all = load_settings();
    for (k, v) in pairs {
        all.insert(k.to_string(), v.clone());
    }
    let mut keys: Vec<_> = all.keys().cloned().collect();
    keys.sort();
    let text: String = keys.iter().map(|k| format!("{k}\t{}\n", all[k])).collect();
    let _ = fs::write(dir().join("settings.tsv"), text);
}

/// A tag's colour and scope. Tags without a definition are global and get a colour from their name.
#[derive(Clone, Debug)]
pub struct TagDef {
    pub name: String,
    pub color: String,
    /// `Some(workspace id)`: only offered for notes of that workspace
    pub workspace: Option<String>,
}

/// `tagdefs.tsv`: `name<TAB>#RRGGBB<TAB>workspace-id (or empty)`.
pub fn load_tag_defs() -> Vec<TagDef> {
    let text = fs::read_to_string(dir().join("tagdefs.tsv")).unwrap_or_default();
    text.lines()
        .filter_map(|l| {
            let mut p = l.split('\t');
            let name = clean_tag(p.next()?);
            let color = p.next()?.to_string();
            let workspace = p.next().filter(|w| !w.is_empty()).map(String::from);
            (!name.is_empty()).then_some(TagDef { name, color, workspace })
        })
        .collect()
}

pub fn save_tag_defs(defs: &[TagDef]) {
    let text: String = defs.iter().map(|d| format!("{}\t{}\t{}\n", d.name, d.color, d.workspace.as_deref().unwrap_or(""))).collect();
    let _ = fs::write(dir().join("tagdefs.tsv"), text);
}
