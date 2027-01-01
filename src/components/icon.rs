use crate::state::Client;
use crate::utils::{APP_ICON_PNG, STUDIO_ICON_PNG};
use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

pub fn register() {
    let Some(display) = gdk::Display::default() else {
        return;
    };
    gtk::gio::resources_register_include!("lucide.gresource")
        .expect("register the bundled Lucide icons");
    gtk::IconTheme::for_display(&display).add_resource_path("/org/xylarblox/XylarBlox/icons");
}

pub fn app_icon_texture(client: Client) -> Result<gdk::Texture, glib::Error> {
    let png = match client {
        Client::Player => APP_ICON_PNG,
        Client::Studio => STUDIO_ICON_PNG,
    };
    gdk::Texture::from_bytes(&glib::Bytes::from_static(png))
}

pub fn app_icon(client: Client, size: i32) -> gtk::Image {
    let icon = gtk::Image::new();
    show_client(&icon, client);
    icon.set_pixel_size(size);
    icon.add_css_class("app-icon");

    icon
}

pub fn show_client(icon: &gtk::Image, client: Client) {
    match client {
        Client::Player => {
            icon.remove_css_class("studio-icon");
            icon.add_css_class("player-icon");
        }
        Client::Studio => {
            icon.remove_css_class("player-icon");
            icon.add_css_class("studio-icon");
        }
    }
    match app_icon_texture(client) {
        Ok(texture) => icon.set_paintable(Some(&texture)),
        Err(error) => eprintln!("Failed to load the app icon: {error}"),
    }
}
