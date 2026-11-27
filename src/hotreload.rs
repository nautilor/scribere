//! Live theme reload: watches the user's GTK CSS (`gtk.css`, `gtk-dark.css` and
//! anything they `@import`, symlink targets included) and re-applies it without
//! restarting the app.

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use std::{
    cell::RefCell,
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

pub struct ThemeWatcher {
    light: gtk::CssProvider,
    dark: gtk::CssProvider,
    monitors: RefCell<Vec<gio::FileMonitor>>,
    pending: RefCell<Option<glib::SourceId>>,
    on_reload: Box<dyn Fn()>,
}

fn config_dir() -> PathBuf {
    glib::user_config_dir().join("gtk-4.0")
}

/// Paths referenced by `@import` lines in a stylesheet.
fn imports(file: &Path) -> Vec<PathBuf> {
    let Ok(text) = std::fs::read_to_string(file) else { return vec![] };
    let base = file.parent().map(Path::to_path_buf).unwrap_or_default();
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("@import"))
        .filter_map(|rest| {
            let start = rest.find(['"', '\''])?;
            let quote = rest[start..].chars().next()?;
            let tail = &rest[start + 1..];
            let end = tail.find(quote)?;
            let target = tail[..end].trim_start_matches("file://");
            let p = PathBuf::from(target);
            Some(if p.is_absolute() { p } else { base.join(p) })
        })
        .collect()
}

fn collect(file: &Path, out: &mut BTreeSet<PathBuf>, depth: u8) {
    if depth > 4 || !out.insert(file.to_path_buf()) {
        return;
    }
    if let Ok(real) = std::fs::canonicalize(file) {
        if real != file {
            collect(&real, out, depth + 1);
        }
    }
    for imp in imports(file) {
        collect(&imp, out, depth + 1);
    }
}

impl ThemeWatcher {
    pub fn start(display: &gdk::Display, on_reload: impl Fn() + 'static) -> Rc<Self> {
        let light = gtk::CssProvider::new();
        let dark = gtk::CssProvider::new();
        // Above GTK's own user provider so a reload always wins.
        for p in [&light, &dark] {
            gtk::style_context_add_provider_for_display(display, p, gtk::STYLE_PROVIDER_PRIORITY_USER + 1);
        }
        let w = Rc::new(Self {
            light,
            dark,
            monitors: RefCell::new(vec![]),
            pending: RefCell::new(None),
            on_reload: Box::new(on_reload),
        });
        w.reload();
        let w2 = w.clone();
        adw::StyleManager::default().connect_dark_notify(move |_| w2.reload());
        w
    }

    #[allow(deprecated)]
    fn load(provider: &gtk::CssProvider, path: &Path, enabled: bool) {
        if enabled && path.exists() {
            provider.load_from_path(path);
        } else {
            provider.load_from_string("");
        }
    }

    fn reload(self: &Rc<Self>) {
        let dir = config_dir();
        let (gtk_css, dark_css) = (dir.join("gtk.css"), dir.join("gtk-dark.css"));
        Self::load(&self.light, &gtk_css, true);
        Self::load(&self.dark, &dark_css, adw::StyleManager::default().is_dark());

        // (re)build monitors over every directory involved
        let mut files = BTreeSet::new();
        collect(&gtk_css, &mut files, 0);
        collect(&dark_css, &mut files, 0);
        let mut dirs: BTreeSet<PathBuf> = files.iter().filter_map(|f| f.parent().map(Path::to_path_buf)).collect();
        dirs.insert(dir);
        let monitors = dirs
            .into_iter()
            .filter_map(|d| {
                let m = gio::File::for_path(d).monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE).ok()?;
                let this = self.clone();
                m.connect_changed(move |_, _, _, _| this.schedule());
                Some(m)
            })
            .collect();
        *self.monitors.borrow_mut() = monitors;

        (self.on_reload)();
    }

    /// Debounce bursts of file events (editors write several times).
    fn schedule(self: &Rc<Self>) {
        if let Some(src) = self.pending.borrow_mut().take() {
            src.remove();
        }
        let this = self.clone();
        let src = glib::timeout_add_local_once(Duration::from_millis(200), move || {
            this.pending.borrow_mut().take();
            this.reload();
        });
        *self.pending.borrow_mut() = Some(src);
    }
}
