use super::bound_rows::{choice_row, number_entry, number_row, switch_row};
use super::gamescope_presets::gamescope_presets_row;
use super::resolution_row::{Resolution, resolution_row};
use crate::backend;
use crate::localization::{tr, translatable};
use crate::state::{AUTOMATIC_SIZE, AppState, GamescopeWindow, Runtime, SHARPEST, Upscaler};
use adw::prelude::*;
use gtk::glib;

const PURPOSE: &str = translatable(
    "Runs Roblox in its own small display that you control. Not used for Studio or VR",
);
const PURPOSE_ON_ANDROID: &str = translatable(
    "Runs Roblox in its own small display that you control. Web pages, such as sign-in or buying Robux, can't open there, so Roblox starts without it until you've signed in",
);
const MISSING: &str = translatable("Needs the gamescope package, which isn't installed");
const EXTRA_OPTIONS_TITLE: &str = translatable("Extra Gamescope options");

const GAME_SIZES: &[Resolution] = &[
    size("540p", 960, 540),
    size("720p", 1280, 720),
    size("900p", 1600, 900),
    size("1080p", 1920, 1080),
    size("1440p", 2560, 1440),
];
const OUTPUT_SIZES: &[Resolution] = &[
    size(translatable("My screen"), AUTOMATIC_SIZE, AUTOMATIC_SIZE),
    size("1080p", 1920, 1080),
    size("1440p", 2560, 1440),
    size("4K", 3840, 2160),
];

const fn size(label: &'static str, width: u32, height: u32) -> Resolution {
    Resolution {
        label,
        width,
        height,
    }
}

pub fn gamescope_group(state: &AppState) -> adw::PreferencesGroup {
    let switch = switch_row(state, "gamescope", tr("Play inside Gamescope"));
    if backend::gamescope_is_installed() {
        state.follow_properties(
            &["runtime"],
            glib::clone!(
                #[weak]
                switch,
                move |state| {
                    switch.set_subtitle(tr(match state.runtime() {
                        Runtime::Rosemary => PURPOSE,
                        Runtime::Android => PURPOSE_ON_ANDROID,
                        Runtime::Yx => "Not available in yx experimental mode",
                    }))
                }
            ),
        );
    } else {
        switch.set_subtitle(tr(MISSING));
        switch.set_sensitive(state.gamescope());
    }

    let presets_row = gamescope_presets_row(state);
    let motion = number_row(
        state,
        "gamescope-motion-blur",
        tr("Motion blur"),
        0..=crate::state::MAX_MOTION_BLUR,
        10,
    );
    state.follow_properties(&["gamescope", "gamescope-extra-options"], glib::clone!(
        #[weak]
        motion,
        move |state| {
            let custom = backend::gamescope_has_custom_effect(&state.gamescope_extra_options());
            motion.set_visible(state.gamescope());
            motion.set_sensitive(!custom);
            motion.set_subtitle(if custom {
                tr("Your custom Gamescope effect takes priority.")
            } else {
                tr("hypr-motionblur by s1mpl3d · 0% off · 100% normal · Requires ReShade FX support in Gamescope")
            });
        }
    ));
    let window_row = choice_row::<GamescopeWindow>(state, "gamescope-window", tr("Window type"));
    window_row.set_subtitle(tr(
        "Super+F switches while playing, unless your desktop uses it",
    ));

    let upscaling_row = switch_row(state, "gamescope-upscaling", tr("Upscaling"));
    upscaling_row.set_subtitle(tr(
        "Roblox draws at one size and Gamescope shows it at another",
    ));
    let upscaler_row = choice_row::<Upscaler>(state, "gamescope-upscaler", tr("Upscale method"));
    let sharpness_row = number_row(
        state,
        "gamescope-sharpness",
        tr("Sharpness"),
        0..=SHARPEST,
        1,
    );
    let screen_size = backend::screen_size()
        .map(|(width, height)| [width.to_string(), height.to_string()])
        .unwrap_or_default();
    let [screen_width, screen_height] = &screen_size;
    let game_size_row = resolution_row(
        state,
        tr("Game resolution"),
        ["gamescope-game-width", "gamescope-game-height"],
        [screen_width, screen_height],
        GAME_SIZES,
    );
    game_size_row.set_subtitle(tr("What Roblox draws. Lower is faster"));
    let output_size_row = resolution_row(
        state,
        tr("Upscale resolution"),
        ["gamescope-output-width", "gamescope-output-height"],
        [screen_width, screen_height],
        OUTPUT_SIZES,
    );
    output_size_row.set_subtitle(tr("What you see. Empty follows your screen"));

    let limiter_row = switch_row(state, "gamescope-limits-fps", tr("FPS limiter"));
    let limit_row = fps_row(
        state,
        "gamescope-fps-limit",
        tr("FPS while playing"),
        tr("Screen rate"),
    );
    let unfocused_limit_row = fps_row(
        state,
        "gamescope-unfocused-fps-limit",
        tr("FPS in the background"),
        tr("Same"),
    );

    let free_mouse_row = switch_row(
        state,
        "gamescope-frees-mouse",
        tr("Let the mouse leave the game"),
    );
    free_mouse_row.set_subtitle(tr(
        "For a second screen. The camera and shift lock can jump",
    ));
    let adaptive_sync_row = switch_row(state, "gamescope-adaptive-sync", tr("Adaptive sync (VRR)"));
    adaptive_sync_row.set_subtitle(tr("Needs a screen and a desktop that support it"));
    let touchpad_row = switch_row(
        state,
        "gamescope-scrolls-with-touchpad",
        tr("Scroll with the touchpad"),
    );
    touchpad_row.set_subtitle(tr("The picture can tear while the camera moves"));
    let must_choose_scrolling = backend::gamescope_needs_the_tearing_backend_to_scroll();
    let extra_options_row = extra_options_row(state);

    let group = adw::PreferencesGroup::builder()
        .title("Gamescope")
        .description(tr("Changes apply the next time Roblox starts."))
        .build();
    group.add(&switch);

    let always: [gtk::Widget; 7] = [
        presets_row.upcast(),
        window_row.upcast(),
        upscaling_row.upcast(),
        limiter_row.upcast(),
        free_mouse_row.upcast(),
        adaptive_sync_row.upcast(),
        extra_options_row.upcast(),
    ];
    let upscaling: [gtk::Widget; 3] = [
        upscaler_row.upcast(),
        game_size_row.upcast(),
        output_size_row.upcast(),
    ];
    let limiter: [gtk::Widget; 2] = [limit_row.upcast(), unfocused_limit_row.upcast()];

    let [
        presets,
        window,
        upscaling_switch,
        limiter_switch,
        grab,
        adaptive_sync,
        extra,
    ] = &always;
    let [method, game_size, output_size] = &upscaling;
    group.add(presets);
    group.add(window);
    group.add(&motion);
    group.add(upscaling_switch);
    group.add(method);
    group.add(&sharpness_row);
    group.add(game_size);
    group.add(output_size);
    group.add(limiter_switch);
    limiter.iter().for_each(|row| group.add(row));
    group.add(grab);
    group.add(adaptive_sync);
    group.add(&touchpad_row);
    group.add(extra);

    state.follow_properties(
        &[
            "gamescope",
            "gamescope-upscaling",
            "gamescope-upscaler",
            "gamescope-limits-fps",
        ],
        move |state| {
            let on = state.gamescope();
            let upscales = on && state.gamescope_upscaling();
            let limits = on && state.gamescope_limits_fps();
            always.iter().for_each(|row| row.set_visible(on));
            touchpad_row.set_visible(on && must_choose_scrolling);
            upscaling.iter().for_each(|row| row.set_visible(upscales));
            sharpness_row.set_visible(upscales && state.gamescope_upscaler().can_sharpen());
            limiter.iter().for_each(|row| row.set_visible(limits));
        },
    );
    group
}

fn fps_row(state: &AppState, property: &str, title: &str, when_empty: &str) -> adw::ActionRow {
    let row = adw::ActionRow::builder().title(title).build();
    row.add_suffix(&number_entry(state, property, when_empty));
    row
}

fn extra_options_row(state: &AppState) -> adw::EntryRow {
    let row = adw::EntryRow::builder()
        .title(tr(EXTRA_OPTIONS_TITLE))
        .build();
    state
        .bind_property("gamescope-extra-options", &row, "text")
        .bidirectional()
        .sync_create()
        .build();
    state.follow_properties(
        &["gamescope-extra-options"],
        glib::clone!(
            #[weak]
            row,
            move |state| {
                match backend::gamescope_options_problem(&state.gamescope_extra_options()) {
                    Some(problem) => {
                        row.add_css_class("error");
                        row.set_title(&problem);
                    }
                    None => {
                        row.remove_css_class("error");
                        row.set_title(tr(EXTRA_OPTIONS_TITLE));
                    }
                }
            }
        ),
    );
    row
}
