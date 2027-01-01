use crate::backend::file_removal::{entries_of, is_older_than, remove_all};
use crate::backend::launch;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOGS_INSIDE_PROFILE: &str = "data/files/appData/logs";
const CACHES_INSIDE_PROFILE: [&str; 2] = ["data/cache", "data/files/appData/OTAPatchBackups"];
const STORAGE_FOLDER_INSIDE_PROFILE: &str = "data/files/appData";
const STORAGE_PREFIX: &str = "rbx-storage";

pub fn remove_cached(profile: &Path) -> anyhow::Result<u64> {
    remove_all(cached_paths(profile))
}

pub fn remove_traces(profile: &Path, primary: bool) -> anyhow::Result<u64> {
    let mut paths = cached_paths(profile);
    paths.push(profile.join(LOGS_INSIDE_PROFILE));
    if primary {
        paths.push(launch::log_file());
    }
    remove_all(paths)
}

pub fn remove_old_logs(profile: &Path, age: Duration) -> anyhow::Result<u64> {
    let logs = entries_of(&profile.join(LOGS_INSIDE_PROFILE))
        .into_iter()
        .filter(|log| is_older_than(log, age))
        .collect();
    remove_all(logs)
}

fn cached_paths(profile: &Path) -> Vec<PathBuf> {
    let storage = entries_of(&profile.join(STORAGE_FOLDER_INSIDE_PROFILE))
        .into_iter()
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(STORAGE_PREFIX))
        });
    CACHES_INSIDE_PROFILE
        .iter()
        .map(|cache| profile.join(cache))
        .chain(storage)
        .collect()
}
