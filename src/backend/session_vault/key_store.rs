mod secret_service;
mod systemd_creds;

use super::Key;
use super::sealed_file::random_key;
use anyhow::Context;
use std::path::Path;

const SYSTEMD_KEY_FILE: &str = "key.credential";

pub fn android_identity(profile: &Path) -> Option<String> {
    let profile = profile.to_str()?;
    let value = secret_service::read_unlocked(
        [
            ("xdg:schema", "org.cordial.Session"),
            ("application", "cordial"),
            ("profile", profile),
            ("store", "identity"),
        ]
        .into(),
    )
    .ok()??;
    String::from_utf8(value).ok()
}

pub fn load_or_create(folder: &Path, something_is_sealed: bool) -> anyhow::Result<Key> {
    let systemd_key_file = folder.join(SYSTEMD_KEY_FILE);
    if systemd_key_file.exists() {
        return systemd_creds::load(&systemd_key_file);
    }
    let new_key = || {
        anyhow::ensure!(
            !something_is_sealed,
            "the key of the encrypted sign-in is no longer in the keyring"
        );
        random_key()
    };
    match secret_service::load_or_create(new_key) {
        Ok(key) => Ok(key),
        Err(keyring_problem) if something_is_sealed => Err(keyring_problem),
        Err(keyring_problem) => systemd_creds::create(&systemd_key_file, random_key()?)
            .with_context(|| {
                format!("This system has no keyring to keep the key in ({keyring_problem:#})")
            }),
    }
}

fn key_from(bytes: &[u8]) -> anyhow::Result<Key> {
    bytes.try_into().context("The saved key is damaged")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a session bus without a keyring"]
    fn a_missing_keyring_never_replaces_the_key_of_a_sealed_session() {
        let folder = std::env::temp_dir().join(format!("xylarblox-keys-{}", std::process::id()));
        assert!(load_or_create(&folder, true).is_err());
        assert!(!folder.join(SYSTEMD_KEY_FILE).exists());

        let key = load_or_create(&folder, false).unwrap();
        assert_eq!(load_or_create(&folder, true).unwrap(), key);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
