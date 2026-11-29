//! Images referenced from notes with `![alt](path)`: path resolution, import (drag & drop)
//! and loading into widgets.

use crate::store;
use gtk::{gdk, glib, prelude::*};
use std::{fs, path::{Path, PathBuf}};

pub const MAX_W: i32 = 640;
pub const MAX_H: i32 = 420;

const EXTS: [&str; 8] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "avif"];

pub fn is_image(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| EXTS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Directory that holds images imported into notes.
pub fn dir() -> PathBuf {
    let d = store::dir().join("images");
    let _ = fs::create_dir_all(&d);
    d
}

/// Resolve the target of an image link to an existing local file: `~/x`, `file://x`,
/// absolute paths, or paths relative to the notes folder.
pub fn resolve(url: &str) -> Option<PathBuf> {
    let url = url.trim();
    let url = url.strip_prefix("file://").unwrap_or(url);
    // `%20` and friends
    let url = glib::uri_unescape_string(url, None::<&str>).map_or_else(|| url.to_string(), |s| s.to_string());
    let path = if let Some(rest) = url.strip_prefix("~/") {
        glib::home_dir().join(rest)
    } else if url == "~" {
        glib::home_dir()
    } else {
        PathBuf::from(&url)
    };
    let path = if path.is_absolute() { path } else { store::dir().join(path) };
    (path.is_file() && is_image(&path)).then_some(path)
}

/// Copy `src` into the images folder (unique name) and return the markdown for it.
pub fn import(src: &Path) -> Option<String> {
    let name = src.file_name()?.to_string_lossy().to_string();
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_string(), format!(".{e}")),
        None => (name.clone(), String::new()),
    };
    let dir = dir();
    let mut target = dir.join(&name);
    let mut n = 1;
    while target.exists() {
        n += 1;
        target = dir.join(format!("{stem}-{n}{ext}"));
    }
    fs::copy(src, &target).ok()?;
    let rel = target.file_name()?.to_string_lossy().to_string();
    // spaces would end the link target: keep it a valid markdown destination
    let encoded = glib::uri_escape_string(&rel, None::<&str>, true);
    Some(format!("![{stem}](images/{encoded})"))
}

/// A picture widget scaled down to fit `MAX_W` x `MAX_H` (never scaled up).
pub fn picture(path: &Path) -> Option<(gtk::Picture, i32, i32)> {
    let tex = gdk::Texture::from_filename(path).ok()?;
    let (w, h) = (tex.width().max(1), tex.height().max(1));
    let scale = (MAX_W as f64 / w as f64).min(MAX_H as f64 / h as f64).min(1.0);
    let (dw, dh) = (((w as f64 * scale) as i32).max(1), ((h as f64 * scale) as i32).max(1));
    let pic = gtk::Picture::for_paintable(&tex);
    pic.set_content_fit(gtk::ContentFit::Fill);
    pic.set_can_shrink(true);
    pic.set_size_request(dw, dh);
    pic.set_halign(gtk::Align::Start);
    pic.set_valign(gtk::Align::Start);
    pic.add_css_class("md-image");
    Some((pic, dw, dh))
}

/// Image files in the images folder, sorted by name.
pub fn list() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && is_image(p)).collect();
    v.sort_by_key(|p| p.file_name().map(|n| n.to_ascii_lowercase()));
    v
}

/// Does `text` link the file `name` from the images folder?
pub fn is_used_in(text: &str, name: &str) -> bool {
    let encoded = glib::uri_escape_string(name, None::<&str>, true).to_string();
    [name.to_string(), encoded].iter().any(|n| {
        let needle = format!("images/{n}");
        text.match_indices(&needle).any(|(i, _)| {
            // `a.png` must not match inside `a.png.bak` or `xa.png`
            !text[i + needle.len()..].chars().next().is_some_and(|c| c.is_alphanumeric() || "._-%".contains(c))
        })
    })
}

/// Move to trash when possible, otherwise delete.
pub fn trash(path: &Path) {
    use gtk::gio::prelude::FileExt;
    let f = gtk::gio::File::for_path(path);
    if f.trash(gtk::gio::Cancellable::NONE).is_err() {
        let _ = fs::remove_file(path);
    }
}

/// Save a picture dropped from another app (screenshot tool, browser) as a PNG and return its link.
pub fn import_texture(tex: &gdk::Texture) -> Option<String> {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let name = format!("image-{ms}.png");
    tex.save_to_png(dir().join(&name)).ok()?;
    Some(format!("![image](images/{name})"))
}

/// Save downloaded or dragged image bytes into the images folder and return the link. Keeps the
/// original bytes when the name already has an image extension, otherwise re-encodes as PNG.
pub fn import_bytes(bytes: &[u8], name_hint: &str) -> Option<String> {
    let tex = gdk::Texture::from_bytes(&glib::Bytes::from(bytes)).ok()?; // not an image: reject
    let hint = name_hint.rsplit('/').next().unwrap_or("").split(['?', '#']).next().unwrap_or("");
    let hint = glib::uri_unescape_string(hint, None::<&str>).map_or_else(|| hint.to_string(), |s| s.to_string());
    let clean: String = hint.chars().filter(|c| c.is_alphanumeric() || "._- ".contains(*c)).collect();
    let tmp_name = if is_image(Path::new(&clean)) && !clean.starts_with('.') {
        clean
    } else {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        format!("image-{ms}.png")
    };
    let tmp = dir().join(".incoming");
    if is_image(Path::new(&tmp_name)) && tmp_name.to_ascii_lowercase().ends_with(".png") && !hint_is_png(bytes) {
        tex.save_to_png(&tmp).ok()?;
    } else {
        fs::write(&tmp, bytes).ok()?;
    }
    let named = dir().join(".incoming-").with_file_name(&tmp_name);
    let _ = fs::remove_file(&named);
    fs::rename(&tmp, &named).ok()?;
    let link = import(&named);
    let _ = fs::remove_file(&named);
    link
}

fn hint_is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0x89, b'P', b'N', b'G'])
}

/// Download `url` (http, https, ...): through GIO when it can, with `curl` as a fallback.
pub async fn fetch(url: &str) -> Option<Vec<u8>> {
    use gtk::gio::prelude::FileExt;
    if let Ok((bytes, _)) = gtk::gio::File::for_uri(url).load_bytes_future().await {
        return Some(bytes.to_vec());
    }
    let url = url.to_string();
    gtk::gio::spawn_blocking(move || {
        std::process::Command::new("curl")
            .args(["-sSL", "-m", "30", "--max-filesize", "30000000", "--url", &url])
            .output()
            .ok()
            .filter(|o| o.status.success() && !o.stdout.is_empty())
            .map(|o| o.stdout)
    })
    .await
    .ok()
    .flatten()
}

/// Everything image-like in a drop, copied into the images folder: returns the markdown links.
/// Understands file lists (file managers), pictures (screenshot tools), and text holding file
/// paths or http(s) URLs (terminal file managers, browsers).
pub async fn links_from_drop(drop: &gdk::Drop) -> Vec<String> {
    let formats = drop.formats();
    if formats.contains_type(gdk::FileList::static_type()) {
        if let Ok(v) = drop.read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT).await {
            if let Ok(list) = v.get::<gdk::FileList>() {
                let links: Vec<String> = list.files().iter().filter_map(|f| f.path()).filter(|p| is_image(p)).filter_map(|p| import(&p)).collect();
                if !links.is_empty() {
                    return links;
                }
            }
        }
    }
    if formats.contains_type(gdk::Texture::static_type()) {
        if let Ok(v) = drop.read_value_future(gdk::Texture::static_type(), glib::Priority::DEFAULT).await {
            if let Ok(tex) = v.get::<gdk::Texture>() {
                if let Some(l) = import_texture(&tex) {
                    return vec![l];
                }
            }
        }
    }
    let mimes: Vec<&str> = ["text/uri-list", "text/plain;charset=utf-8", "text/plain"].into_iter().filter(|m| formats.contain_mime_type(m)).collect();
    if mimes.is_empty() {
        return Vec::new();
    }
    let Ok((stream, _)) = drop.read_future(&mimes, glib::Priority::DEFAULT).await else { return Vec::new() };
    let mut data = Vec::new();
    while let Ok(chunk) = stream.read_bytes_future(65536, glib::Priority::DEFAULT).await {
        if chunk.is_empty() || data.len() > 1 << 20 {
            break;
        }
        data.extend_from_slice(&chunk);
    }
    let text = String::from_utf8_lossy(&data).to_string();
    let mut links = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        if line.starts_with("http://") || line.starts_with("https://") {
            if let Some(l) = fetch(line).await.and_then(|b| import_bytes(&b, line)) {
                links.push(l);
            }
        } else if let Some(l) = resolve(line).and_then(|p| import(&p)) {
            links.push(l);
        }
    }
    links
}
