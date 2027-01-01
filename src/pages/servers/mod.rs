mod game_menu;
mod history_group;
mod join_availability;
mod join_by_link_row;
pub mod place_link;
pub mod time_since;

use crate::state::AppState;
use crate::utils::{scrollable, unfocus_on_outside_click};
use adw::prelude::*;
use history_group::history_groups;
use join_availability::JoinAvailability;
use join_by_link_row::join_by_link_row;

pub fn servers_page(state: &AppState) -> gtk::Widget {
    let join_availability = JoinAvailability::follow(state);

    let joining_group = adw::PreferencesGroup::new();
    joining_group.add(&join_by_link_row(state, &join_availability));

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .build();
    content.append(&joining_group);
    for group in history_groups(state, &join_availability) {
        content.append(&group);
    }

    let page = scrollable(&content);
    page.add_css_class("servers-page");
    unfocus_on_outside_click(&page);
    page.upcast()
}
