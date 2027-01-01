use crate::backend;
#[cfg(target_os = "linux")]
use crate::backend::GameShortcut;
use crate::localization::tr;
use crate::state::{AppState, PlayedGame};
#[cfg(target_os = "linux")]
use crate::utils::is_running_in_flatpak;
use adw::prelude::*;
use gtk::{gio, glib};

const ACTIONS: &str = "game";

pub fn game_menu_button(state: &AppState, game: &PlayedGame) -> gtk::MenuButton {
    let button = gtk::MenuButton::builder()
        .icon_name("xb-ellipsis-symbolic")
        .tooltip_text(tr("More"))
        .valign(gtk::Align::Center)
        .build();
    if let Some(inner_button) = button.first_child() {
        inner_button.add_css_class("flat");
    }
    button.set_create_popup_func(glib::clone!(
        #[strong]
        state,
        #[strong]
        game,
        move |button| {
            let actions = gio::SimpleActionGroup::new();
            button.set_menu_model(Some(&menu_for(&state, &game, &actions)));
            button.insert_action_group(ACTIONS, Some(&actions));
        }
    ));
    button
}

fn menu_for(state: &AppState, game: &PlayedGame, actions: &gio::SimpleActionGroup) -> gio::Menu {
    let menu = gio::Menu::new();
    let place_id = game.place_id;
    let is_pinned = game.pinned;

    add(
        &menu,
        actions,
        "pin",
        if is_pinned {
            tr("Unpin")
        } else {
            tr("Pin to the top")
        },
        state,
        move |state| backend::set_game_pinned(state, place_id, !is_pinned),
    );
    add(
        &menu,
        actions,
        "copy-link",
        tr("Copy link"),
        state,
        move |_| {
            if let Some(display) = gtk::gdk::Display::default() {
                display.clipboard().set_text(&link_to(place_id));
            }
        },
    );
    #[cfg(target_os = "linux")]
    if !is_running_in_flatpak() {
        add_shortcut_action(&menu, actions, state, game);
    }
    #[cfg(target_os = "windows")]
    {
        let title = game.title();
        add(
            &menu,
            actions,
            "shortcut",
            tr("Add to the desktop"),
            state,
            move |state| {
                backend::add_game_shortcut(state, place_id, &title);
            },
        );
    }
    add(
        &menu,
        actions,
        "forget",
        tr("Forget this game"),
        state,
        move |state| backend::forget_game(state, place_id),
    );
    menu
}

#[cfg(target_os = "linux")]
fn add_shortcut_action(
    menu: &gio::Menu,
    actions: &gio::SimpleActionGroup,
    state: &AppState,
    game: &PlayedGame,
) {
    let shortcut = GameShortcut {
        place_id: game.place_id,
        name: game.title(),
    };
    if backend::has_game_shortcut(game.place_id) {
        add(
            menu,
            actions,
            "shortcut",
            tr("Remove from app menu"),
            state,
            move |state| backend::remove_game_shortcut(state, &shortcut),
        );
    } else {
        add(
            menu,
            actions,
            "shortcut",
            tr("Add to app menu"),
            state,
            move |state| backend::add_game_shortcut(state, shortcut.clone()),
        );
    }
}

fn add(
    menu: &gio::Menu,
    actions: &gio::SimpleActionGroup,
    name: &str,
    label: &str,
    state: &AppState,
    perform: impl Fn(&AppState) + 'static,
) {
    let action = gio::SimpleAction::new(name, None);
    let perform = std::rc::Rc::new(perform);
    action.connect_activate(glib::clone!(
        #[strong]
        state,
        move |_, _| {
            let state = state.clone();
            let perform = perform.clone();
            glib::idle_add_local_once(move || perform(&state));
        }
    ));
    actions.add_action(&action);
    menu.append(Some(label), Some(&format!("{ACTIONS}.{name}")));
}

fn link_to(place_id: u64) -> String {
    format!("https://www.roblox.com/games/{place_id}")
}
