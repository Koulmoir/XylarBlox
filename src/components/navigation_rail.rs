use crate::components::custom_ui;
use crate::localization::{tr, tr_format};
use adw::prelude::*;
use gtk::{gdk, gio, glib};

const DISCORD: &str = "https://discord.gg/CQ6Et3Kws7";

pub fn compact_button() -> gtk::ToggleButton {
    let label = tr("Toggle sidebar labels");
    let button = gtk::ToggleButton::builder()
        .icon_name("xb-panel-left-symbolic")
        .tooltip_text(label)
        .css_classes(["flat", "rail-toggle"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

pub fn rail(
    pages: &adw::ViewStack,
    search: &gtk::SearchEntry,
    compact: &gtk::ToggleButton,
) -> gtk::Box {
    let rail = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .vexpand(true)
        .css_classes(["navigation-rail"])
        .build();
    let items = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(3)
        .vexpand(true)
        .valign(gtk::Align::Start)
        .css_classes(["rail-items"])
        .build();
    add_navigation(&items, pages, search, compact);

    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .vexpand(true)
        .child(&items)
        .build();
    rail.append(&scroll);
    rail.append(&discord_button());
    compact.connect_active_notify(glib::clone!(
        #[weak]
        rail,
        move |compact| {
            if compact.is_active() {
                rail.add_css_class("compact");
            } else {
                rail.remove_css_class("compact");
            }
        }
    ));
    rail
}

fn add_navigation(
    items: &gtk::Box,
    pages: &adw::ViewStack,
    search: &gtk::SearchEntry,
    compact: &gtk::ToggleButton,
) {
    for (name, title, icon) in [
        ("home", tr("Play"), "xb-play-symbolic"),
        ("servers", tr("Servers"), "xb-server-symbolic"),
        ("settings", tr("Settings"), "xb-settings-symbolic"),
        #[cfg(target_os = "linux")]
        ("downloads", tr("Downloads"), "xb-download-symbolic"),
    ] {
        if let Some(child) = pages.child_by_name(name) {
            items.append(&page_button(&child, icon, title, pages, search, compact));
        }
    }
}

fn page_button(
    child: &gtk::Widget,
    icon: &str,
    title: &str,
    pages: &adw::ViewStack,
    search: &gtk::SearchEntry,
    compact: &gtk::ToggleButton,
) -> gtk::ToggleButton {
    let label = gtk::Label::builder().label(title).xalign(0.0).build();
    compact
        .bind_property("active", &label, "visible")
        .invert_boolean()
        .sync_create()
        .build();
    let items = gtk::Box::builder().spacing(10).build();
    items.append(&icon_box(&gtk::Image::from_icon_name(icon)));
    items.append(&label);
    let button = gtk::ToggleButton::builder()
        .child(&items)
        .tooltip_text(title)
        .css_classes(["flat", "rail-item"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(title)]);
    let page = pages.page(child);
    let visibility = if page.name().as_deref() == Some("downloads") {
        "visible"
    } else {
        "sensitive"
    };
    page.bind_property("visible", &button, visibility)
        .sync_create()
        .build();
    button.set_active(pages.visible_child().as_ref() == Some(child));
    pages.connect_visible_child_notify(glib::clone!(
        #[weak]
        button,
        #[weak]
        child,
        move |pages| button.set_active(pages.visible_child().as_ref() == Some(&child))
    ));
    button.connect_clicked(glib::clone!(
        #[weak]
        pages,
        #[weak]
        child,
        #[weak]
        search,
        move |button| {
            search.set_text("");
            pages.set_visible_child(&child);
            button.set_active(true);
        }
    ));
    button
}

fn icon_box(icon: &gtk::Image) -> gtk::Box {
    let icon_box = gtk::Box::builder()
        .valign(gtk::Align::Center)
        .css_classes(["rail-icon"])
        .build();
    icon.set_pixel_size(17);
    icon_box.append(icon);
    icon_box
}

fn discord_button() -> gtk::Button {
    let icon = match gdk::Texture::from_bytes(&glib::Bytes::from_static(include_bytes!(
        "../../assets/discord.svg"
    ))) {
        Ok(texture) => gtk::Image::from_paintable(Some(&texture)),
        Err(_) => gtk::Image::from_icon_name("xb-globe-symbolic"),
    };
    let label = tr("Join our Discord server");
    let button = gtk::Button::builder()
        .child(&icon_box(&icon))
        .tooltip_text(label)
        .halign(gtk::Align::Start)
        .css_classes(["flat", "rail-item", "rail-discord"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button.connect_clicked(open_discord);
    button
}

fn open_discord(button: &gtk::Button) {
    let browser = gio::AppInfo::default_for_type("x-scheme-handler/https", true)
        .filter(|app| app.supported_types().iter().any(|kind| kind == "text/html"))
        .or_else(|| {
            gio::AppInfo::default_for_type("text/html", true).filter(|app| {
                app.supported_types()
                    .iter()
                    .any(|kind| kind == "x-scheme-handler/https")
            })
        });
    let Some(browser) = browser else {
        custom_ui::open_page(button, DISCORD);
        return;
    };

    let context = button.display().app_launch_context();
    let button = button.clone();
    browser.launch_uris_async(
        &[DISCORD],
        Some(&context),
        gio::Cancellable::NONE,
        move |opened| {
            if let Err(error) = opened {
                custom_ui::say(
                    &button,
                    &tr_format!("The page couldn't be opened: {error}", error = error),
                );
            }
        },
    );
}

#[cfg(all(test, target_os = "linux"))]
#[test]
#[ignore = "requires a GTK display"]
fn downloads_follows_its_page_visibility() {
    adw::init().unwrap();
    let pages = adw::ViewStack::new();
    pages.add_named(&gtk::Label::new(None), Some("home"));
    let downloads = pages.add_named(&gtk::Label::new(None), Some("downloads"));
    downloads.set_visible(false);
    let items = gtk::Box::new(gtk::Orientation::Vertical, 0);
    add_navigation(&items, &pages, &gtk::SearchEntry::new(), &compact_button());
    let button = items
        .last_child()
        .unwrap()
        .downcast::<gtk::ToggleButton>()
        .unwrap();
    assert!(!button.get_visible());
    downloads.set_visible(true);
    assert!(button.get_visible());
    downloads.set_visible(false);
    assert!(!button.get_visible());
}
