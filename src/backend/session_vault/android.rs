use super::Key;
use super::sealed_file::{self, SavedFile};
use super::vault::{create_private_folder, remove_file_if_present, write_privately};
use crate::backend::download::remove_directory_if_present;
use anyhow::Context;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

const FILES_WITH_THE_SIGN_IN: [&str; 4] = [
    "cookies",
    "identity",
    "web-cookies",
    "local-storage-secrets.json",
];
const FOLDERS_TOO_BIG_FOR_MEMORY: [&str; 3] = ["data", "run", "runtime"];
const SESSION_COOKIE: &str = ".ROBLOSECURITY=";
const NO_USER: &str = "";

pub struct AndroidVault {
    pub profile: PathBuf,
    pub sealed_file: PathBuf,
    pub profile_in_memory: PathBuf,
}

impl AndroidVault {
    pub fn lock(&self, key: &Key) -> anyhow::Result<()> {
        let was_opened_here = self.profile_in_memory.exists();
        let files = files_with_the_sign_in(if was_opened_here {
            &self.profile_in_memory
        } else {
            &self.profile
        })?;
        let holds_a_sign_in = files.iter().any(holds_a_session);
        if was_opened_here && !holds_a_sign_in && self.holds_a_sign_in() {
            eprintln!("Roblox ended the saved Android sign-in during this session");
        }
        if was_opened_here || holds_a_sign_in || (!files.is_empty() && !self.sealed_file.exists()) {
            let document = sealed_file::sealed(&files, holds_a_sign_in, key)?;
            write_privately(&self.sealed_file, &document)?;
        }
        if was_opened_here {
            keep_what_is_new(&self.profile_in_memory, &self.profile)?;
        }
        for name in FILES_WITH_THE_SIGN_IN {
            remove_file_if_present(&self.profile.join(name))?;
        }
        remove_directory_if_present(&self.profile_in_memory)
    }

    pub fn open_in_memory(&self, key: &Key) -> anyhow::Result<()> {
        self.lock(key)?;
        for folder in FOLDERS_TOO_BIG_FOR_MEMORY {
            fs::create_dir_all(self.profile.join(folder))?;
        }
        let unfinished = self.profile_in_memory.with_extension("new");
        remove_directory_if_present(&unfinished)?;
        create_private_folder(&unfinished)?;
        for file in self.sealed_files(key)? {
            write_privately(&unfinished.join(&file.name), &file.contents)?;
        }
        for entry in fs::read_dir(&self.profile)? {
            let entry = entry?;
            symlink(entry.path(), unfinished.join(entry.file_name()))?;
        }
        fs::rename(&unfinished, &self.profile_in_memory)?;
        Ok(())
    }

    pub fn dissolve(&self, key: &Key) -> anyhow::Result<()> {
        self.lock(key)?;
        for file in self.sealed_files(key)? {
            write_privately(&self.profile.join(&file.name), &file.contents)?;
        }
        remove_file_if_present(&self.sealed_file)?;
        Ok(())
    }

    pub fn forget(&self) -> anyhow::Result<()> {
        remove_file_if_present(&self.sealed_file)?;
        for name in FILES_WITH_THE_SIGN_IN {
            remove_file_if_present(&self.profile.join(name))?;
        }
        remove_directory_if_present(&self.profile_in_memory)
    }

    pub fn holds_a_sign_in(&self) -> bool {
        fs::read(&self.sealed_file).is_ok_and(|document| sealed_file::holds_a_sign_in(&document))
            || files_with_the_sign_in(&self.profile)
                .is_ok_and(|files| files.iter().any(holds_a_session))
    }

    pub fn is_in_use(&self) -> bool {
        self.sealed_file.exists() || self.profile_in_memory.exists()
    }

    pub(super) fn sealed_files(&self, key: &Key) -> anyhow::Result<Vec<SavedFile>> {
        match fs::read(&self.sealed_file) {
            Ok(document) => sealed_file::unsealed(&document, key),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
            Err(error) => Err(error).context("The encrypted session can't be read"),
        }
    }
}

fn files_with_the_sign_in(profile: &Path) -> anyhow::Result<Vec<SavedFile>> {
    let mut files = Vec::new();
    for name in FILES_WITH_THE_SIGN_IN {
        match fs::read(profile.join(name)) {
            Ok(contents) => files.push(SavedFile {
                user: NO_USER.to_owned(),
                name: name.to_owned(),
                contents,
            }),
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(files)
}

fn holds_a_session(file: &SavedFile) -> bool {
    String::from_utf8_lossy(&file.contents)
        .split(['\t', '\n', ';'])
        .any(|cookie| {
            cookie
                .trim_start()
                .strip_prefix(SESSION_COOKIE)
                .is_some_and(|value| !value.is_empty())
        })
}

fn keep_what_is_new(from: &Path, to: &Path) -> anyhow::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let is_secret = entry.file_name().to_str().is_some_and(|name| {
            FILES_WITH_THE_SIGN_IN
                .iter()
                .any(|secret| name.starts_with(secret))
        });
        let kind = entry.file_type()?;
        let destination = to.join(entry.file_name());
        if is_secret || kind.is_symlink() {
            continue;
        } else if kind.is_dir() {
            fs::create_dir_all(&destination)?;
            keep_what_is_new(&entry.path(), &destination)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = [7; sealed_file::KEY_BYTES];
    const SIGNED_IN: &str = "roblox.com\tGuestData=1; .ROBLOSECURITY=secret\n";

    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!(
                "xylarblox-android-vault-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(folder.join("profile")).unwrap();
            Self(folder)
        }

        fn vault(&self) -> AndroidVault {
            AndroidVault {
                profile: self.0.join("profile"),
                sealed_file: self.0.join("session/android.sealed"),
                profile_in_memory: self.0.join("memory/default"),
            }
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_sign_in_survives_closing_and_opening_roblox() {
        let place = Place::new("survives");
        let vault = place.vault();
        vault.open_in_memory(&KEY).unwrap();
        fs::write(vault.profile_in_memory.join("cookies.new"), SIGNED_IN).unwrap();
        fs::rename(
            vault.profile_in_memory.join("cookies.new"),
            vault.profile_in_memory.join("cookies"),
        )
        .unwrap();
        assert!(!vault.profile.join("cookies").exists());
        vault.lock(&KEY).unwrap();

        assert!(!vault.profile_in_memory.exists());
        assert!(!vault.profile.join("cookies").exists());
        let sealed = fs::read(&vault.sealed_file).unwrap();
        assert!(!String::from_utf8_lossy(&sealed).contains("secret"));

        vault.open_in_memory(&KEY).unwrap();
        let cookies = fs::read_to_string(vault.profile_in_memory.join("cookies")).unwrap();
        assert_eq!(cookies, SIGNED_IN);
    }

    #[test]
    fn a_sign_in_survives_a_launcher_that_never_closed_the_session() {
        let place = Place::new("crash");
        let vault = place.vault();
        vault.open_in_memory(&KEY).unwrap();
        fs::write(vault.profile_in_memory.join("cookies"), SIGNED_IN).unwrap();
        vault.open_in_memory(&KEY).unwrap();
        let cookies = fs::read_to_string(vault.profile_in_memory.join("cookies")).unwrap();
        assert_eq!(cookies, SIGNED_IN);
    }

    #[test]
    fn signing_out_inside_roblox_is_remembered() {
        let place = Place::new("signed-out");
        let vault = place.vault();
        fs::write(vault.profile.join("cookies"), SIGNED_IN).unwrap();
        vault.open_in_memory(&KEY).unwrap();
        fs::write(vault.profile_in_memory.join("cookies"), "").unwrap();
        vault.lock(&KEY).unwrap();
        vault.open_in_memory(&KEY).unwrap();
        let cookies = fs::read_to_string(vault.profile_in_memory.join("cookies")).unwrap();
        assert_eq!(cookies, "");
    }

    #[test]
    fn everything_else_stays_in_the_profile_on_disk() {
        let place = Place::new("rest");
        let vault = place.vault();
        fs::write(vault.profile.join("game-window.json"), "old").unwrap();
        vault.open_in_memory(&KEY).unwrap();
        let open = |name: &str| vault.profile_in_memory.join(name);
        fs::write(open("data").join("settings.xml"), "kept").unwrap();
        fs::write(open("window.new"), "new").unwrap();
        fs::rename(open("window.new"), open("game-window.json")).unwrap();
        vault.lock(&KEY).unwrap();
        let saved = |name: &str| fs::read_to_string(vault.profile.join(name)).unwrap();
        assert_eq!(saved("data/settings.xml"), "kept");
        assert_eq!(saved("game-window.json"), "new");
    }

    #[test]
    fn a_saved_sign_in_is_recognized_encrypted_or_not_until_it_is_forgotten() {
        let place = Place::new("recognized");
        let vault = place.vault();
        assert!(!vault.holds_a_sign_in());
        fs::write(vault.profile.join("cookies"), SIGNED_IN).unwrap();
        assert!(vault.holds_a_sign_in());
        vault.lock(&KEY).unwrap();
        assert!(vault.holds_a_sign_in());
        vault.forget().unwrap();
        assert!(!vault.holds_a_sign_in());
        assert!(!vault.is_in_use());
    }

    #[test]
    fn turning_encryption_off_gives_the_files_back() {
        let place = Place::new("dissolve");
        let vault = place.vault();
        fs::write(vault.profile.join("cookies"), SIGNED_IN).unwrap();
        vault.lock(&KEY).unwrap();
        assert!(vault.is_in_use());
        vault.dissolve(&KEY).unwrap();
        assert!(!vault.is_in_use());
        let cookies = fs::read_to_string(vault.profile.join("cookies")).unwrap();
        assert_eq!(cookies, SIGNED_IN);
    }
}
