use crate::localization::tr;
use crate::state::{AppState, GamescopePreset, GamescopePresets, GamescopeValues};
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

pub fn gamescope_presets_row(state: &AppState) -> adw::ExpanderRow {
    let expander = adw::ExpanderRow::builder()
        .title(tr("My presets"))
        .expanded(true)
        .build();
    expander.add_row(&save_row(state));

    let shown_rows: Rc<RefCell<Vec<PresetRow>>> = Rc::default();
    state.follow_properties(
        &["gamescope-presets"],
        glib::clone!(
            #[weak]
            expander,
            #[strong]
            shown_rows,
            move |state| {
                for shown in shown_rows.take() {
                    expander.remove(&shown.row);
                }
                let GamescopePresets(presets) = state.gamescope_presets();
                expander.set_subtitle(if presets.is_empty() {
                    tr("Name the settings below to bring them back in one click")
                } else {
                    tr("Click one to use it")
                });
                let rows: Vec<PresetRow> = presets
                    .into_iter()
                    .map(|preset| PresetRow::new(state, preset))
                    .collect();
                rows.iter().for_each(|shown| expander.add_row(&shown.row));
                shown_rows.replace(rows);
                mark_the_one_in_use(&shown_rows.borrow(), state);
            }
        ),
    );
    state.follow_properties(&GamescopeValues::PROPERTIES, move |state| {
        mark_the_one_in_use(&shown_rows.borrow(), state)
    });
    expander
}

struct PresetRow {
    row: adw::ActionRow,
    in_use: gtk::Image,
    values: GamescopeValues,
}

impl PresetRow {
    fn new(state: &AppState, GamescopePreset { name, values }: GamescopePreset) -> Self {
        let in_use = gtk::Image::from_icon_name("xb-check-symbolic");
        in_use.set_tooltip_text(Some(tr("In use")));
        let remove_button = gtk::Button::builder()
            .icon_name("xb-trash-2-symbolic")
            .tooltip_text(tr("Remove this preset"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        let row = adw::ActionRow::builder()
            .title(glib::markup_escape_text(&name))
            .subtitle(values.summary())
            .activatable(true)
            .build();
        row.add_suffix(&in_use);
        row.add_suffix(&remove_button);
        row.connect_activated(glib::clone!(
            #[strong]
            state,
            #[strong]
            values,
            move |_| values.apply_to(&state)
        ));
        remove_button.connect_clicked(glib::clone!(
            #[strong]
            state,
            move |_| {
                let mut presets = state.gamescope_presets();
                presets.remove(&name);
                state.set_gamescope_presets(presets);
            }
        ));
        Self {
            row,
            in_use,
            values,
        }
    }
}

fn mark_the_one_in_use(rows: &[PresetRow], state: &AppState) {
    let current = GamescopeValues::of(state);
    for shown in rows {
        shown.in_use.set_visible(shown.values == current);
    }
}

fn save_row(state: &AppState) -> adw::EntryRow {
    let row = adw::EntryRow::builder()
        .title(tr("Save the current settings as"))
        .show_apply_button(true)
        .build();
    row.connect_apply(glib::clone!(
        #[strong]
        state,
        move |row| {
            let name = row.text().trim().to_owned();
            row.set_text("");
            if name.is_empty() {
                return;
            }
            let mut presets = state.gamescope_presets();
            presets.save(&name, GamescopeValues::of(&state));
            state.set_gamescope_presets(presets);
        }
    ));
    row
}
