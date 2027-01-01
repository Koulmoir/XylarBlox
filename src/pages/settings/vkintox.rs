use super::bound_rows::{number_row, switch_row};
use crate::backend;
use crate::localization::{tr, tr_format, translatable};
use crate::state::{AndroidGraphics, AppState, Client, Renderer, Runtime};
use crate::utils::path_for_display;
use adw::prelude::*;
use gtk::glib;

const HIGHEST_SHARPNESS: u32 = 100;
const SHARPNESS_STEP: u32 = 5;
const WHAT_IT_DOES: &str =
    translatable("Sharpens and smooths the finished picture using SweetFX shaders.");

pub fn vkintox_group(state: &AppState) -> adw::PreferencesGroup {
    let enable = switch_row(state, "vkbasalt", tr("Use VKIntox"));
    let sharpness = number_row(
        state,
        "vkbasalt-sharpness",
        tr("Sharpness (%)"),
        0..=HIGHEST_SHARPNESS,
        SHARPNESS_STEP,
    );
    let antialiasing = switch_row(state, "vkbasalt-antialiasing", tr("Smooth jagged edges"));
    antialiasing.set_subtitle(tr("SMAA, before the sharpening"));

    let own_configuration = backend::vkintox_configuration_file();
    let group = adw::PreferencesGroup::builder()
        .title(tr("Shaders"))
        .description(tr(WHAT_IT_DOES))
        .build();
    group.add(&enable);
    if own_configuration.is_file() {
        enable.set_tooltip_text(Some(&tr_format!(
            "Using your own effects from {file}",
            file = path_for_display(&own_configuration)
        )));
    } else {
        group.add(&sharpness);
        group.add(&antialiasing);
    }

    state.follow_properties(
        &[
            "renderer",
            "available-gpus",
            "vr",
            "vkbasalt",
            "runtime",
            "android-graphics",
        ],
        glib::clone!(
            #[weak]
            enable,
            #[weak]
            sharpness,
            #[weak]
            antialiasing,
            move |state| {
                let problem = problem(state);
                enable.set_subtitle(problem.unwrap_or_else(|| what_it_works_with(state)));
                enable.set_sensitive(problem.is_none() || state.vkbasalt());
                for row in [
                    sharpness.upcast_ref::<gtk::Widget>(),
                    antialiasing.upcast_ref(),
                ] {
                    row.set_sensitive(problem.is_none() && state.vkbasalt());
                }
            }
        ),
    );
    group
}

fn what_it_works_with(state: &AppState) -> &'static str {
    match state.runtime() {
        Runtime::Rosemary => tr("Works with the Metal renderer"),
        Runtime::Android => tr("Works with Vulkan"),
        Runtime::Yx => tr("Not available in yx experimental mode"),
    }
}

fn problem(state: &AppState) -> Option<&'static str> {
    if state.runtime() == Runtime::Yx {
        Some(tr("Not available in yx experimental mode"))
    } else if !backend::vkintox_is_installed() {
        Some(tr("Install VKIntox and the SweetFX shader package first"))
    } else if state.runtime() == Runtime::Android {
        (state.android_graphics() == AndroidGraphics::OpenGlEs)
            .then(|| tr("Needs Vulkan, chosen under Graphics"))
    } else if state.vr() || backend::renderer_for(state, Client::Player) == Renderer::OpenGl {
        Some(tr("Needs the Metal renderer, chosen under Graphics"))
    } else {
        None
    }
}
