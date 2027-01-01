use super::{compat, engine, roblox, web_helpers};
use crate::backend::fast_flags::{FRAME_RATE_FLAG, with_frame_rate, write_if_changed};
use crate::backend::{accounts, gamescope, gpus, launch, mangohud, paths, session_vault, vkintox};
use crate::localization::tr;
use crate::settings_file;
use crate::state::{
    AndroidFramePacing, AndroidGraphics, AppState, FastFlagValue, FastFlags, RobloxSetting,
    SettingValue,
};
use gtk::prelude::*;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Component, PathBuf};
use std::process::Command;

const PROFILE_NAME: &str = "default";
const MANGOHUD_VARIABLE: &str = "MANGOHUD";
const PRELOAD_VARIABLE: &str = "LD_PRELOAD";
const ENGINE_NAME: &str = "xylarblox";

const OPENGL_ON_THE_DISPLAY_OF_GAMESCOPE: [&str; 2] = ["EGL_PLATFORM", "x11"];
const FRAME_SPACING: &str = "XYLARBLOX_ANDROID_FRAME_SPACING";
const FRAME_RATE_SETTING: RobloxSetting = RobloxSetting::integer("FramerateCap");
const EDGE_SMOOTHING_FLAG: &str = "FIntDebugForceMSAASamples";
const WITHOUT_EDGE_SMOOTHING: i64 = 1;
const QUALITY_FLAG: &str = "DFIntDebugFRMQualityLevelOverride";
const LIGHTER_QUALITY: i64 = 3;
const FRAMES_AHEAD: &str = "XYLARBLOX_ANDROID_FRAMES_AHEAD";
const OPENGL_OVERLAY: &str = "XYLARBLOX_ANDROID_GL_OVERLAY";
const FLAGS_FILE: &str = "flags.json";
const SETTINGS_FOLDER_INSIDE_PROFILE: &str = "data/files/appData";
const GAME_LOG_ANNOUNCEMENT: &str = "the engine's own log is ";
const RUNS_UNTIL_CLOSED: &str = "0";
const FULL_RENDER_SCALE: u32 = 100;
const VARIABLES_ONLY_ROSEMARY_READS: &str = "ROSEMARY_";
const LINK_PREFIXES: [&str; 2] = ["roblox:", "roblox-player:"];

pub fn profile_directory(account: &str) -> PathBuf {
    profiles_directory().join(profile_name(account))
}

fn profile_name(account: &str) -> String {
    if accounts::is_main_profile(account) {
        PROFILE_NAME.to_owned()
    } else {
        accounts::profile_slug(account)
    }
}

fn profiles_directory() -> PathBuf {
    paths::android_directory().join("profiles")
}

pub fn game_log_named_in(output: &str, account: &str) -> Option<PathBuf> {
    let (_, path) = output
        .lines()
        .find_map(|line| line.split_once(GAME_LOG_ANNOUNCEMENT))?;
    let path = PathBuf::from(path.trim());
    if path.components().any(|part| part == Component::ParentDir) {
        return None;
    }
    let profile = profile_name(account);
    [
        profile_directory(account),
        session_vault::android_profiles_in_memory(account).join(profile),
    ]
    .iter()
    .any(|profiles| path.starts_with(profiles))
    .then_some(path)
}

pub fn settings_file(account: &str) -> Option<PathBuf> {
    settings_file::newest_in(&profile_directory(account).join(SETTINGS_FOLDER_INSIDE_PROFILE))
}

pub const PRIVACY_PROPERTIES_IT_IGNORES: [&str; 10] = [
    "isolate-files",
    "block-microphone",
    "notify-microphone",
    "private-clipboard",
    "hide-computer-name",
    "block-telemetry",
    "block-voice-chat",
    "block-local-network",
    "blocked-hosts",
    "sign-out-after-playing",
];

pub fn privacy_options_it_ignores(state: &AppState) -> Vec<&'static str> {
    [
        (state.isolate_files(), "Hide my files from Roblox"),
        (state.block_microphone(), "Block my microphone"),
        (state.notify_microphone(), "Tell me when the mic is on"),
        (state.private_clipboard(), "Keep my clipboard private"),
        (state.hide_computer_name(), "Hide my computer's name"),
        (state.block_telemetry(), "Stop telemetry"),
        (state.block_voice_chat(), "Turn off voice chat"),
        (
            state.block_local_network(),
            "Keep Roblox off my home network",
        ),
        (
            !state.blocked_hosts().is_empty(),
            "Also block these addresses, separated by commas",
        ),
        (state.sign_out_after_playing(), "Sign out after playing"),
    ]
    .into_iter()
    .filter(|(is_on, _)| *is_on)
    .map(|(_, title)| tr(title))
    .collect()
}

pub fn start(state: &AppState, helpers: &[OsString], link: Option<&str>) -> anyhow::Result<()> {
    let (command, overlay) = command_for(state, &state.android_account(), helpers, link)?;
    launch::run_android(state, command, &description_of(state), overlay)
}

pub fn command_for(
    state: &AppState,
    account: &str,
    helpers: &[OsString],
    link: Option<&str>,
) -> anyhow::Result<(Command, Option<tempfile::TempDir>)> {
    let profile = profile_directory(account);
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&profile)?;
    let flags = flags_for_account(state, account);
    write_if_changed(&profile.join(FLAGS_FILE), &flags)?;

    let mut words: Vec<OsString> = launch::launch_wrapper_words(&state.launch_wrapper())?
        .into_iter()
        .map(OsString::from)
        .collect();
    let inside_gamescope = gamescope::is_used_for_android_account(state, account);
    if inside_gamescope {
        words.extend(gamescope::command_words_on_android(state)?);
    }
    words.extend_from_slice(helpers);
    let mut environment = environment_of_the_engine();
    if state.android_graphics() != AndroidGraphics::OpenGlEs {
        environment.extend(
            vkintox::environment(state)?
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value)),
        );
    }
    if let Some(variable) = state
        .environment_variables()
        .enabled()
        .find(|variable| variable.name == PRELOAD_VARIABLE)
    {
        environment.push((variable.name.clone(), variable.value.clone()));
    }
    if inside_gamescope {
        environment.push(OPENGL_ON_THE_DISPLAY_OF_GAMESCOPE.map(str::to_owned).into());
    }
    let mut command = launch::command_through(&words, &engine::program(), environment);
    launch::drop_variables_only_xylarblox_needs(&mut command);
    command
        .arg("--lib-dir")
        .arg(roblox::libraries())
        .arg("--apk")
        .arg(roblox::apk())
        .args(["--host-libc", "--game-activity"])
        .args([
            "--run",
            RUNS_UNTIL_CLOSED,
            "--profile",
            &profile_name(account),
        ]);
    if let Some(link) = link.filter(|link| is_roblox_link(link)) {
        command.args(["--join-url", link]);
    }
    let mut settings = Vec::new();
    if let Some(milliseconds) = frame_spacing(state, &flags, compat::inherited(FRAME_SPACING)) {
        settings.push((FRAME_SPACING.to_owned(), milliseconds.to_owned()));
    }
    settings.extend(environment_for_account(state, account, inside_gamescope)?);
    if !inside_gamescope {
        settings.extend(overlay_inside_roblox(state, mangohud_can_find_a_keyboard()));
    }
    compat::configure(&mut command, settings);
    command.env("XYLARBLOX_ANDROID_TITLE", crate::APP_TITLE);
    let overlay = if command
        .get_envs()
        .any(|(name, _)| name == "XYLARBLOX_ANDROID_OVERLAY")
    {
        None
    } else {
        let options = crate::backend::mods::ModSettings::of(state);
        crate::backend::mods::prepare_android(&options, &roblox::apk())?
    };
    if let Some(overlay) = &overlay {
        command.env("XYLARBLOX_ANDROID_OVERLAY", overlay.path());
    }
    Ok((command, overlay))
}

fn overlay_inside_roblox(state: &AppState, has_keyboard: bool) -> Vec<(String, String)> {
    if !state.android_mangohud() || !has_keyboard {
        return Vec::new();
    }
    let mut environment = vec![(MANGOHUD_VARIABLE.to_owned(), "1".to_owned())];
    if state.android_graphics() == AndroidGraphics::OpenGlEs
        && let Some(overlay) = mangohud::opengl_overlay()
    {
        environment.push((OPENGL_OVERLAY.to_owned(), overlay.display().to_string()));
    }
    environment
}

fn mangohud_can_find_a_keyboard() -> bool {
    gtk::gdk::Display::default()
        .and_then(|display| display.default_seat())
        .is_some_and(|seat| {
            seat.capabilities()
                .contains(gtk::gdk::SeatCapabilities::KEYBOARD)
        })
}

fn frame_spacing(state: &AppState, flags: &FastFlags, inherited: bool) -> Option<&'static str> {
    (state.android_even_frames()
        && !inherited
        && state.supports_even_frames()
        && flags.get(FRAME_RATE_FLAG) == Some(FastFlagValue::Number(60)))
    .then_some("4")
}

fn flags_for_account(state: &AppState, account: &str) -> FastFlags {
    let flags = with_edge_smoothing(state.android_fast_flags(), state.android_edge_smoothing());
    let flags = with_lighter_graphics(flags, state.android_lighter_graphics());
    let flags =
        crate::backend::performance::with_android_textures(flags, state.android_sharp_textures());
    with_frame_rate(flags, saved_frame_rate(account))
}

fn saved_frame_rate(account: &str) -> Option<i64> {
    match settings_file::load(&settings_file(account)?).get(FRAME_RATE_SETTING) {
        Some(SettingValue::Integer(frame_rate)) => Some(frame_rate),
        _ => None,
    }
}

fn with_edge_smoothing(flags: FastFlags, smooth: bool) -> FastFlags {
    if smooth || flags.get(EDGE_SMOOTHING_FLAG).is_some() {
        return flags;
    }
    flags.with(
        EDGE_SMOOTHING_FLAG,
        Some(FastFlagValue::Number(WITHOUT_EDGE_SMOOTHING)),
    )
}

fn with_lighter_graphics(flags: FastFlags, lighter: bool) -> FastFlags {
    if !lighter || flags.get(QUALITY_FLAG).is_some() {
        return flags;
    }
    flags.with(QUALITY_FLAG, Some(FastFlagValue::Number(LIGHTER_QUALITY)))
}

fn is_roblox_link(link: &str) -> bool {
    let scheme_is_known = LINK_PREFIXES
        .iter()
        .any(|prefix| link.to_ascii_lowercase().starts_with(prefix));
    scheme_is_known && link.bytes().all(|byte| byte.is_ascii_graphic())
}

fn description_of(state: &AppState) -> String {
    format!(
        "{} Android runtime {}, Roblox {}, FPS cap {:?}, frame pacing {:?}, render scale {}%",
        crate::APP_TITLE,
        super::installed_engine_version().unwrap_or_default(),
        super::installed_roblox_version().unwrap_or_default(),
        saved_frame_rate(&state.android_account()),
        state.android_frame_pacing(),
        state.android_render_scale()
    )
}

fn environment_of_the_engine() -> Vec<(String, String)> {
    let cache = (
        "XDG_CACHE_HOME".to_owned(),
        paths::android_cache_directory().display().to_string(),
    );
    if engine::local_directory().is_some() {
        return vec![cache];
    }
    let engine = engine::directory();
    let inside = |path: &str| engine.join(path).display().to_string();
    let system_data = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|directories| !directories.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    [
        ("LD_LIBRARY_PATH", inside("usr/lib")),
        ("GSETTINGS_SCHEMA_DIR", inside("usr/share/glib-2.0/schemas")),
        ("GIO_EXTRA_MODULES", inside("usr/lib/gio/modules")),
        (
            "WEBKIT_INJECTED_BUNDLE_PATH",
            web_helpers::injected_bundle(&engine).display().to_string(),
        ),
        (
            "XDG_DATA_DIRS",
            format!("{}:{system_data}", inside("usr/share")),
        ),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_owned(), value))
    .chain([cache])
    .collect()
}

#[cfg(test)]
fn environment_chosen_in(
    state: &AppState,
    inside_gamescope: bool,
) -> anyhow::Result<Vec<(String, String)>> {
    environment_for_account(state, &state.android_account(), inside_gamescope)
}

fn environment_for_account(
    state: &AppState,
    account: &str,
    inside_gamescope: bool,
) -> anyhow::Result<Vec<(String, String)>> {
    let gamescope_limits_fps = inside_gamescope && state.gamescope_limits_fps();
    let folder = paths::android_directory();
    let in_folder = |name: &str| folder.join(name).display().to_string();
    let on_or_off = |is_on: bool| if is_on { "1" } else { "0" }.to_owned();
    let mut environment = vec![
        (
            "XYLARBLOX_ANDROID_PROFILE_ROOT",
            if state.encrypt_session() {
                session_vault::android_profiles_in_memory(account)
            } else {
                profiles_directory()
            }
            .display()
            .to_string(),
        ),
        (
            "XYLARBLOX_ANDROID_SHELL_CONFIG",
            in_folder("engine-settings.json"),
        ),
        ("XYLARBLOX_ANDROID_PLUGIN_DIR", in_folder("plugins")),
        (
            "XYLARBLOX_ANDROID_SECRET_STORE",
            if state.encrypt_session() || !accounts::is_main_profile(account) {
                "file"
            } else {
                "auto"
            }
            .to_owned(),
        ),
        (MANGOHUD_VARIABLE, on_or_off(false)),
        ("XYLARBLOX_ANDROID_BRAND", ENGINE_NAME.to_owned()),
        (
            "XYLARBLOX_ANDROID_GAMEMODE",
            if state.game_mode()
                && state.android_auto_gamemode()
                && super::supports_android_gamemode_guard(&state.android_engine_version())
            {
                "auto".to_owned()
            } else {
                on_or_off(state.game_mode())
            },
        ),
        (
            "XYLARBLOX_ANDROID_GAMEPAD",
            on_or_off(state.android_gamepad()),
        ),
    ];
    let gpu = state.gpu();
    let chosen = [
        (
            "XYLARBLOX_ANDROID_PRESENT_MODE",
            if gamescope_limits_fps {
                AndroidFramePacing::VSync
            } else {
                state.android_frame_pacing()
            }
            .engine_value(),
        ),
        (
            FRAMES_AHEAD,
            (state.android_low_delay() && state.android_graphics() != AndroidGraphics::OpenGlEs)
                .then_some("0"),
        ),
        (
            "XYLARBLOX_ANDROID_GRAPHICS",
            state.android_graphics().engine_value(),
        ),
        (
            "XYLARBLOX_ANDROID_AUDIO_LATENCY",
            state.android_sound_delay().engine_value(),
        ),
        (
            "XYLARBLOX_ANDROID_TITLE_BAR",
            state.android_title_bar().engine_value(),
        ),
        (
            "XYLARBLOX_ANDROID_THROTTLE",
            state.android_background().engine_value(),
        ),
        ("XYLARBLOX_ANDROID_GPU", gpus::device_select_value(&gpu)),
    ];
    environment.extend(
        chosen
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?.to_owned()))),
    );
    if state.android_graphics() != AndroidGraphics::Vulkan && !gamescope_limits_fps {
        let sync = state.android_gl_vsync();
        environment.push(("vblank_mode", if sync { "3" } else { "0" }.to_owned()));
        environment.push(("__GL_SYNC_TO_VBLANK", on_or_off(sync)));
    }
    if !inside_gamescope && state.android_fullscreen() {
        environment.push(("XYLARBLOX_ANDROID_FULLSCREEN", on_or_off(true)));
    } else if !inside_gamescope && state.android_custom_size() {
        let width = state.android_width().clamp(320, 8192);
        let height = state.android_height().clamp(240, 8192);
        environment.push(("XYLARBLOX_ANDROID_RESOLUTION", format!("{width}x{height}")));
    }
    if state.android_custom_density() {
        let scale = f64::from(state.android_density().clamp(50, 400)) / 100.0;
        environment.push(("XYLARBLOX_ANDROID_DPI_SCALE", scale.to_string()));
    }
    let speed = state.android_wheel_speed();
    if state.android_reverse_scroll() || !matches!(speed, 0 | 100) {
        let sign = if state.android_reverse_scroll() {
            -1.0
        } else {
            1.0
        };
        let percent = if speed == 0 {
            100
        } else {
            speed.clamp(10, 500)
        };
        environment.push((
            "XYLARBLOX_ANDROID_WHEEL_SCALE",
            (sign * f64::from(percent) / 100.0).to_string(),
        ));
    }
    if !state.android_drag_lock() {
        environment.push(("XYLARBLOX_ANDROID_NO_DRAG_LOCK", on_or_off(true)));
    } else {
        environment.push(("XYLARBLOX_ANDROID_DRAG_LOCK", on_or_off(true)));
    }
    if state.android_worker_nice() > 0 {
        environment.push((
            "XYLARBLOX_ANDROID_WORKER_NICE",
            state.android_worker_nice().min(10).to_string(),
        ));
    }
    if inside_gamescope {
        let (name, value) = gamescope::HIDDEN_CURSOR_LETS_IT_LOCK_THE_MOUSE;
        environment.extend([
            (name, value.to_owned()),
            ("XYLARBLOX_ANDROID_FULLSCREEN", on_or_off(true)),
        ]);
    }
    if state.android_render_scale() != FULL_RENDER_SCALE {
        environment.push((
            "XYLARBLOX_ANDROID_RENDER_SCALE",
            format!("{}%", state.android_render_scale()),
        ));
    }
    environment.extend(
        launch::tuning(state)
            .environment()
            .into_iter()
            .filter(|(name, _)| !name.starts_with(VARIABLES_ONLY_ROSEMARY_READS)),
    );

    let mut environment: Vec<(String, String)> = environment
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    environment.extend(
        state
            .environment_variables()
            .enabled()
            .map(|variable| (variable.name.clone(), variable.value.clone())),
    );
    Ok(environment)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::glib;

    fn value_of(state: &AppState, name: &str) -> Option<String> {
        environment_chosen_in(state, false)
            .unwrap()
            .into_iter()
            .rev()
            .find_map(|(found, value)| (found == name).then_some(value))
    }

    #[test]
    fn untouched_settings_leave_the_choice_to_the_engine() {
        let state: AppState = glib::Object::new();
        state.set_android_render_scale(100);
        for name in [
            "XYLARBLOX_ANDROID_PRESENT_MODE",
            "XYLARBLOX_ANDROID_GRAPHICS",
            "XYLARBLOX_ANDROID_RENDER_SCALE",
            "XYLARBLOX_ANDROID_GPU",
        ] {
            assert_eq!(value_of(&state, name), None, "{name}");
        }
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_SECRET_STORE").unwrap(),
            "auto"
        );
    }

    #[test]
    fn android_window_size_applies_only_in_a_regular_window() {
        let state: AppState = glib::Object::new();
        let size = "XYLARBLOX_ANDROID_RESOLUTION";
        assert_eq!(value_of(&state, size), None);
        state.set_android_custom_size(true);
        state.set_android_width(5120);
        state.set_android_height(1440);
        assert_eq!(value_of(&state, size).as_deref(), Some("5120x1440"));
        assert!(
            !environment_chosen_in(&state, true)
                .unwrap()
                .iter()
                .any(|(key, _)| key == size)
        );
        state.set_android_fullscreen(true);
        assert_eq!(value_of(&state, size), None);
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_FULLSCREEN").as_deref(),
            Some("1")
        );
    }

    #[test]
    fn android_controls_are_opt_in_and_keep_the_renderer_independent() {
        let state: AppState = glib::Object::new();
        let get = |suffix: &str| value_of(&state, &format!("XYLARBLOX_ANDROID_{suffix}"));
        for key in ["WHEEL_SCALE", "DRAG_LOCK", "DPI_SCALE", "WORKER_NICE"] {
            assert_eq!(get(key), None);
        }
        state.set_android_reverse_scroll(true);
        state.set_android_wheel_speed(125);
        state.set_android_custom_density(true);
        state.set_android_density(150);
        assert_eq!(get("NO_DRAG_LOCK").as_deref(), Some("1"));
        state.set_android_drag_lock(true);
        state.set_android_worker_nice(50);
        assert_eq!(get("WHEEL_SCALE").as_deref(), Some("-1.25"));
        assert_eq!(get("DPI_SCALE").as_deref(), Some("1.5"));
        assert_eq!(get("NO_DRAG_LOCK"), None);
        assert_eq!(get("DRAG_LOCK").as_deref(), Some("1"));
        assert_eq!(get("WORKER_NICE").as_deref(), Some("10"));
        state.set_android_auto_gamemode(true);
        assert_eq!(get("GAMEMODE").as_deref(), Some("0"));
        state.set_game_mode(true);
        state.set_android_engine_version("0.54.5");
        assert_eq!(get("GAMEMODE").as_deref(), Some("1"));
        state.set_android_engine_version("0.54.6");
        assert_eq!(get("GAMEMODE").as_deref(), Some("auto"));
        state.set_android_auto_gamemode(false);
        assert_eq!(get("GAMEMODE").as_deref(), Some("1"));
        state.set_android_graphics(AndroidGraphics::OpenGlEs);
        assert_eq!(value_of(&state, "vblank_mode").as_deref(), Some("0"));
        state.set_android_gl_vsync(true);
        assert_eq!(value_of(&state, "vblank_mode").as_deref(), Some("3"));
        state.set_android_graphics(AndroidGraphics::Vulkan);
        assert_eq!(value_of(&state, "vblank_mode"), None);
    }

    #[test]
    fn sharp_textures_are_optional_and_keep_explicit_overrides() {
        use crate::backend::performance::with_android_textures;
        let level = "DFIntTextureQualityOverride";
        let enabled = "DFFlagTextureQualityOverrideEnabled";
        assert_eq!(
            with_android_textures(FastFlags::default(), false).get(level),
            None
        );
        let sharp = with_android_textures(FastFlags::default(), true);
        assert_eq!(sharp.get(level), Some(FastFlagValue::Number(3)));
        assert_eq!(sharp.get(enabled), Some(FastFlagValue::Toggle(true)));
        let custom = FastFlags::default().with(enabled, Some(FastFlagValue::Toggle(false)));
        assert_eq!(with_android_textures(custom, true).get(level), None);
    }

    #[test]
    fn edge_smoothing_is_left_to_roblox_until_the_player_turns_it_off() {
        let samples = |flags, smooth| with_edge_smoothing(flags, smooth).get(EDGE_SMOOTHING_FLAG);
        let chosen = Some(FastFlagValue::Number(8));
        let own = FastFlags::default().with(EDGE_SMOOTHING_FLAG, chosen.clone());
        assert_eq!(samples(FastFlags::default(), true), None);
        assert_eq!(
            samples(FastFlags::default(), false),
            Some(FastFlagValue::Number(1))
        );
        assert_eq!(samples(own, false), chosen);
    }

    #[test]
    fn the_fps_cap_reaches_the_engine_unless_the_player_set_the_flag() {
        let sent = |flags, frame_rate| with_frame_rate(flags, frame_rate).get(FRAME_RATE_FLAG);
        for frame_rate in [30, 144, 240, 360] {
            assert_eq!(
                sent(FastFlags::default(), Some(frame_rate)),
                Some(FastFlagValue::Number(frame_rate))
            );
        }
        for frame_rate in [None, Some(-1), Some(0)] {
            assert_eq!(sent(FastFlags::default(), frame_rate), None);
        }
        let chosen = FastFlags::default().with(FRAME_RATE_FLAG, Some(FastFlagValue::Number(75)));
        assert_eq!(sent(chosen, Some(144)), Some(FastFlagValue::Number(75)));
    }

    #[test]
    fn spacing_requires_the_selected_vulkan_mode_and_effective_limit() {
        let state: AppState = glib::Object::new();
        let capped = with_frame_rate(FastFlags::default(), Some(60));
        state.set_android_graphics(AndroidGraphics::Vulkan);
        assert_eq!(frame_spacing(&state, &capped, false), None);
        state.set_android_even_frames(true);
        assert_eq!(frame_spacing(&state, &capped, false), Some("4"));
        assert_eq!(frame_spacing(&state, &capped, true), None);
        assert_eq!(frame_spacing(&state, &FastFlags::default(), false), None);
        let explicit = FastFlags::default().with(FRAME_RATE_FLAG, Some(FastFlagValue::Number(144)));
        assert_eq!(
            frame_spacing(&state, &with_frame_rate(explicit, Some(60)), false),
            None
        );
        state.set_android_frame_pacing(AndroidFramePacing::Immediate);
        assert_eq!(frame_spacing(&state, &capped, false), None);
        state.set_android_frame_pacing(AndroidFramePacing::Automatic);
        for graphics in [AndroidGraphics::Automatic, AndroidGraphics::OpenGlEs] {
            state.set_android_graphics(graphics);
            assert_eq!(frame_spacing(&state, &capped, false), None);
        }
    }

    #[test]
    fn the_screen_does_not_hold_opengl_at_its_own_rate() {
        let state: AppState = glib::Object::new();
        state.set_android_graphics(AndroidGraphics::OpenGlEs);
        assert_eq!(value_of(&state, "vblank_mode").unwrap(), "0");
        state.set_android_graphics(AndroidGraphics::Vulkan);
        assert_eq!(value_of(&state, "vblank_mode"), None);
    }

    #[test]
    fn mangohud_is_drawn_inside_roblox_only_by_request_and_with_a_keyboard() {
        let state: AppState = glib::Object::new();
        state.set_mangohud(true);
        assert_eq!(overlay_inside_roblox(&state, true), []);
        state.set_android_mangohud(true);
        assert_eq!(value_of(&state, MANGOHUD_VARIABLE).unwrap(), "0");
        assert_eq!(overlay_inside_roblox(&state, false), []);
        let shown = overlay_inside_roblox(&state, true);
        assert!(shown.contains(&(MANGOHUD_VARIABLE.to_owned(), "1".to_owned())));
    }

    #[test]
    fn lower_delay_is_for_vulkan_and_only_by_request() {
        let state: AppState = glib::Object::new();
        assert_eq!(value_of(&state, FRAMES_AHEAD), None);
        state.set_android_low_delay(true);
        assert_eq!(value_of(&state, FRAMES_AHEAD).unwrap(), "0");
        state.set_android_graphics(AndroidGraphics::OpenGlEs);
        assert_eq!(value_of(&state, FRAMES_AHEAD), None);
    }

    #[test]
    fn lighter_graphics_keep_the_level_the_player_chose() {
        let level = |flags, lighter| with_lighter_graphics(flags, lighter).get(QUALITY_FLAG);
        let own = FastFlags::default().with(QUALITY_FLAG, Some(FastFlagValue::Number(10)));
        assert_eq!(level(FastFlags::default(), false), None);
        assert_eq!(
            level(FastFlags::default(), true),
            Some(FastFlagValue::Number(LIGHTER_QUALITY))
        );
        assert_eq!(level(own, true), Some(FastFlagValue::Number(10)));
    }

    #[test]
    fn gamescope_fills_its_display_and_its_limiter_paces_every_frame() {
        let state: AppState = glib::Object::new();
        state.set_android_graphics(AndroidGraphics::OpenGlEs);
        let names = |inside_gamescope| -> Vec<_> {
            environment_chosen_in(&state, inside_gamescope)
                .unwrap()
                .into_iter()
                .map(|(name, _)| name)
                .collect()
        };
        let fullscreen = "XYLARBLOX_ANDROID_FULLSCREEN".to_owned();
        let without_sync = "vblank_mode".to_owned();
        assert!(!names(false).contains(&fullscreen));
        assert!(names(true).contains(&fullscreen));
        assert!(names(true).contains(&without_sync));
        state.set_gamescope_limits_fps(true);
        assert!(names(false).contains(&without_sync));
        assert!(!names(true).contains(&without_sync));
    }

    #[test]
    fn chosen_settings_reach_the_engine_and_rosemarys_do_not() {
        let state: AppState = glib::Object::new();
        state.set_android_frame_pacing(AndroidFramePacing::Immediate);
        state.set_android_graphics(AndroidGraphics::OpenGlEs);
        state.set_android_render_scale(75);
        state.set_gpu("AMD Radeon RX 7800 XT (RADV NAVI32) (1002:747e)");
        state.set_encrypt_session(true);
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_PRESENT_MODE").unwrap(),
            "immediate"
        );
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_GRAPHICS").unwrap(),
            "gles"
        );
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_RENDER_SCALE").unwrap(),
            "75%"
        );
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_GPU").unwrap(),
            "1002:747e"
        );
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_SECRET_STORE").unwrap(),
            "file"
        );
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_PROFILE_ROOT").unwrap(),
            session_vault::android_profiles_in_memory(&state.android_account())
                .display()
                .to_string()
        );
        assert!(
            environment_chosen_in(&state, false)
                .unwrap()
                .iter()
                .all(|(name, _)| !name.starts_with(VARIABLES_ONLY_ROSEMARY_READS))
        );
    }

    #[test]
    fn names_the_privacy_options_android_cannot_keep() {
        let state: AppState = glib::Object::new();
        assert!(privacy_options_it_ignores(&state).is_empty());
        state.set_block_microphone(true);
        assert_eq!(
            privacy_options_it_ignores(&state),
            [tr("Block my microphone")]
        );
    }

    #[test]
    fn the_log_of_the_game_is_found_only_inside_its_own_profile() {
        let log = profile_directory("first").join("data/logs/last.log");
        let announced = format!(
            "started\n04:17:18 INFO engine: the engine's own log is {}\nmore\n",
            log.display()
        );
        assert_eq!(game_log_named_in(&announced, "first"), Some(log));
        assert_eq!(game_log_named_in(&announced, "second"), None);
        assert_eq!(
            game_log_named_in("INFO engine: the engine's own log is /etc/passwd", "first"),
            None
        );
    }

    #[test]
    fn alternate_profiles_keep_their_own_android_secret_store() {
        let state: AppState = glib::Object::new();
        let main = profile_directory("Main");
        assert!(main.ends_with("profiles/default"));
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_SECRET_STORE").as_deref(),
            Some("auto")
        );
        state.set_android_account("Another account");
        assert_ne!(profile_directory(&state.android_account()), main);
        assert_eq!(
            value_of(&state, "XYLARBLOX_ANDROID_SECRET_STORE").as_deref(),
            Some("file")
        );
    }

    #[test]
    fn only_roblox_links_are_passed_on() {
        assert!(is_roblox_link("roblox://experiences/start?placeId=1818"));
        assert!(is_roblox_link("roblox-player:1+launchmode:play"));
        for link in ["https://example.com", "--help", "roblox://a b", ""] {
            assert!(!is_roblox_link(link), "{link}");
        }
    }
}
