mod meter;

use crate::backend::transfer::{self, readable_size};
use crate::components::speed_graph::{SpeedGraph, speed_graph};
use crate::localization::{tr, tr_format};
use crate::state::AppState;
use crate::utils::path_for_display;
use adw::prelude::*;
use gtk::glib;
use meter::{Meter, readable_speed, readable_time};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

const DOWNLOAD_COLOR: (f64, f64, f64) = (0.45, 0.42, 1.0);
const WRITING_COLOR: (f64, f64, f64) = (0.96, 0.27, 0.67);
const BETWEEN_SAMPLES: Duration = Duration::from_secs(1);

struct Current {
    name: gtk::Label,
    progress: gtk::ProgressBar,
    status: gtk::Label,
    downloaded: gtk::Label,
    written: gtk::Label,
}

struct Speed {
    label: gtk::Label,
    graph: SpeedGraph,
    meter: RefCell<Meter>,
}

struct Storage {
    disk: gtk::Label,
    space: gtk::Label,
    level: gtk::ProgressBar,
}

struct Page {
    current: Current,
    download: Speed,
    writing: Speed,
    storage: Storage,
    written_before: Cell<u64>,
    is_sampling: Cell<bool>,
}

pub fn downloads_page(state: &AppState) -> gtk::Widget {
    let (current_card, current) = current_card(state);
    let (download_row, download) =
        speed_row("folder-download-symbolic", tr("Download"), DOWNLOAD_COLOR);
    let (writing_row, writing) = speed_row(
        "drive-harddisk-symbolic",
        tr("Writing to disk"),
        WRITING_COLOR,
    );
    let (storage_box, storage) = storage_box();

    let side = card();
    side.set_width_request(320);
    side.set_valign(gtk::Align::Start);
    side.append(&heading(tr("Download speed")));
    side.append(&download_row);
    side.append(&writing_row);
    side.append(&heading(tr("Storage")));
    side.append(&storage_box);

    let nothing = adw::StatusPage::builder()
        .icon_name("object-select-symbolic")
        .title(tr("Nothing is downloading"))
        .css_classes(["compact"])
        .vexpand(true)
        .build();
    let left = gtk::Stack::builder()
        .hexpand(true)
        .valign(gtk::Align::Start)
        .vhomogeneous(false)
        .build();
    left.add_named(&current_card, Some("current"));
    left.add_named(&nothing, Some("nothing"));

    let columns = gtk::Box::new(gtk::Orientation::Horizontal, 20);
    columns.append(&left);
    columns.append(&side);
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(20)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(28)
        .margin_end(28)
        .build();
    content.append(
        &gtk::Label::builder()
            .label(tr("Downloads"))
            .css_classes(["title-1"])
            .halign(gtk::Align::Start)
            .build(),
    );
    content.append(&columns);

    let page = Rc::new(Page {
        current,
        download,
        writing,
        storage,
        written_before: Cell::default(),
        is_sampling: Cell::default(),
    });
    let refresh = move |state: &AppState| {
        let active = !state.transfer_name().is_empty();
        left.set_visible_child_name(if active { "current" } else { "nothing" });
        if active {
            page.show_transfer(state);
            page.sample_while_downloading(state);
        } else {
            page.show_storage();
        }
    };
    let refresh = Rc::new(refresh);
    content.connect_map(glib::clone!(
        #[weak]
        state,
        #[strong]
        refresh,
        move |_| refresh(&state)
    ));
    state.follow_properties(
        &["transfer-name", "transfer-done", "transfer-size"],
        glib::clone!(
            #[weak]
            content,
            move |state| {
                if content.is_mapped() {
                    refresh(state);
                }
            }
        ),
    );
    gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .css_classes(["downloads-workspace"])
        .child(&content)
        .build()
        .upcast()
}

impl Page {
    fn show_transfer(&self, state: &AppState) {
        let (done, size) = (state.transfer_done(), state.transfer_size());
        let fraction = state.transfer_fraction();
        let time_left = self
            .download
            .meter
            .borrow()
            .seconds_left(size.saturating_sub(done))
            .filter(|_| size > 0)
            .map(readable_time)
            .unwrap_or_default();
        self.current.name.set_label(&state.transfer_name());
        self.current.progress.set_fraction(fraction);
        self.current.status.set_label(&tr_format!(
            "Downloading  {percent}%  {time}",
            percent = (fraction * 100.0) as u32,
            time = time_left
        ));
        self.current.downloaded.set_label(&tr_format!(
            "Downloaded {done} of {size}",
            done = readable_size(done),
            size = readable_size(size)
        ));
    }

    fn sample_while_downloading(self: &Rc<Self>, state: &AppState) {
        if self.is_sampling.replace(true) {
            return;
        }
        self.written_before.set(transfer::written_so_far());
        for speed in [&self.download, &self.writing] {
            speed.meter.take();
            speed.graph.clear();
        }
        self.sample(state);
        glib::timeout_add_local(
            BETWEEN_SAMPLES,
            glib::clone!(
                #[weak(rename_to = page)]
                self,
                #[weak]
                state,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    if !page.current.name.is_mapped() || state.transfer_name().is_empty() {
                        page.is_sampling.set(false);
                        for speed in [&page.download, &page.writing] {
                            speed.label.set_label(&readable_speed(0));
                        }

                        return glib::ControlFlow::Break;
                    }
                    page.sample(&state);
                    page.show_transfer(&state);
                    page.show_storage();
                    glib::ControlFlow::Continue
                }
            ),
        );
    }

    fn sample(&self, state: &AppState) {
        let written = transfer::written_so_far().saturating_sub(self.written_before.get());
        self.download.show(state.transfer_done());
        self.writing.show(written);
        self.current
            .written
            .set_label(&tr_format!("Written {size}", size = readable_size(written)));
    }

    fn show_storage(&self) {
        let Some(disk) = transfer::disk_of(&transfer::install_folder()) else {
            return;
        };
        self.storage.disk.set_label(&disk.name);
        self.storage.space.set_label(&tr_format!(
            "{free} free of {size}",
            free = readable_size(disk.free),
            size = readable_size(disk.size)
        ));
        self.storage
            .level
            .set_fraction(1.0 - disk.free as f64 / disk.size.max(1) as f64);
    }
}

impl Speed {
    fn show(&self, total: u64) {
        let speed = self.meter.borrow_mut().tick(total);
        self.label.set_label(&readable_speed(speed));
        self.graph.add(speed as f64);
    }
}

fn current_card(state: &AppState) -> (gtk::Box, Current) {
    let picture = gtk::Image::builder()
        .icon_name("org.xylarblox.XylarBlox")
        .pixel_size(72)
        .css_classes(["download-picture"])
        .width_request(150)
        .build();
    let current = Current {
        name: label(&["heading"]),
        progress: gtk::ProgressBar::builder()
            .valign(gtk::Align::Center)
            .hexpand(true)
            .build(),
        status: label(&["numeric"]),
        downloaded: label(&["dim-label", "caption"]),
        written: label(&["dim-label", "caption"]),
    };
    let cancel = gtk::Button::builder()
        .icon_name("window-close-symbolic")
        .tooltip_text(tr("Cancel"))
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .build();
    cancel.connect_clicked(glib::clone!(
        #[weak]
        state,
        move |_| transfer::cancel(&state)
    ));
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    bar.append(&current.progress);
    bar.append(&cancel);
    let sizes = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    sizes.append(&current.downloaded);
    sizes.append(&current.written);
    let details = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .margin_top(14)
        .margin_bottom(14)
        .margin_end(16)
        .hexpand(true)
        .build();
    details.append(&current.name);
    details.append(&bar);
    details.append(&current.status);
    details.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    details.append(&sizes);
    let card = gtk::Box::builder()
        .spacing(16)
        .css_classes(["download-card", "current"])
        .overflow(gtk::Overflow::Hidden)
        .build();
    card.append(&picture);
    card.append(&details);
    (card, current)
}

fn speed_row(icon_name: &str, title: &str, color: (f64, f64, f64)) -> (gtk::Box, Speed) {
    let name = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    name.append(&gtk::Image::from_icon_name(icon_name));
    name.append(
        &gtk::Label::builder()
            .label(title)
            .css_classes(["heading"])
            .build(),
    );
    let speed = Speed {
        label: label(&["dim-label", "numeric"]),
        graph: speed_graph(color),
        meter: RefCell::default(),
    };
    speed.label.set_label(&readable_speed(0));
    let texts = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(6)
        .hexpand(true)
        .build();
    texts.append(&name);
    texts.append(&speed.label);
    let row = padded(gtk::Orientation::Horizontal);
    row.append(&texts);
    row.append(&speed.graph.area);
    (row, speed)
}

fn storage_box() -> (gtk::Box, Storage) {
    let storage = Storage {
        disk: label(&["heading"]),
        space: label(&["dim-label", "caption"]),
        level: gtk::ProgressBar::builder()
            .css_classes(["storage-level"])
            .build(),
    };
    let folder = label(&["dim-label", "caption"]);
    folder.set_label(&path_for_display(&transfer::install_folder()));
    let content = padded(gtk::Orientation::Vertical);
    content.append(&storage.disk);
    content.append(&storage.space);
    content.append(&storage.level);
    content.append(&folder);
    (content, storage)
}

fn card() -> gtk::Box {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["download-card"])
        .overflow(gtk::Overflow::Hidden)
        .build()
}

fn heading(title: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(title)
        .css_classes(["heading", "download-heading"])
        .xalign(0.0)
        .build()
}

fn padded(orientation: gtk::Orientation) -> gtk::Box {
    gtk::Box::builder()
        .orientation(orientation)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(16)
        .margin_end(16)
        .build()
}

fn label(css_classes: &[&str]) -> gtk::Label {
    gtk::Label::builder()
        .css_classes(css_classes)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .build()
}
