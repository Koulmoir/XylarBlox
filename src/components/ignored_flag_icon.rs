use crate::backend;
use crate::localization::tr;
use gtk::prelude::*;

pub fn ignored_flag_icon() -> gtk::Image {
    gtk::Image::builder()
        .icon_name("xb-triangle-alert-symbolic")
        .tooltip_text(tr("Not on Roblox's allowlist, so it does nothing"))
        .valign(gtk::Align::Center)
        .visible(false)
        .build()
}

pub fn show_if_ignored(icon: &gtk::Image, name: &str) {
    let name = name.trim();
    icon.set_visible(!name.is_empty() && backend::flag_is_ignored(name));
}
