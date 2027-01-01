use crate::localization::{tr, translatable};
use adw::prelude::*;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const COMMENTS: &str = if cfg!(windows) {
    translatable(
        "A launcher for Roblox Player and Studio, with mods, FastFlags and server history.",
    )
} else {
    translatable("Roblox Player and Studio for Linux, powered by the macOS client and Rosemary.")
};

const TRANSLATORS: &str = "\
Miki ciaoSonoMichi2022 (michitaliano131l), Italiano
Lutz Müller (Horst12309), Deutsch
Ninjas Dibo (ItzMulti), Deutsch
Cloaker, Türkçe
Benja Notto Contrera (KrossStars), Español
May<3 (mayonezzexe), Polski";

pub fn show_about(parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::AboutDialog::builder()
        .application_name("XylarBlox")
        .application_icon(crate::APP_ID)
        .developer_name("XylarBlox")
        .version(VERSION)
        .license_type(gtk::License::Gpl30Only)
        .comments(tr(COMMENTS))
        .developers(["Mrmariix", "A R (KingAR1000)"])
        .translator_credits(TRANSLATORS)
        .build();
    dialog.present(Some(parent));
}

#[cfg(test)]
#[test]
#[ignore = "requires a GTK display"]
fn about_icon_is_bundled() {
    adw::init().unwrap();
    crate::components::icon::register();
    let display = gtk::gdk::Display::default().unwrap();
    let icon = gtk::IconTheme::for_display(&display).lookup_icon(
        crate::APP_ID,
        &[],
        128,
        1,
        gtk::TextDirection::Ltr,
        gtk::IconLookupFlags::empty(),
    );
    assert_eq!(
        icon.icon_name().as_deref(),
        Some(std::path::Path::new(crate::APP_ID))
    );
    assert!(icon.file().is_some());
}
