use crate::localization::tr;
use adw::prelude::*;

pub fn settings_search_bar(search: &gtk::SearchEntry) -> adw::Clamp {
    let search_box = gtk::Box::builder()
        .spacing(8)
        .valign(gtk::Align::Center)
        .css_classes(["launcher-search"])
        .build();
    let shortcut = gtk::Label::builder()
        .label(tr("Ctrl+F"))
        .css_classes(["search-shortcut"])
        .build();
    search.set_hexpand(true);
    search_box.append(search);
    search_box.append(&shortcut);
    adw::Clamp::builder()
        .maximum_size(600)
        .tightening_threshold(300)
        .hexpand(true)
        .css_classes(["settings-search-panel"])
        .child(&search_box)
        .build()
}
