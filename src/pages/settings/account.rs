use super::bound_rows::show_for;
use crate::backend;
use crate::localization::{tr, tr_format};
use crate::state::{AppState, MAIN_ACCOUNT, Runtime, XYLARBLOX_PREFIX};
use adw::prelude::*;
use gtk::glib;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const CANCEL_RESPONSE: &str = "cancel";
const REMOVE_RESPONSE: &str = "remove";
const SIGN_OUT_RESPONSE: &str = "sign-out";
const PROPERTIES_THAT_DECIDE_SIGN_OUT: [&str; 5] = [
    "signed-in",
    "signed-in-on-android",
    "encrypt-session",
    "runtime",
    "running",
];

pub fn account_group(state: &AppState) -> adw::PreferencesGroup {
    let sign_out_button = gtk::Button::builder()
        .label(tr("Sign out"))
        .css_classes(["destructive-action"])
        .valign(gtk::Align::Center)
        .build();
    sign_out_button.connect_clicked(glib::clone!(
        #[strong]
        state,
        move |button| confirm_sign_out(button, &state)
    ));

    let row = adw::ActionRow::builder()
        .title(tr("Roblox account"))
        .build();
    row.add_suffix(&sign_out_button);
    state.follow_properties(
        &PROPERTIES_THAT_DECIDE_SIGN_OUT,
        glib::clone!(
            #[weak]
            row,
            #[weak]
            sign_out_button,
            move |state| show_account(&row, &sign_out_button, state)
        ),
    );

    let group = adw::PreferencesGroup::builder()
        .title(tr("Account"))
        .build();
    group.add(&row);
    let new_account_row = new_account_row(state);
    show_for(Runtime::Rosemary, &new_account_row, state);
    group.add(&account_choice_row(state));
    group.add(&new_account_row);
    group.add(&remove_account_row(state));
    group.add(&accounts_beside_row(state));
    group
}

fn accounts_beside_row(state: &AppState) -> adw::ExpanderRow {
    let expander = adw::ExpanderRow::builder()
        .title(tr("Play side by side"))
        .subtitle(tr(
            "Start Roblox, then open your other accounts in windows of their own",
        ))
        .build();
    let shown = Rc::new(RefCell::new(Vec::<adw::ActionRow>::new()));
    state.follow_properties(
        &[
            "account",
            "other-accounts",
            "accounts-playing-beside",
            "running",
            "player-stopping",
            "busy",
            "prefix",
            "runtime",
        ],
        glib::clone!(
            #[weak]
            expander,
            move |state| {
                for row in shown.take() {
                    expander.remove(&row);
                }
                let rows: Vec<adw::ActionRow> = backend::accounts_beside(state)
                    .iter()
                    .map(|account| account_beside_row(state, account))
                    .collect();
                for row in &rows {
                    expander.add_row(row);
                }
                expander.set_visible(
                    !rows.is_empty() && state.prefix() == XYLARBLOX_PREFIX && has_accounts(state),
                );
                shown.replace(rows);
            }
        ),
    );
    expander
}

fn account_beside_row(state: &AppState, account: &str) -> adw::ActionRow {
    let is_open = state
        .accounts_playing_beside()
        .iter()
        .any(|open| open == account);
    let button = gtk::Button::builder()
        .label(if is_open { tr("Close") } else { tr("Open") })
        .valign(gtk::Align::Center)
        .sensitive(is_open || backend::can_play_beside(state))
        .build();
    let name = account.to_owned();
    button.connect_clicked(glib::clone!(
        #[strong]
        state,
        move |button| {
            button.set_sensitive(false);
            if is_open {
                backend::stop_playing_beside(&name);
            } else {
                backend::play_beside(&state, &name);
            }
        }
    ));
    let row = adw::ActionRow::builder()
        .title(account)
        .use_markup(false)
        .build();
    row.add_suffix(&button);
    row
}

fn account_choice_row(state: &AppState) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .title(tr("Play as"))
        .subtitle(tr("Each account keeps its own sign-in"))
        .build();
    let is_refreshing = Rc::new(Cell::new(false));
    row.connect_selected_notify(glib::clone!(
        #[strong]
        state,
        #[strong]
        is_refreshing,
        move |row| {
            if is_refreshing.get() {
                return;
            }
            if let Some(name) = backend::account_names(&state).get(row.selected() as usize) {
                backend::switch_account(&state, name);
            }
        }
    ));
    state.follow_properties(
        &["account", "other-accounts", "running", "prefix", "runtime"],
        glib::clone!(
            #[weak]
            row,
            move |state| {
                let names = backend::account_names(state);
                let labels: Vec<&str> = names.iter().map(String::as_str).collect();
                let current = names.iter().position(|name| *name == state.account());
                is_refreshing.set(true);
                row.set_model(Some(&gtk::StringList::new(&labels)));
                row.set_selected(current.map_or(gtk::INVALID_LIST_POSITION, |at| at as u32));
                is_refreshing.set(false);
                row.set_visible(names.len() > 1 && has_accounts(state));
                row.set_sensitive(can_change_accounts(state));
            }
        ),
    );
    row
}

fn new_account_row(state: &AppState) -> adw::EntryRow {
    let row = adw::EntryRow::builder()
        .title(tr("Add another account, with a name only you see"))
        .show_apply_button(true)
        .build();
    row.connect_apply(glib::clone!(
        #[strong]
        state,
        move |row| {
            let name = row.text();
            row.set_text("");
            backend::add_account(&state, &name);
        }
    ));
    state.follow_properties(
        &["running", "prefix"],
        glib::clone!(
            #[weak]
            row,
            move |state| row.set_sensitive(can_change_accounts(state))
        ),
    );
    row
}

fn remove_account_row(state: &AppState) -> adw::ButtonRow {
    let row = adw::ButtonRow::new();
    row.add_css_class("destructive-action");
    row.connect_activated(glib::clone!(
        #[strong]
        state,
        move |row| confirm_removal(row, &state)
    ));
    state.follow_properties(
        &["account", "running", "prefix", "runtime"],
        glib::clone!(
            #[weak]
            row,
            move |state| {
                row.set_title(&tr_format!("Remove {account}", account = state.account()));
                row.set_visible(state.account() != MAIN_ACCOUNT && has_accounts(state));
                row.set_sensitive(can_change_accounts(state));
            }
        ),
    );
    row
}

fn has_accounts(state: &AppState) -> bool {
    state.runtime() == Runtime::Rosemary
}

fn can_change_accounts(state: &AppState) -> bool {
    !state.running() && state.prefix() == XYLARBLOX_PREFIX
}

fn confirm_removal(row: &adw::ButtonRow, state: &AppState) {
    let dialog = adw::AlertDialog::builder()
        .heading(tr_format!("Remove {account}?", account = state.account()))
        .body(tr(
            "Its saved session is erased from this computer. The Roblox account itself stays.",
        ))
        .build();
    dialog.add_response(CANCEL_RESPONSE, tr("Cancel"));
    dialog.add_response(REMOVE_RESPONSE, tr("Remove"));
    dialog.set_response_appearance(REMOVE_RESPONSE, adw::ResponseAppearance::Destructive);
    dialog.set_close_response(CANCEL_RESPONSE);
    dialog.connect_response(
        Some(REMOVE_RESPONSE),
        glib::clone!(
            #[strong]
            state,
            move |_, _| backend::remove_current_account(&state)
        ),
    );
    dialog.present(Some(row));
}

fn show_account(row: &adw::ActionRow, sign_out_button: &gtk::Button, state: &AppState) {
    let plays_on_android = state.runtime() == Runtime::Android;
    let signed_in = if plays_on_android {
        state.signed_in_on_android()
    } else {
        state.signed_in()
    };
    row.set_subtitle(if signed_in {
        tr("You're signed in. The session never leaves this computer")
    } else if plays_on_android && !state.encrypt_session() {
        tr("The Android runtime keeps this sign-in. Sign out from inside Roblox")
    } else {
        tr("Signed out")
    });
    sign_out_button.set_sensitive(signed_in && !state.running());
}

fn confirm_sign_out(button: &gtk::Button, state: &AppState) {
    let dialog = adw::AlertDialog::builder()
        .heading(tr("Leave your Roblox account?"))
        .body(tr(
            "The saved session is erased, so Roblox asks you to sign in next time.",
        ))
        .build();
    dialog.add_response(CANCEL_RESPONSE, tr("Cancel"));
    dialog.add_response(SIGN_OUT_RESPONSE, tr("Sign out"));
    dialog.set_response_appearance(SIGN_OUT_RESPONSE, adw::ResponseAppearance::Destructive);
    dialog.set_close_response(CANCEL_RESPONSE);

    dialog.connect_response(
        Some(SIGN_OUT_RESPONSE),
        glib::clone!(
            #[strong]
            state,
            move |_, _| backend::sign_out(&state)
        ),
    );
    dialog.present(Some(button));
}
