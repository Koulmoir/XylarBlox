use crate::localization::tr;
use adw::prelude::*;

#[derive(Clone, Copy)]
enum Action {
    Close,
    Minimize,
    Maximize,
}

fn button(action: Action, label: &str, class: &str, icon: &str) -> gtk::Button {
    let glyph = gtk::Image::from_icon_name(icon);
    glyph.set_pixel_size(13);
    let button = gtk::Button::builder()
        .child(&glyph)
        .tooltip_text(label)
        .css_classes(["traffic-light", class])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button.connect_clicked(move |button| {
        if let Some(window) = button.root().and_downcast::<gtk::Window>() {
            match action {
                Action::Close => window.close(),
                Action::Minimize => window.minimize(),
                Action::Maximize if window.is_maximized() => window.unmaximize(),
                Action::Maximize => window.maximize(),
            }
        }
    });
    button
}

pub fn controls() -> gtk::Box {
    let controls = gtk::Box::builder()
        .spacing(8)
        .valign(gtk::Align::Center)
        .margin_start(10)
        .margin_end(10)
        .css_classes(["window-traffic"])
        .build();
    controls.append(&button(
        Action::Minimize,
        tr("Minimize"),
        "traffic-minimize",
        "xb-minus-symbolic",
    ));
    controls.append(&button(
        Action::Maximize,
        tr("Maximize or restore"),
        "traffic-maximize",
        "xb-maximize-symbolic",
    ));
    controls.append(&button(
        Action::Close,
        tr("Close"),
        "traffic-close",
        "xb-x-symbolic",
    ));
    controls
}
