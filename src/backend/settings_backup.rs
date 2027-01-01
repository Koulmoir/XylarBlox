use super::background::run_task;
use crate::localization::tr;
use crate::state::{AppState, LOCAL_ACCOUNT_FIELDS, SavedSettings, settings_path};
use anyhow::ensure;
use gio::prelude::*;
use gtk::gio;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const LIMIT: u64 = 8 * 1024 * 1024;
const PRIVATE: [&str; 2] = ["playtime_seconds", "encrypt_session"];

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    xylarblox: u32,
    preferences: serde_json::Value,
    sha256: String,
}

fn checksum(value: &serde_json::Value) -> anyhow::Result<String> {
    Ok(super::download::hexadecimal(&Sha256::digest(
        serde_json::to_vec(value)?,
    )))
}

fn portable(settings: &SavedSettings) -> anyhow::Result<serde_json::Value> {
    let mut preferences = serde_json::to_value(settings)?;
    if let Some(fields) = preferences.as_object_mut() {
        for key in PRIVATE.into_iter().chain(LOCAL_ACCOUNT_FIELDS) {
            fields.remove(key);
        }
    }
    Ok(preferences)
}

fn encode(settings: &SavedSettings) -> anyhow::Result<Vec<u8>> {
    let preferences = portable(settings)?;
    let backup = Backup {
        xylarblox: 1,
        sha256: checksum(&preferences)?,
        preferences,
    };
    let bytes = serde_json::to_vec_pretty(&backup)?;
    ensure!(
        bytes.len() as u64 <= LIMIT,
        "{}",
        tr("Invalid settings backup.")
    );
    Ok(bytes)
}

fn decode(bytes: &[u8], current: &SavedSettings) -> Option<SavedSettings> {
    let backup: Backup = serde_json::from_slice(bytes).ok()?;
    if backup.xylarblox != 1 || checksum(&backup.preferences).ok()? != backup.sha256 {
        return None;
    }
    let mut restored: SavedSettings = serde_json::from_value(backup.preferences).ok()?;
    restored.account.clone_from(&current.account);
    restored.other_accounts.clone_from(&current.other_accounts);
    restored
        .android_account
        .clone_from(&current.android_account);
    restored
        .other_android_accounts
        .clone_from(&current.other_android_accounts);
    restored.yx_account.clone_from(&current.yx_account);
    restored
        .other_yx_accounts
        .clone_from(&current.other_yx_accounts);
    restored
        .profile_usernames
        .clone_from(&current.profile_usernames);
    restored.encrypt_session = current.encrypt_session;
    restored.playtime_seconds = current.playtime_seconds;
    Some(restored)
}

fn write_private(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let temp = path.with_file_name(format!(".{}.tmp", gtk::glib::uuid_string_random()));
    let mut output = File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&temp)?;
    let result = output
        .write_all(bytes)
        .and_then(|_| output.sync_all())
        .and_then(|_| fs::rename(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    Ok(result?)
}

pub fn export_settings(state: &AppState, path: PathBuf) {
    if state.busy() || state.running() {
        return;
    }
    let current = state.snapshot();
    run_task(
        state,
        move |progress| {
            progress.step(tr("Export settings"));
            ensure!(
                path != settings_path()
                    && path
                        .canonicalize()
                        .ok()
                        .is_none_or(|p| Some(p) != settings_path().canonicalize().ok()),
                "{}",
                tr("Choose a different file.")
            );
            write_private(&path, &encode(&current)?)
        },
        |state, ()| state.set_maintenance_result(tr("Backup saved.")),
    );
}

pub fn import_settings(state: &AppState, path: PathBuf) {
    if state.busy() || state.running() {
        return;
    }
    state.save_pending_changes();
    let current = state.snapshot();
    run_task(
        state,
        move |progress| {
            progress.step(tr("Import settings"));
            let invalid = || anyhow::anyhow!(tr("Invalid settings backup."));
            ensure!(path.is_file(), "{}", invalid());
            let mut bytes = Vec::new();
            File::open(path)?.take(LIMIT + 1).read_to_end(&mut bytes)?;
            ensure!(bytes.len() as u64 <= LIMIT, "{}", invalid());
            let restored = decode(&bytes, &current).ok_or_else(invalid)?;
            let toml = toml::to_string_pretty(&restored)?;
            let dest = settings_path();
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            write_private(
                &dest.with_file_name("before-import.json"),
                &encode(&current)?,
            )?;
            write_private(&dest, toml.as_bytes())?;
            Ok(restored)
        },
        |state, restored| {
            state.replace_before_exit(restored);
            if let Some(app) = gio::Application::default() {
                app.quit();
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn backup_roundtrip_preserves_local_identity_and_security() {
        let saved = SavedSettings {
            account: "private-account".into(),
            other_accounts: vec!["private-name".into()],
            android_account: "private-android".into(),
            other_android_accounts: vec!["private-android".into()],
            yx_account: "private-yx".into(),
            other_yx_accounts: vec!["private-yx".into()],
            android_render_scale: 92,
            gamescope_motion_blur: 80,
            language: "Italiano".into(),
            session_reports: true,
            video_preset: "Luna.mkv".into(),
            ..Default::default()
        };
        let current = SavedSettings {
            account: "here".into(),
            android_account: "local Android".into(),
            other_android_accounts: vec!["local Android".into()],
            yx_account: "local yx".into(),
            other_yx_accounts: vec!["local yx".into()],
            encrypt_session: true,
            playtime_seconds: 321,
            ..Default::default()
        };
        let bytes = encode(&saved).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("private-"));
        let restored = decode(&bytes, &current).unwrap();
        assert_eq!(restored.account, "here");
        assert_eq!(restored.android_account, current.android_account);
        assert_eq!(
            restored.other_android_accounts,
            current.other_android_accounts
        );
        assert_eq!(restored.yx_account, current.yx_account);
        assert_eq!(restored.other_yx_accounts, current.other_yx_accounts);
        assert!(restored.encrypt_session && restored.session_reports);
        assert_eq!(restored.playtime_seconds, 321);
        assert_eq!(restored.android_render_scale, 92);
        assert_eq!(restored.gamescope_motion_blur, 80);
        assert_eq!(restored.video_preset, "Luna.mkv");
        let edited = String::from_utf8(bytes)
            .unwrap()
            .replace("Italiano", "English");
        assert!(decode(edited.as_bytes(), &current).is_none());
        assert!(decode(b"{}", &current).is_none());
    }

    #[test]
    fn backups_from_other_versions_can_be_restored() {
        let saved = SavedSettings {
            language: "Italiano".into(),
            ..Default::default()
        };
        let mut preferences = portable(&saved).unwrap();
        let fields = preferences.as_object_mut().unwrap();
        assert!(fields.remove("show_playtime").is_some());
        fields.insert("setting_of_another_version".into(), true.into());
        let backup = Backup {
            xylarblox: 1,
            sha256: checksum(&preferences).unwrap(),
            preferences,
        };
        let bytes = serde_json::to_vec(&backup).unwrap();
        let restored = decode(&bytes, &SavedSettings::default()).unwrap();
        assert_eq!(restored.language, "Italiano");
        assert_eq!(
            restored.show_playtime,
            SavedSettings::default().show_playtime
        );
    }

    #[test]
    fn settings_files_are_replaced_privately() {
        let file = std::env::temp_dir().join(gtk::glib::uuid_string_random().as_str());
        write_private(&file, b"old").unwrap();
        write_private(&file, b"new").unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"new");
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
        fs::remove_file(file).unwrap();
    }
}
