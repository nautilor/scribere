//! Editable markdown tables. The same widget is shown in the editor (over the hidden source
//! lines) and in the rendered preview, so a table is always managed visually: cells are edited in
//! place, and every change rewrites the table's source text in the note.
//!
//! Rows and columns are added with the `+` at the end of the rows / columns and removed with the
//! `×` above a column / beside a row; these controls fade in when the pointer is near the table.

use gtk::{glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Align {
    None,
    Left,
    Center,
    Right,
}

/// `rows[0]` is the header. Cells hold plain (unescaped) text.
#[derive(Clone, Debug)]
pub struct Model {
    pub aligns: Vec<Align>,
    pub rows: Vec<Vec<String>>,
}

fn split_row(line: &str) -> Vec<String> {
    let line = line.trim();
    let mut cells = vec![String::new()];
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                chars.next();
                cells.last_mut().unwrap().push('|');
            }
            '|' => cells.push(String::new()),
            _ => cells.last_mut().unwrap().push(c),
        }
    }
    // a leading / trailing pipe does not start / end a cell
    if line.starts_with('|') && cells.first().is_some_and(|c| c.trim().is_empty()) {
        cells.remove(0);
    }
    if line.ends_with('|') && !line.ends_with("\\|") && cells.last().is_some_and(|c| c.trim().is_empty()) {
        cells.pop();
    }
    cells.into_iter().map(|c| c.trim().replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n")).collect()
}

pub fn parse(src: &str) -> Option<Model> {
    let mut lines = src.lines().filter(|l| !l.trim().is_empty());
    let header = split_row(lines.next()?);
    let delim = split_row(lines.next()?);
    if header.is_empty() || delim.is_empty() {
        return None;
    }
    let mut aligns = Vec::new();
    for d in &delim {
        let core = d.trim_matches(':');
        if core.is_empty() || !core.chars().all(|c| c == '-') {
            return None;
        }
        aligns.push(match (d.starts_with(':'), d.ends_with(':')) {
            (true, true) => Align::Center,
            (true, false) => Align::Left,
            (false, true) => Align::Right,
            _ => Align::None,
        });
    }
    let cols = header.len();
    aligns.resize(cols, Align::None);
    let mut rows = vec![header];
    for l in lines {
        let mut r = split_row(l);
        r.resize(cols, String::new());
        rows.push(r);
    }
    Some(Model { aligns, rows })
}

fn escape(c: &str) -> String {
    c.replace('|', "\\|").replace("\r", "").replace('\n', "<br>")
}

pub fn serialize(m: &Model) -> String {
    let cols = m.rows.first().map_or(0, |r| r.len());
    let cells: Vec<Vec<String>> = m.rows.iter().map(|r| r.iter().map(|c| escape(c)).collect()).collect();
    let widths: Vec<usize> = (0..cols).map(|c| cells.iter().map(|r| r[c].chars().count()).max().unwrap_or(0).max(3)).collect();
    let line = |r: &Vec<String>| {
        let parts: Vec<String> = r.iter().enumerate().map(|(c, s)| format!("{s}{}", " ".repeat(widths[c] - s.chars().count()))).collect();
        format!("| {} |", parts.join(" | "))
    };
    let mut out = vec![line(&cells[0])];
    let delim: Vec<String> = (0..cols)
        .map(|c| {
            let w = widths[c];
            match m.aligns.get(c).copied().unwrap_or(Align::None) {
                Align::None => "-".repeat(w),
                Align::Left => format!(":{}", "-".repeat(w - 1)),
                Align::Right => format!("{}:", "-".repeat(w - 1)),
                Align::Center => format!(":{}:", "-".repeat(w - 2)),
            }
        })
        .collect();
    out.push(format!("| {} |", delim.join(" | ")));
    out.extend(cells[1..].iter().map(line));
    out.join("\n")
}

pub type Commit = Rc<dyn Fn((i32, i32), &str)>;

pub struct Table {
    /// the widget to place
    pub root: gtk::Grid,
    /// source text this widget currently stands for
    pub key: RefCell<String>,
    /// char range of that source in the note
    pub range: Cell<(i32, i32)>,
    model: RefCell<Model>,
    cells: RefCell<Vec<Vec<gtk::TextView>>>,
    col_x: RefCell<Vec<gtk::Button>>,
    row_x: RefCell<Vec<gtk::Button>>,
    building: Cell<bool>,
    commit: Commit,
    me: Weak<Table>,
}

fn control(label: &str, tip: &str, classes: &[&str]) -> gtk::Button {
    let b = gtk::Button::builder().label(label).tooltip_text(tip).focusable(false).build();
    b.set_focus_on_click(false);
    b.add_css_class("md-ctl");
    for c in classes {
        b.add_css_class(c);
    }
    b
}

/// A text view without wrapping reports a tiny natural width: size the cell to its widest line.
fn fit(cell: &gtk::TextView, text: &str) {
    let layout = cell.create_pango_layout(Some(text));
    let (w, _) = layout.pixel_size();
    cell.set_width_request((w + cell.left_margin() + cell.right_margin() + 4).max(70));
}

impl Table {
    /// `commit(range, text)` must replace the note's `range` with `text`.
    pub fn new(src: &str, model: Model, range: (i32, i32), commit: Commit) -> Rc<Table> {
        let root = gtk::Grid::builder().css_classes(["md-etable"]).halign(gtk::Align::Start).valign(gtk::Align::Start).build();
        let t = Rc::new_cyclic(|me| Table {
            root,
            key: RefCell::new(src.to_string()),
            range: Cell::new(range),
            model: RefCell::new(model),
            cells: RefCell::default(),
            col_x: RefCell::default(),
            row_x: RefCell::default(),
            building: Cell::new(false),
            commit,
            me: me.clone(),
        });
        // the add controls show while the pointer is anywhere near / over the table
        let motion = gtk::EventControllerMotion::new();
        let r = t.root.clone();
        motion.connect_enter(move |_, _, _| r.add_css_class("near"));
        let r = t.root.clone();
        motion.connect_leave(move |_| r.remove_css_class("near"));
        t.root.add_controller(motion);
        t.rebuild();
        t
    }

    fn rc(&self) -> Rc<Table> {
        self.me.upgrade().expect("table alive")
    }

    /// Write the model back to the note.
    fn commit(&self) {
        let text = serialize(&self.model.borrow());
        if *self.key.borrow() == text {
            return;
        }
        *self.key.borrow_mut() = text.clone();
        let old = self.range.get();
        self.range.set((old.0, old.0 + text.chars().count() as i32));
        (self.commit)(old, &text);
    }

    fn rebuild(&self) {
        let this = self.rc();
        let root = &self.root;
        while let Some(c) = root.first_child() {
            root.remove(&c);
        }
        self.building.set(true);
        let m = self.model.borrow().clone();
        let (nrows, ncols) = (m.rows.len(), m.rows[0].len());
        let mut cells: Vec<Vec<gtk::TextView>> = Vec::new();
        let mut col_x = Vec::new();
        let mut row_x: Vec<gtk::Button> = Vec::new();

        for c in 0..ncols {
            let b = control("\u{00d7}", "Delete column", &["md-ctl-x"]);
            b.set_halign(gtk::Align::Center);
            b.set_sensitive(ncols > 1);
            let t = this.clone();
            b.connect_clicked(move |_| t.remove_col(c));
            root.attach(&b, c as i32, 0, 1, 1);
            col_x.push(b);
        }
        for (r, row) in m.rows.iter().enumerate() {
            let mut line = Vec::new();
            for (c, text) in row.iter().enumerate() {
                let xalign = match m.aligns[c] {
                    Align::Right => 1.0,
                    Align::Center => 0.5,
                    Align::Left => 0.0,
                    Align::None if r == 0 => 0.5,
                    Align::None => 0.0,
                };
                let cell = gtk::TextView::builder()
                    .wrap_mode(gtk::WrapMode::None)
                    .justification(match m.aligns[c] {
                        Align::Right => gtk::Justification::Right,
                        Align::Center => gtk::Justification::Center,
                        Align::Left => gtk::Justification::Left,
                        Align::None if r == 0 => gtk::Justification::Center,
                        Align::None => gtk::Justification::Left,
                    })
                    .top_margin(9)
                    .bottom_margin(9)
                    .left_margin(16)
                    .right_margin(16)
                    .hexpand(true)
                    .accepts_tab(false)
                    .css_classes(["md-ecell", if r == 0 { "md-eth" } else { "md-etd" }])
                    .build();
                cell.buffer().set_text(text);
                fit(&cell, text);
                if c == 0 {
                    cell.add_css_class("md-e-left");
                }
                if c + 1 == ncols {
                    cell.add_css_class("md-e-right");
                }
                if r + 1 == nrows {
                    cell.add_css_class("md-e-bottom");
                }
                let t = this.clone();
                cell.buffer().connect_changed(move |b| {
                    if t.building.get() {
                        return;
                    }
                    let (s, e) = b.bounds();
                    let new = b.text(&s, &e, false).to_string();
                    if let Some(w) = t.cells.borrow().get(r).and_then(|l| l.get(c)) {
                        fit(w, &new);
                    }
                    t.model.borrow_mut().rows[r][c] = new;
                    t.commit();
                });
                // Enter: next row (a new one at the end); Shift+Enter: new line in the cell;
                // Tab / Shift+Tab: next / previous cell
                let keys = gtk::EventControllerKey::new();
                keys.set_propagation_phase(gtk::PropagationPhase::Capture);
                let t = this.clone();
                keys.connect_key_pressed(move |_, key, _, mods| {
                    use gtk::gdk::Key;
                    let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
                    match key {
                        Key::Return | Key::KP_Enter if !shift => {
                            t.goto(r + 1, c);
                            glib::Propagation::Stop
                        }
                        Key::Tab | Key::KP_Tab if !shift => {
                            if c + 1 < ncols {
                                t.goto(r, c + 1);
                            } else {
                                t.goto(r + 1, 0);
                            }
                            glib::Propagation::Stop
                        }
                        Key::ISO_Left_Tab | Key::Tab => {
                            if c > 0 {
                                t.goto(r, c - 1);
                            } else if r > 0 {
                                t.goto(r - 1, ncols - 1);
                            }
                            glib::Propagation::Stop
                        }
                        _ => glib::Propagation::Proceed,
                    }
                });
                cell.add_controller(keys);
                let hover = gtk::EventControllerMotion::new();
                let t = this.clone();
                hover.connect_enter(move |_, _, _| t.hot(r, c, true));
                let t = this.clone();
                hover.connect_leave(move |_| t.hot(r, c, false));
                cell.add_controller(hover);
                root.attach(&cell, c as i32, r as i32 + 1, 1, 1);
                line.push(cell);
            }
            cells.push(line);
            if r == 0 {
                let add = control("+", "Add column", &["md-ctl-add"]);
                add.set_valign(gtk::Align::Center);
                let t = this.clone();
                add.connect_clicked(move |_| t.add_col());
                root.attach(&add, ncols as i32, 1, 1, 1);
                row_x.push(gtk::Button::new()); // header row cannot be deleted
            } else {
                let b = control("\u{00d7}", "Delete row", &["md-ctl-x"]);
                b.set_valign(gtk::Align::Center);
                let t = this.clone();
                b.connect_clicked(move |_| t.remove_row(r));
                root.attach(&b, ncols as i32, r as i32 + 1, 1, 1);
                row_x.push(b);
            }
        }
        let add = control("+", "Add row", &["md-ctl-add", "md-ctl-wide"]);
        add.set_hexpand(true);
        let t = this.clone();
        add.connect_clicked(move |_| t.add_row());
        root.attach(&add, 0, nrows as i32 + 1, ncols as i32, 1);

        *self.cells.borrow_mut() = cells;
        *self.col_x.borrow_mut() = col_x;
        *self.row_x.borrow_mut() = row_x;
        self.building.set(false);
    }

    /// Reveal the delete buttons of the hovered cell's row and column.
    fn hot(&self, r: usize, c: usize, on: bool) {
        let set = |b: Option<&gtk::Button>| {
            if let Some(b) = b {
                if on {
                    b.add_css_class("hot");
                } else {
                    b.remove_css_class("hot");
                }
            }
        };
        set(self.col_x.borrow().get(c));
        if r > 0 {
            set(self.row_x.borrow().get(r));
        }
    }

    /// Change the shape, write it out, redraw once the click has finished, then focus a cell.
    fn reshape(&self, f: impl FnOnce(&mut Model), focus: Option<(usize, usize)>) {
        f(&mut self.model.borrow_mut());
        self.commit();
        let t = self.rc();
        glib::idle_add_local_once(move || {
            t.rebuild();
            if let Some((r, c)) = focus {
                if let Some(w) = t.cells.borrow().get(r).and_then(|l| l.get(c)) {
                    w.grab_focus();
                }
            }
        });
    }

    /// Focus a cell; past the last row, add one first.
    fn goto(&self, r: usize, c: usize) {
        let rows = self.model.borrow().rows.len();
        if r < rows {
            if let Some(w) = self.cells.borrow().get(r).and_then(|l| l.get(c)) {
                w.grab_focus();
            }
        } else {
            self.add_row_focus(c);
        }
    }

    fn add_row(&self) {
        self.add_row_focus(0);
    }

    fn add_row_focus(&self, col: usize) {
        let (r, cols) = {
            let m = self.model.borrow();
            (m.rows.len(), m.rows[0].len())
        };
        self.reshape(|m| m.rows.push(vec![String::new(); cols]), Some((r, col)));
    }

    fn add_col(&self) {
        let c = self.model.borrow().rows[0].len();
        self.reshape(
            |m| {
                for r in m.rows.iter_mut() {
                    r.push(String::new());
                }
                m.aligns.push(Align::None);
            },
            Some((0, c)),
        );
    }

    fn remove_row(&self, r: usize) {
        if r == 0 || r >= self.model.borrow().rows.len() {
            return;
        }
        self.reshape(|m| drop(m.rows.remove(r)), None);
    }

    fn remove_col(&self, c: usize) {
        if self.model.borrow().rows[0].len() <= 1 {
            return;
        }
        self.reshape(
            |m| {
                for r in m.rows.iter_mut() {
                    r.remove(c);
                }
                m.aligns.remove(c);
            },
            None,
        );
    }

    /// (row, column, cursor) of the focused cell, to restore after the widget is re-parented.
    pub fn focus_info(&self) -> Option<(usize, usize, i32)> {
        for (r, line) in self.cells.borrow().iter().enumerate() {
            for (c, w) in line.iter().enumerate() {
                if w.has_focus() {
                    return Some((r, c, w.buffer().cursor_position()));
                }
            }
        }
        None
    }

    pub fn restore_focus(&self, (r, c, pos): (usize, usize, i32)) {
        if let Some(w) = self.cells.borrow().get(r).and_then(|l| l.get(c)) {
            w.grab_focus();
            let it = w.buffer().iter_at_offset(pos);
            w.buffer().place_cursor(&it);
        }
    }

    /// Natural size of the widget (width, height).
    pub fn natural_size(&self) -> (i32, i32) {
        let (_, w, _, _) = self.root.measure(gtk::Orientation::Horizontal, -1);
        let (_, h, _, _) = self.root.measure(gtk::Orientation::Vertical, w);
        (w, h)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let src = "| Name | Qty |\n| :--- | ---: |\n| a\\|b | 2 |\n| c | |";
        let m = parse(src).unwrap();
        assert_eq!(m.rows[1][0], "a|b");
        assert_eq!(m.aligns, vec![Align::Left, Align::Right]);
        let out = serialize(&m);
        assert_eq!(parse(&out).unwrap().rows, m.rows);
        assert_eq!(serialize(&parse(&out).unwrap()), out);
    }

    #[test]
    fn no_outer_pipes() {
        let m = parse("a | b\n--|--\n1 | 2").unwrap();
        assert_eq!(m.rows, vec![vec!["a", "b"], vec!["1", "2"]]);
    }
}
