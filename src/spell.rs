//! Spell checking with Hunspell dictionaries (pure-Rust `spellbook`).
//! Dictionaries are discovered in the usual `hunspell`/`myspell` data directories.

use crate::store;
use gtk::glib;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
};

pub struct DictFile {
    pub code: String,
    pub aff: PathBuf,
    pub dic: PathBuf,
}

/// Dictionaries found on this system, sorted by language code.
pub fn available() -> Vec<DictFile> {
    let mut dirs: Vec<PathBuf> = std::env::var("XDG_DATA_DIRS")
        .unwrap_or_default()
        .split(':')
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();
    dirs.extend(["/usr/share", "/run/current-system/sw/share"].map(PathBuf::from));
    dirs.push(glib::user_data_dir());
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for d in dirs {
        for sub in ["hunspell", "myspell"] {
            let Ok(rd) = fs::read_dir(d.join(sub)) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| x == "dic") {
                    let aff = p.with_extension("aff");
                    let code = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    if aff.exists() && !code.is_empty() && seen.insert(code.clone()) {
                        out.push(DictFile { code, aff, dic: p });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.code.cmp(&b.code));
    out
}

pub fn language_name(code: &str) -> String {
    let name = match code {
        "en_US" => "English (United States)",
        "en_GB" => "English (United Kingdom)",
        "it_IT" => "Italian",
        "es_ES" => "Spanish",
        "de_DE" => "German",
        "fr_FR" => "French",
        "pt_BR" => "Portuguese (Brazil)",
        "pt_PT" => "Portuguese (Portugal)",
        "nl_NL" => "Dutch",
        _ => return code.to_string(),
    };
    name.to_string()
}

/// Hunspell files are sometimes Latin-1; everything else is UTF-8.
fn read_text(p: &PathBuf, latin1: bool) -> String {
    let bytes = fs::read(p).unwrap_or_default();
    if latin1 {
        bytes.iter().map(|b| *b as char).collect()
    } else {
        String::from_utf8_lossy(&bytes).into_owned()
    }
}

#[derive(Default)]
pub struct Spell {
    dicts: Vec<spellbook::Dictionary>,
    cache: HashMap<String, bool>,
    personal: HashSet<String>,
}

fn personal_path() -> PathBuf {
    store::dir().join("spell-personal.txt")
}

impl Spell {
    pub fn load(&mut self, langs: &[String]) {
        self.dicts.clear();
        self.cache.clear();
        self.personal = fs::read_to_string(personal_path()).unwrap_or_default().lines().map(str::to_string).collect();
        let avail = available();
        for code in langs {
            let Some(f) = avail.iter().find(|d| &d.code == code) else { continue };
            let head = fs::read(&f.aff).unwrap_or_default();
            let latin1 = String::from_utf8_lossy(&head).lines().any(|l| l.trim().eq_ignore_ascii_case("SET ISO8859-1"));
            let (aff, dic) = (read_text(&f.aff, latin1), read_text(&f.dic, latin1));
            if let Ok(d) = spellbook::Dictionary::new(&aff, &dic) {
                self.dicts.push(d);
            }
        }
    }

    pub fn is_active(&self) -> bool {
        !self.dicts.is_empty()
    }

    pub fn check(&mut self, word: &str) -> bool {
        if let Some(v) = self.cache.get(word) {
            return *v;
        }
        let ok = self.personal.contains(word)
            || self.personal.contains(&word.to_lowercase())
            || self.dicts.iter().any(|d| d.check(word));
        self.cache.insert(word.to_string(), ok);
        ok
    }

    pub fn suggest(&self, word: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for d in &self.dicts {
            let mut v = Vec::new();
            d.suggest(word, &mut v);
            for s in v {
                if !out.contains(&s) {
                    out.push(s);
                }
            }
        }
        out.truncate(6);
        out
    }

    pub fn add_personal(&mut self, word: &str) {
        self.personal.insert(word.to_string());
        self.cache.insert(word.to_string(), true);
        let mut all: Vec<_> = self.personal.iter().cloned().collect();
        all.sort();
        let _ = fs::write(personal_path(), all.join("\n"));
    }

    /// Ignore a word for this session only.
    pub fn ignore(&mut self, word: &str) {
        self.cache.insert(word.to_string(), true);
    }
}

/// Byte ranges of misspelled words in markdown `text`. Code (fenced and inline),
/// URLs, paths, e-mail addresses and words with digits are skipped, and so is the
/// word still being typed (`cursor` = byte offset).
pub fn find_misspelled(spell: &mut Spell, text: &str, cursor: Option<usize>) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut offset, mut fenced) = (0usize, false);
    for line in text.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        // blank out `inline code`, keeping byte offsets intact
        let mut masked = String::with_capacity(line.len());
        let mut in_code = false;
        for ch in line.chars() {
            if ch == '`' {
                in_code = !in_code;
            }
            if in_code || ch == '`' {
                masked.extend(std::iter::repeat(' ').take(ch.len_utf8()));
            } else {
                masked.push(ch);
            }
        }
        // whitespace-separated chunks
        let mut chunk_start: Option<usize> = None;
        let mut chunks: Vec<(usize, usize)> = Vec::new();
        for (i, ch) in masked.char_indices() {
            match (ch.is_whitespace(), chunk_start) {
                (false, None) => chunk_start = Some(i),
                (true, Some(s)) => {
                    chunks.push((s, i));
                    chunk_start = None;
                }
                _ => {}
            }
        }
        if let Some(s) = chunk_start {
            chunks.push((s, masked.len()));
        }
        for (cs, ce) in chunks {
            let chunk = &masked[cs..ce];
            let lower = chunk.to_lowercase();
            if lower.contains("://")
                || lower.starts_with("www.")
                || chunk.contains('@')
                || chunk.contains('/')
                || chunk.contains('\\')
                || chunk.chars().any(|c| c.is_ascii_digit() || c == '_')
            {
                continue;
            }
            // words = runs of letters, apostrophes allowed between letters
            let chars: Vec<(usize, char)> = chunk.char_indices().collect();
            let mut i = 0;
            while i < chars.len() {
                if !chars[i].1.is_alphabetic() {
                    i += 1;
                    continue;
                }
                let start = i;
                while i < chars.len()
                    && (chars[i].1.is_alphabetic()
                        || ((chars[i].1 == '\'' || chars[i].1 == '\u{2019}') && i + 1 < chars.len() && chars[i + 1].1.is_alphabetic()))
                {
                    i += 1;
                }
                let b0 = line_start + cs + chars[start].0;
                let b1 = line_start + cs + chars.get(i).map_or(chunk.len(), |c| c.0);
                let word = &text[b0..b1];
                if word.chars().count() < 3 || cursor == Some(b1) {
                    continue;
                }
                if !spell.check(word) {
                    out.push((b0, b1));
                }
            }
        }
    }
    out
}
