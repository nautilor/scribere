//! Image library: every file in the images folder, with the ones no note links marked as unused.

use crate::{images, Ui};
use adw::prelude::*;
use gtk::{glib, pango};
use std::{path::PathBuf, rc::Rc};

impl Ui {
    /// (path, number of notes linking it)
    fn image_usage(&self) -> Vec<(PathBuf, usize)> {
        let notes = self.notes.borrow();
        images::list()
            .into_iter()
            .map(|p| {
                let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let n = notes.iter().filter(|n| images::is_used_in(&n.text, &name)).count();
                (p, n)
            })
            .collect()
    }

    pub fn open_image_library(self: &Rc<Self>) {
        let dialog = adw::Dialog::builder().title("Images").content_width(640).content_height(560).build();
        self.fill_image_library(&dialog);
        dialog.present(Some(&self.window));
    }

    fn fill_image_library(self: &Rc<Self>, dialog: &adw::Dialog) {
        let usage = self.image_usage();
        let unused: Vec<PathBuf> = usage.iter().filter(|(_, n)| *n == 0).map(|(p, _)| p.clone()).collect();

        let flow = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .homogeneous(true)
            .min_children_per_line(2)
            .max_children_per_line(4)
            .row_spacing(12)
            .column_spacing(12)
            .margin_start(16)
            .margin_end(16)
            .margin_bottom(16)
            .build();
        for (path, count) in &usage {
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let card = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(6).css_classes(["image-card"]).build();
            let thumb = match gtk::gdk::Texture::from_filename(path) {
                Ok(t) => {
                    let pic = gtk::Picture::for_paintable(&t);
                    pic.set_content_fit(gtk::ContentFit::Cover);
                    pic.set_can_shrink(true);
                    pic.set_size_request(120, 90);
                    pic.add_css_class("md-image");
                    pic.upcast::<gtk::Widget>()
                }
                Err(_) => gtk::Label::builder().label("?").width_request(120).height_request(90).build().upcast(),
            };
            card.append(&thumb);
            card.append(&gtk::Label::builder().label(&name).ellipsize(pango::EllipsizeMode::Middle).max_width_chars(16).build());
            let status = if *count == 0 { "Unused".to_string() } else { format!("In {count} note{}", if *count == 1 { "" } else { "s" }) };
            card.append(&gtk::Label::builder().label(status).css_classes(["tag-chip", if *count == 0 { "image-unused" } else { "image-used" }]).halign(gtk::Align::Center).build());
            let del = gtk::Button::builder().label("Delete").css_classes(["tag-chip"]).halign(gtk::Align::Center).tooltip_text("Move to trash").build();
            {
                let (ui, dialog, path) = (self.clone(), dialog.clone(), path.clone());
                del.connect_clicked(move |_| {
                    images::trash(&path);
                    ui.fill_image_library(&dialog);
                });
            }
            card.append(&del);
            flow.append(&card);
        }

        let head = gtk::Box::builder().spacing(12).margin_top(8).margin_bottom(12).margin_start(16).margin_end(16).build();
        head.append(
            &gtk::Label::builder()
                .label(format!("{} image{}, {} unused", usage.len(), if usage.len() == 1 { "" } else { "s" }, unused.len()))
                .xalign(0.0)
                .hexpand(true)
                .build(),
        );
        if !unused.is_empty() {
            let btn = gtk::Button::builder().label(format!("Delete {} unused", unused.len())).css_classes(["tag-chip"]).build();
            let armed = std::cell::Cell::new(false);
            let (ui, dialog) = (self.clone(), dialog.clone());
            btn.connect_clicked(move |b| {
                if !armed.replace(true) {
                    b.set_label("Click again to confirm");
                    let b = b.clone();
                    glib::timeout_add_local_once(std::time::Duration::from_secs(3), move || {
                        b.set_label("Delete unused");
                    });
                    return;
                }
                for p in &unused {
                    images::trash(p);
                }
                ui.fill_image_library(&dialog);
            });
            head.append(&btn);
        }

        let body = gtk::Box::builder().orientation(gtk::Orientation::Vertical).build();
        body.append(&head);
        if usage.is_empty() {
            body.append(&gtk::Label::builder().label("No images yet. Drag an image file into a note to add one.").css_classes(["dim-label"]).margin_top(32).build());
        }
        body.append(&gtk::ScrolledWindow::builder().child(&flow).vexpand(true).hscrollbar_policy(gtk::PolicyType::Never).build());
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&adw::HeaderBar::new());
        toolbar.set_content(Some(&body));
        dialog.set_child(Some(&toolbar));
    }
}
