use crate::localization::tr;
use crate::state::{AppState, Client};
use adw::prelude::*;

pub fn play_button(state: &AppState, client: Client) -> gtk::Button {
    let content = adw::ButtonContent::builder()
        .label(tr("Play"))
        .icon_name("xb-play-symbolic")
        .build();
    let button = gtk::Button::builder()
        .child(&content)
        .css_classes(["pill", "suggested-action", "play-launch"])
        .halign(gtk::Align::Center)
        .build();
    let state = state.clone();
    button.connect_clicked(move |_| crate::backend::open(&state, client));
    button
}
