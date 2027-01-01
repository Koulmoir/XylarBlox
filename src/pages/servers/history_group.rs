use super::game_menu::game_menu_button;
use super::join_availability::JoinAvailability;
use super::time_since::time_since;
use crate::backend;
use crate::localization::{tr, tr_format, translatable};
use crate::state::{AppState, JoinedServer, PlayedGame};
use crate::utils::format_playtime;
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

const UNKNOWN_LOCATION: &str = translatable("Location unknown");
const SHORTEST_SHOWN_PLAYTIME: u64 = 60;

#[derive(Clone, Default)]
struct ShownHistory {
    rows: Rc<RefCell<Vec<gtk::Widget>>>,
    ages: Rc<RefCell<Vec<ShownAge>>>,
    expanded_games: Rc<RefCell<HashSet<u64>>>,
    is_outdated: Rc<Cell<bool>>,
}

struct ShownAge {
    row: glib::WeakRef<adw::ExpanderRow>,
    game: PlayedGame,
}

pub fn history_groups(
    state: &AppState,
    join_availability: &JoinAvailability,
) -> [adw::PreferencesGroup; 2] {
    let history_group = adw::PreferencesGroup::builder()
        .title(tr("Recent servers"))
        .description(tr(
            "Go back to a server you've played on. If it's gone, Roblox puts you in another one.",
        ))
        .build();

    let forget_row = adw::ButtonRow::builder()
        .title(tr("Forget all"))
        .tooltip_text(tr("Pinned games stay, without their servers"))
        .css_classes(["destructive-action"])
        .build();
    forget_row.connect_activated(glib::clone!(
        #[weak]
        state,
        move |_| backend::forget_server_history(&state)
    ));
    let forget_group = adw::PreferencesGroup::new();
    forget_group.add(&forget_row);

    let shown = ShownHistory::default();
    shown.is_outdated.set(true);
    let show = glib::clone!(
        #[weak]
        history_group,
        #[weak]
        forget_group,
        #[strong]
        shown,
        #[strong]
        join_availability,
        move |state: &AppState| show_history(
            &history_group,
            &forget_group,
            &shown,
            state,
            &join_availability
        )
    );

    state.connect_properties_notify(
        &["server-history", "show-playtime"],
        glib::clone!(
            #[weak]
            history_group,
            #[strong]
            shown,
            #[strong]
            show,
            move |state| {
                if history_group.is_mapped() {
                    show(state);
                } else {
                    shown.is_outdated.set(true);
                }
            }
        ),
    );
    history_group.connect_map(glib::clone!(
        #[weak]
        state,
        move |_| {
            if shown.is_outdated.get() {
                show(&state);
            } else {
                refresh_ages(&state, &shown.ages.borrow());
            }
        }
    ));

    [history_group, forget_group]
}

fn show_history(
    history_group: &adw::PreferencesGroup,
    forget_group: &adw::PreferencesGroup,
    shown: &ShownHistory,
    state: &AppState,
    join_availability: &JoinAvailability,
) {
    for row in shown.rows.borrow_mut().drain(..) {
        history_group.remove(&row);
    }

    let history = state.server_history();
    let mut ages = Vec::new();
    let rows: Vec<gtk::Widget> = if history.0.is_empty() {
        vec![nothing_played_row().upcast()]
    } else {
        history
            .pinned_first()
            .map(|game| {
                let row = game_row(state, game, join_availability, &shown.expanded_games);
                ages.push(ShownAge {
                    row: row.downgrade(),
                    game: game.clone(),
                });
                row.upcast()
            })
            .collect()
    };

    for row in &rows {
        history_group.add(row);
    }
    forget_group.set_visible(history.has_something_to_forget());
    shown.rows.replace(rows);
    shown.ages.replace(ages);
    shown.is_outdated.set(false);
}

fn refresh_ages(state: &AppState, ages: &[ShownAge]) {
    for age in ages {
        if let Some(row) = age.row.upgrade() {
            row.set_subtitle(&summary_of(state, &age.game));
        }
    }
}

fn summary_of(state: &AppState, game: &PlayedGame) -> String {
    let age = game.last_played_at().map(time_since);
    let playtime = (state.show_playtime() && game.playtime_seconds >= SHORTEST_SHOWN_PLAYTIME)
        .then(|| {
            tr_format!(
                "{time} played",
                time = format_playtime(game.playtime_seconds)
            )
        });
    age.into_iter()
        .chain(playtime)
        .collect::<Vec<_>>()
        .join(" • ")
}

fn nothing_played_row() -> adw::ActionRow {
    adw::ActionRow::builder()
        .title(tr("Nothing here yet"))
        .subtitle(tr("Servers appear once you join a game."))
        .build()
}

fn game_row(
    state: &AppState,
    game: &PlayedGame,
    join_availability: &JoinAvailability,
    expanded_games: &Rc<RefCell<HashSet<u64>>>,
) -> adw::ExpanderRow {
    let row = adw::ExpanderRow::builder()
        .title(game.title())
        .subtitle(summary_of(state, game))
        .use_markup(false)
        .build();
    if game.pinned {
        let pin = gtk::Image::from_icon_name("xb-pin-symbolic");
        pin.set_tooltip_text(Some(tr("Pinned")));
        row.add_prefix(&pin);
    }

    let place_id = game.place_id;
    row.add_suffix(&game_menu_button(state, game));
    let play_button = suffix_button(tr("Play"));
    play_button.add_css_class("suggested-action");
    play_button.connect_clicked(glib::clone!(
        #[weak]
        state,
        move |_| backend::join_game(&state, place_id)
    ));
    join_availability.applies_to(&play_button);
    row.add_suffix(&play_button);

    let Some((last_server, earlier_servers)) = game.servers.split_first() else {
        row.set_enable_expansion(false);
        return row;
    };
    let rejoin_button = rejoin_button(state, place_id, last_server, join_availability);
    rejoin_button.set_tooltip_text(Some(tr("Back to the last server you were in")));
    row.add_suffix(&rejoin_button);
    row.add_row(&server_row(state, place_id, last_server, join_availability));

    let earlier_servers = Cell::new(Some(earlier_servers.to_vec()));
    row.connect_expanded_notify(glib::clone!(
        #[weak]
        state,
        #[strong]
        join_availability,
        #[strong]
        expanded_games,
        move |row| {
            if !row.is_expanded() {
                expanded_games.borrow_mut().remove(&place_id);
                return;
            }
            expanded_games.borrow_mut().insert(place_id);
            for server in earlier_servers.take().into_iter().flatten() {
                row.add_row(&server_row(&state, place_id, &server, &join_availability));
            }
        }
    ));
    let was_expanded = expanded_games.borrow().contains(&place_id);
    row.set_expanded(was_expanded);

    row
}

fn server_row(
    state: &AppState,
    place_id: u64,
    server: &JoinedServer,
    join_availability: &JoinAvailability,
) -> adw::ActionRow {
    let title = server
        .location
        .as_deref()
        .or(server.address.as_deref())
        .unwrap_or(tr(UNKNOWN_LOCATION));
    let row = adw::ActionRow::builder()
        .title(title)
        .subtitle(time_since(server.joined_at))
        .use_markup(false)
        .build();

    row.add_suffix(&rejoin_button(state, place_id, server, join_availability));

    row
}

fn rejoin_button(
    state: &AppState,
    place_id: u64,
    server: &JoinedServer,
    join_availability: &JoinAvailability,
) -> gtk::Button {
    let job_id = server.job_id.clone();
    let rejoin_button = suffix_button(tr("Rejoin"));
    rejoin_button.connect_clicked(glib::clone!(
        #[weak]
        state,
        move |_| backend::rejoin_server(&state, place_id, &job_id)
    ));
    join_availability.applies_to(&rejoin_button);

    rejoin_button
}

fn suffix_button(label: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .valign(gtk::Align::Center)
        .build()
}
