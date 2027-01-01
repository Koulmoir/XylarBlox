mod compat;
pub(super) mod engine;
mod leftovers;
mod release;
pub(super) mod roblox;
mod session;
mod signature;
mod web_helpers;

use super::background::{Progress, run_quietly, run_task};
use super::destination::Destination;
use super::download::remove_directory_if_present;
use super::{gpus, paths, refresh, session_vault, vpn_guard};
use crate::localization::tr;
use crate::state::AppState;
use std::cell::Cell;

pub use leftovers::{remove_cached, remove_old_logs, remove_traces};
pub use session::{
    PRIVACY_PROPERTIES_IT_IGNORES, command_for, game_log_named_in, privacy_options_it_ignores,
    profile_directory, settings_file,
};

thread_local! {
    static CHECKING: Cell<bool> = const { Cell::new(false) };
}

pub fn remove_profile(account: &str) -> anyhow::Result<()> {
    session_vault::forget_android(account)?;
    remove_directory_if_present(&profile_directory(account))
}

pub fn web_helper_words() -> Vec<std::ffi::OsString> {
    if engine::local_directory().is_some() {
        Vec::new()
    } else {
        web_helpers::command_words(&engine::directory())
    }
}

pub fn installed_roblox_version() -> Option<String> {
    roblox::component().installed_version()
}

pub fn supports_android_gamemode_guard(version: &str) -> bool {
    use super::updater::version::Version;
    Version::parse(version).is_some_and(|v| v > Version::parse("0.54.5").unwrap())
        || engine::local_directory()
            .is_some_and(|root| engine::local_gamemode_guard(&root, version))
}

pub fn installed_engine_version() -> Option<String> {
    match engine::local_directory() {
        Some(root) => engine::local_version(&root).ok(),
        None => engine::component().installed_version(),
    }
}

pub fn install(state: &AppState) {
    if state.busy() {
        return;
    }
    run_task(state, bring_up_to_date, |state, ()| {
        forget_update_check(state);
        refresh(state);
    });
}

pub fn check_for_update(state: &AppState) {
    if state.busy() || CHECKING.replace(true) {
        return;
    }
    state.set_android_update_status(tr("Looking for updates…"));
    let state = state.clone();
    run_quietly(has_update, move |found| {
        CHECKING.set(false);
        state.set_android_update_ready(matches!(found, Ok(true)));
        state.set_android_update_status(match found {
            Ok(true) => tr("An update is ready to install"),
            Ok(false) => tr("You have the newest version"),
            Err(error) => {
                eprintln!("{error:#}");
                tr("The update check failed")
            }
        });
    });
}

fn has_update() -> anyhow::Result<bool> {
    let engine_has_update = engine::local_directory().is_none()
        && !engine::fixed()
        && engine::component().has_update()?;
    Ok(roblox::component().has_update()? || engine_has_update)
}

pub(super) fn forget_update_check(state: &AppState) {
    state.set_android_update_ready(false);
    state.set_android_update_status("");
}

pub fn start_playing(state: &AppState, destination: Destination) {
    if let Err(error) = vpn_guard::ensure_connected(state) {
        state.report_error(&format!("{error:#}"));
        return;
    }
    gpus::list_before_launching(state);
    let auto_repair = state.automatic_repair();
    run_task(
        state,
        move |progress| {
            if auto_repair {
                super::maintenance::repair_before_launch(crate::state::Runtime::Android, progress)?;
            }
            bring_up_to_date(progress)?;
            let helpers = web_helper_words();
            progress.ensure_not_cancelled()?;
            Ok((destination.into_uri(), helpers))
        },
        |state, (uri, helpers)| {
            forget_update_check(state);
            refresh(state);
            if let Err(error) = session::start(state, &helpers, uri.as_deref()) {
                state.report_error(&format!("{error:#}"));
            }
        },
    );
}

pub fn remove(state: &AppState) {
    if state.busy() || state.running() {
        return;
    }
    run_task(
        state,
        |_| {
            for directory in [
                engine::directory(),
                roblox::directory(),
                paths::android_cache_directory(),
            ] {
                remove_directory_if_present(&directory)?;
            }
            for record in [engine::component().record, roblox::component().record] {
                if let Err(error) = std::fs::remove_file(record)
                    && error.kind() != std::io::ErrorKind::NotFound
                {
                    return Err(error.into());
                }
            }
            Ok(())
        },
        |state, ()| {
            forget_update_check(state);
            refresh(state);
        },
    );
}

fn bring_up_to_date(progress: &Progress) -> anyhow::Result<()> {
    if let Some(root) = engine::local_directory() {
        engine::local_version(&root)?;
        progress.ensure_not_cancelled()?;
        return roblox::component().start_update_check().finish(progress);
    }
    let engine_check = (!engine::fixed()).then(|| engine::component().start_update_check());
    let roblox_check = roblox::component().start_update_check();
    if let Some(check) = engine_check {
        check.finish(progress)?;
    }
    progress.ensure_not_cancelled()?;
    roblox_check.finish(progress)
}
