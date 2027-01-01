#[cfg(target_os = "linux")]
use super::android::{
    android_controls_group, android_graphics_group, android_runtime_group, android_window_group,
};
#[cfg(target_os = "linux")]
use super::bound_rows::show_for;
use super::bound_rows::{choice_row, switch_row};
use super::discord_status::discord_group;
#[cfg(target_os = "windows")]
use super::displays::display_group;
#[cfg(target_os = "linux")]
use super::game_mode::game_mode_row;
#[cfg(target_os = "linux")]
use super::gamescope::gamescope_group;
use super::language::language_row;
use super::performance::performance_group;
#[cfg(target_os = "linux")]
use super::rosemary_options::{graphics_group, input_group};
#[cfg(target_os = "linux")]
use super::rosemary_runtime::rosemary_runtime_group;
use super::session::session_group;
use super::support::support_group;
use super::updates::launcher_version_row;
#[cfg(target_os = "linux")]
use super::video_theme::video_theme_rows;
#[cfg(target_os = "linux")]
use super::vkintox::vkintox_group;
#[cfg(target_os = "windows")]
use super::windows_checkup::windows_checkup_group;
#[cfg(target_os = "windows")]
use super::windows_performance::windows_performance_rows;
use crate::localization::tr;
#[cfg(target_os = "linux")]
use crate::state::Runtime;
#[cfg(target_os = "windows")]
use crate::state::Theme;
use crate::state::{AppFont, AppState, LaunchMode};
use adw::prelude::*;

pub fn general_section(state: &AppState) -> gtk::Box {
    let group = adw::PreferencesGroup::builder().title("XylarBlox").build();
    #[cfg(target_os = "windows")]
    group.add(&choice_row::<Theme>(state, "theme", tr("App theme")));
    #[cfg(target_os = "linux")]
    for row in video_theme_rows(state) {
        group.add(&row);
    }
    let font_row = choice_row::<AppFont>(state, "app-font", tr("Font"));
    font_row.set_subtitle(tr(
        "Wide stretches titles and buttons. Works with every theme",
    ));
    group.add(&font_row);
    group.add(&language_row(state));

    let launch_mode_row = choice_row::<LaunchMode>(state, "launch-mode", tr("On startup"));
    launch_mode_row.set_subtitle(tr("The tray icon always brings you back here"));

    let run_in_background_row = switch_row(state, "run-in-background", tr("Stay in the tray"));
    run_in_background_row.set_subtitle(tr("Closing the window leaves XylarBlox running"));

    let advanced_row = switch_row(state, "advanced-settings-visible", tr("Expert options"));
    advanced_row.set_subtitle(tr("Reveals settings that can break things."));

    group.add(&launcher_version_row(state));
    group.add(&launch_mode_row);
    group.add(&run_in_background_row);
    group.add(&advanced_row);

    let performance = performance_group(state);
    #[cfg(target_os = "linux")]
    {
        performance.add(&game_mode_row(state));
        super::android::add_android_cpu_options(&performance, state);
    }
    #[cfg(target_os = "windows")]
    for row in windows_performance_rows(state) {
        performance.add(&row);
    }

    let section = gtk::Box::new(gtk::Orientation::Vertical, 12);
    section.append(&group);
    section.append(&discord_group(state));
    #[cfg(target_os = "linux")]
    add_for(
        Runtime::Rosemary,
        &section,
        &rosemary_runtime_group(state),
        state,
    );
    #[cfg(target_os = "linux")]
    add_for(
        Runtime::Android,
        &section,
        &android_runtime_group(state),
        state,
    );
    #[cfg(target_os = "linux")]
    {
        let yx = adw::PreferencesGroup::builder()
            .title("yx")
            .description(tr("Experimental runtime by yx (usbstarzz-ux), a member of the XylarBlox team. Some Rosemary settings are not supported yet."))
            .build();
        yx.add(&choice_row::<crate::state::Renderer>(
            state,
            "renderer",
            tr("Renderer"),
        ));
        let memory = super::bound_rows::number_row(
            state,
            "video-memory-mb",
            tr("Video memory limit (MiB; 0 = automatic)"),
            0..=65536,
            256,
        );
        yx.add(&memory);
        let (fps, custom_fps) = super::roblox_settings::frame_rate_rows(
            state,
            &[(
                crate::fps::YX_UNLOCKED_FRAME_RATE,
                crate::localization::translatable("Unlimited (9999 FPS)"),
            )],
        );
        yx.add(&fps);
        yx.add(&custom_fps);
        let render_scale = super::bound_rows::number_row(
            state,
            "yx-render-scale",
            tr("Render scale (%)"),
            50..=100,
            5,
        );
        render_scale.set_subtitle(tr(
            "Wayland only. Lower values reduce the number of pixels drawn. Applies on the next launch.",
        ));
        yx.add(&render_scale);
        add_for(Runtime::Yx, &section, &yx, state);
    }
    section.append(&performance);
    #[cfg(target_os = "windows")]
    section.append(&windows_checkup_group(state));
    #[cfg(target_os = "linux")]
    add_for(Runtime::Rosemary, &section, &graphics_group(state), state);
    #[cfg(target_os = "linux")]
    add_for(
        Runtime::Android,
        &section,
        &android_graphics_group(state),
        state,
    );
    #[cfg(target_os = "linux")]
    section.append(&vkintox_group(state));
    #[cfg(target_os = "linux")]
    section.append(&gamescope_group(state));
    #[cfg(target_os = "linux")]
    add_for(Runtime::Rosemary, &section, &input_group(state), state);
    #[cfg(target_os = "linux")]
    add_for(
        Runtime::Android,
        &section,
        &android_window_group(state),
        state,
    );

    #[cfg(target_os = "linux")]
    add_for(
        Runtime::Android,
        &section,
        &android_controls_group(state),
        state,
    );
    section.append(&session_group(state));
    section.append(&support_group(state));
    #[cfg(target_os = "windows")]
    section.append(&display_group());

    section
}

#[cfg(target_os = "linux")]
fn add_for(runtime: Runtime, section: &gtk::Box, group: &adw::PreferencesGroup, state: &AppState) {
    show_for(runtime, group, state);
    section.append(group);
}
