use super::android::{self, engine};
use super::background::{Progress, run_task};
use super::{integrity, paths, refresh, xylarblox_rosemary as rosemary};
use crate::localization::tr;
use crate::state::{AppState, Runtime};
use anyhow::{Context, ensure};

pub enum Build {
    Rosemary(rosemary::RosemaryRelease),
    Android(engine::EngineRelease),
}

impl Build {
    pub fn version(&self) -> &str {
        match self {
            Self::Rosemary(build) => &build.version,
            Self::Android(build) => &build.version,
        }
    }

    fn install(&self, progress: &Progress, pin: bool) -> anyhow::Result<()> {
        match self {
            Self::Rosemary(build) => rosemary::install_version(build, progress, pin),
            Self::Android(build) => engine::choose(build, progress, pin),
        }
    }
}

pub fn managed(runtime: Runtime) -> bool {
    match runtime {
        Runtime::Rosemary => !rosemary::is_compiled_on_this_computer(),
        Runtime::Android => engine::local_directory().is_none(),
        Runtime::Yx => false,
    }
}

pub fn fixed(runtime: Runtime) -> bool {
    match runtime {
        Runtime::Rosemary => rosemary::fixed(),
        Runtime::Android => engine::fixed(),
        Runtime::Yx => false,
    }
}

fn releases(runtime: Runtime) -> anyhow::Result<Vec<Build>> {
    let list: Vec<_> = match runtime {
        Runtime::Rosemary => rosemary::releases()?
            .into_iter()
            .map(Build::Rosemary)
            .collect(),
        Runtime::Android => engine::releases()?
            .into_iter()
            .map(Build::Android)
            .collect(),
        Runtime::Yx => Vec::new(),
    };
    ensure!(!list.is_empty(), "{}", tr("No compatible release found."));
    Ok(list)
}

pub fn list_builds(
    state: &AppState,
    runtime: Runtime,
    show: impl FnOnce(&AppState, Vec<Build>) + 'static,
) {
    if !managed(runtime) || state.busy() || state.running() {
        return;
    }
    run_task(
        state,
        move |progress| {
            progress.step(tr("Looking for updates…"));
            releases(runtime)
        },
        show,
    );
}

pub fn install_build(state: &AppState, build: Build, pin: bool) {
    if state.busy() || state.running() {
        return;
    }
    let runtime = match &build {
        Build::Rosemary(_) => Runtime::Rosemary,
        Build::Android(_) => Runtime::Android,
    };
    if !managed(runtime) {
        return;
    }
    run_task(
        state,
        move |progress| {
            build.install(progress, pin)?;
            Ok(runtime)
        },
        |state, runtime| {
            match runtime {
                Runtime::Rosemary => state.set_newer_xylarblox_rosemary(""),
                Runtime::Android => android::forget_update_check(state),
                Runtime::Yx => {}
            }
            refresh(state);
            state.set_maintenance_result(tr("Runtime installed."));
        },
    );
}

fn repair_engine(runtime: Runtime, progress: &Progress) -> anyhow::Result<bool> {
    let Some(version) = super::runtime_record(runtime) else {
        return Ok(false);
    };
    let root = match runtime {
        Runtime::Rosemary => paths::xylarblox_rosemary_directory(&version),
        Runtime::Android => engine::directory(),
        Runtime::Yx => return Ok(false),
    };
    if integrity::intact(&root, &version) {
        return Ok(false);
    }
    let release = releases(runtime)?
        .into_iter()
        .find(|build| build.version() == version)
        .context(tr("No compatible release found."))?;
    release.install(progress, integrity::pinned(&root))?;
    Ok(true)
}

pub fn verify(runtime: Runtime, progress: &Progress) -> anyhow::Result<bool> {
    if !managed(runtime) {
        return Ok(false);
    }
    progress.step(tr("Checking runtime files…"));
    let engine = repair_engine(runtime, progress);
    progress.ensure_not_cancelled()?;
    let apk = runtime == Runtime::Android && android::roblox::repair(progress)?;
    Ok(engine? || apk)
}

pub fn repair_before_launch(runtime: Runtime, progress: &Progress) -> anyhow::Result<()> {
    launch_anyway_unless_cancelled(verify(runtime, progress), progress)
}

fn launch_anyway_unless_cancelled(
    repaired: anyhow::Result<bool>,
    progress: &Progress,
) -> anyhow::Result<()> {
    progress.ensure_not_cancelled()?;
    if let Err(error) = repaired {
        eprintln!("Automatic repair didn't finish, so XylarBlox plays without it: {error:#}");
    }
    Ok(())
}

pub fn repair_runtime(state: &AppState, runtime: Runtime) {
    if state.busy() || state.running() || !managed(runtime) {
        return;
    }
    run_task(
        state,
        move |progress| verify(runtime, progress),
        |state, changed| {
            refresh(state);
            state.set_maintenance_result(if changed {
                tr("Repair complete.")
            } else {
                tr("Files verified.")
            });
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::anyhow;

    #[test]
    fn a_failed_repair_never_stops_the_game_but_cancelling_does() {
        for repaired in [Ok(true), Err(anyhow!("offline"))] {
            assert!(launch_anyway_unless_cancelled(repaired, &Progress::unseen(false)).is_ok());
        }
        for repaired in [Ok(true), Err(anyhow!("offline"))] {
            assert!(launch_anyway_unless_cancelled(repaired, &Progress::unseen(true)).is_err());
        }
    }
}
