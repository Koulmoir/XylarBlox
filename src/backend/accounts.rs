use super::account::{self, COOKIES_INSIDE_USER, USERS_INSIDE_PREFIX};
use super::{android, paths, prefix, roblox_settings, session_vault, web_window, yx};
use crate::localization::tr;
use crate::state::{AppState, Choice, MAIN_ACCOUNT, Runtime};
use anyhow::Context;
use gtk::prelude::*;
use std::fs;
use std::path::{Path, PathBuf};

const LONGEST_NAME: usize = 32;

pub fn names(state: &AppState) -> Vec<String> {
    names_for(state, state.runtime())
}

pub fn names_for(state: &AppState, runtime: Runtime) -> Vec<String> {
    let mut names = vec![MAIN_ACCOUNT.to_owned()];
    names.extend(other_names(state, runtime));
    names
}

pub fn current(state: &AppState) -> String {
    let name = match state.runtime() {
        Runtime::Rosemary => state.account(),
        Runtime::Android => state.android_account(),
        Runtime::Yx => state.yx_account(),
    };
    if name.is_empty() {
        MAIN_ACCOUNT.to_owned()
    } else {
        name
    }
}

fn other_names(state: &AppState, runtime: Runtime) -> Vec<String> {
    match runtime {
        Runtime::Rosemary => state.other_accounts(),
        Runtime::Android => state.other_android_accounts(),
        Runtime::Yx => state.other_yx_accounts(),
    }
}

fn set_other_names(state: &AppState, names: Vec<String>) {
    match state.runtime() {
        Runtime::Rosemary => state.set_other_accounts(names),
        Runtime::Android => state.set_other_android_accounts(names),
        Runtime::Yx => state.set_other_yx_accounts(names),
    }
}

pub fn profile_slug(name: &str) -> String {
    format!("profile-{}", web_window::data_name(Some(Path::new(name))))
}

pub fn is_main_profile(name: &str) -> bool {
    name.is_empty() || name == MAIN_ACCOUNT
}

fn username_key(runtime: Runtime, profile: &str) -> String {
    format!("{}:{}", runtime.label(), profile)
}

pub fn username(state: &AppState, profile: &str) -> Option<String> {
    state
        .profile_usernames()
        .0
        .get(&username_key(state.runtime(), profile))
        .cloned()
}

pub fn set_username(state: &AppState, profile: &str, username: &str) {
    let name = username.trim().trim_start_matches('@');
    if name.len() > 20
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
    {
        state.report_error(tr(
            "Enter a Roblox username using letters, numbers or underscores.",
        ));
        return;
    }
    let key = username_key(state.runtime(), profile);
    let mut usernames = state.profile_usernames();
    if name.is_empty() {
        usernames.0.remove(&key);
    } else {
        usernames.0.insert(key, name.to_owned());
    }
    if usernames != state.profile_usernames() {
        state.set_profile_usernames(usernames);
    }
}

pub fn add(state: &AppState, name: &str) {
    let name = name.trim();
    if name.is_empty() || !can_change(state) {
        return;
    }
    if name.chars().count() > LONGEST_NAME {
        state.report_error(&format!(
            "Account names can have up to {LONGEST_NAME} characters."
        ));
        return;
    }
    if names(state).iter().any(|known| known == name) {
        state.report_error(&format!("There's already an account called {name}."));
        return;
    }
    let mut others = other_names(state, state.runtime());
    others.push(name.to_owned());
    set_other_names(state, others);
    switch_to(state, name);
}

pub fn switch_to(state: &AppState, name: &str) {
    let current = current(state);
    if current == name || !names(state).iter().any(|known| known == name) || !can_change(state) {
        return;
    }
    match state.runtime() {
        Runtime::Android => state.set_android_account(name),
        Runtime::Yx => state.set_yx_account(name),
        Runtime::Rosemary => {
            switch_rosemary(state, &current, name);
            return;
        }
    }
    refresh_sign_in(state);
    roblox_settings::refresh(state);
}

fn switch_rosemary(state: &AppState, current: &str, name: &str) {
    let Some(prefix_directory) = prefix::directory_for(&state.prefix()) else {
        return;
    };
    match swap(
        &prefix_directory,
        &parked_directory(&prefix_directory, current),
        &parked_directory(&prefix_directory, name),
    ) {
        Ok(()) => {
            state.set_account(name);
            refresh_sign_in(state);
        }
        Err(error) => {
            state.report_error(&format!("Switching accounts failed: {error:#}"));
            state.notify("account");
        }
    }
}

pub fn remove_current(state: &AppState) {
    let current = current(state);
    if current == MAIN_ACCOUNT || !can_change(state) {
        return;
    }
    let result = match state.runtime() {
        Runtime::Android => android::remove_profile(&current),
        Runtime::Yx => super::download::remove_directory_if_present(&yx::profile_root(&current)),
        Runtime::Rosemary => Ok(()),
    };
    if let Err(error) = result {
        state.report_error(&format!("Removing the account failed: {error:#}"));
        return;
    }
    switch_to(state, MAIN_ACCOUNT);
    if self::current(state) != MAIN_ACCOUNT {
        return;
    }
    let mut others = other_names(state, state.runtime());
    others.retain(|name| *name != current);
    set_other_names(state, others);
    set_username(state, &current, "");

    if state.runtime() != Runtime::Rosemary {
        return;
    }
    let Some(prefix_directory) = prefix::directory_for(&state.prefix()) else {
        return;
    };
    let parked = parked_directory(&prefix_directory, &current);
    let mut failures = account::remove_session(&parked);
    if let Err(error) = super::download::remove_directory_if_present(&parked) {
        failures.push(format!("{error:#}"));
    }
    if !failures.is_empty() {
        state.report_error(&format!(
            "Some of {current}'s files are still there:\n{}",
            failures.join("\n")
        ));
    }
}

pub fn directory_beside(state: &AppState, name: &str) -> Option<PathBuf> {
    let is_another_account = name != state.account()
        && names_for(state, Runtime::Rosemary)
            .iter()
            .any(|known| known == name);
    prefix::directory_for(&state.prefix())
        .filter(|_| is_another_account)
        .map(|prefix_directory| parked_directory(&prefix_directory, name))
}

pub fn session_directories(state: &AppState) -> Vec<PathBuf> {
    let Some(prefix_directory) = prefix::directory_for(&state.prefix()) else {
        return Vec::new();
    };
    let parked = names_for(state, Runtime::Rosemary)
        .into_iter()
        .filter(|name| *name != state.account())
        .map(|name| parked_directory(&prefix_directory, &name));
    std::iter::once(prefix_directory.clone())
        .chain(parked)
        .collect()
}

fn can_change(state: &AppState) -> bool {
    if state.running() || state.busy() {
        state.report_error(tr("Quit Roblox before you change accounts."));
        return false;
    }
    if state.runtime() == Runtime::Rosemary && prefix::directory_for(&state.prefix()).is_none() {
        state.report_error(tr("Accounts only work with the prefix XylarBlox manages."));
        return false;
    }
    true
}

fn refresh_sign_in(state: &AppState) {
    account::refresh(state);
    state.notify("signed-in");
}

fn parked_directory(prefix_directory: &Path, name: &str) -> PathBuf {
    let identity = prefix_directory.join(name);
    paths::xylarblox_data_directory()
        .join("accounts")
        .join(web_window::data_name(Some(&identity)))
}

struct Move {
    from: PathBuf,
    to: PathBuf,
}

impl Move {
    fn undo(self) -> anyhow::Result<()> {
        fs::rename(&self.to, &self.from).with_context(|| {
            format!(
                "{} couldn't be moved back to {}",
                self.to.display(),
                self.from.display()
            )
        })
    }
}

fn swap(prefix_directory: &Path, leaving: &Path, arriving: &Path) -> anyhow::Result<()> {
    let _session_files = session_vault::session_files();
    let mut moves = Vec::new();
    let swapped = move_session(prefix_directory, leaving, &mut moves)
        .and_then(|()| move_session(arriving, prefix_directory, &mut moves));
    if swapped.is_err() {
        undo_all(moves).context("The previous account couldn't be put back")?;
    }
    swapped
}

fn undo_all(moves: Vec<Move>) -> anyhow::Result<()> {
    let failures: Vec<anyhow::Error> = moves
        .into_iter()
        .rev()
        .filter_map(|done| done.undo().err())
        .collect();
    failures.into_iter().next().map_or(Ok(()), Err)
}

fn move_session(from: &Path, to: &Path, moves: &mut Vec<Move>) -> anyhow::Result<()> {
    for user in fs::read_dir(from.join(USERS_INSIDE_PREFIX))
        .into_iter()
        .flatten()
        .flatten()
    {
        let destination = to.join(USERS_INSIDE_PREFIX).join(user.file_name());
        move_if_present(
            user.path().join(COOKIES_INSIDE_USER),
            destination.join(COOKIES_INSIDE_USER),
            moves,
        )?;
    }
    move_if_present(
        web_window::data_directory(Some(from)),
        web_window::data_directory(Some(to)),
        moves,
    )?;
    move_if_present(
        session_vault::sealed_file(from),
        session_vault::sealed_file(to),
        moves,
    )
}

fn move_if_present(from: PathBuf, to: PathBuf, moves: &mut Vec<Move>) -> anyhow::Result<()> {
    if from.symlink_metadata().is_err() {
        return Ok(());
    }
    anyhow::ensure!(
        to.symlink_metadata().is_err(),
        "{} is in the way",
        to.display()
    );
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::rename(&from, &to)
        .with_context(|| format!("{} couldn't be moved to {}", from.display(), to.display()))?;
    moves.push(Move { from, to });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYER: &str = "com.roblox.RobloxPlayer.cookies.tsv";

    fn cookies(directory: &Path) -> PathBuf {
        directory
            .join(USERS_INSIDE_PREFIX)
            .join("someone")
            .join(COOKIES_INSIDE_USER)
    }

    fn sign_in(directory: &Path, session: &str) {
        fs::create_dir_all(cookies(directory)).unwrap();
        fs::write(cookies(directory).join(PLAYER), session).unwrap();
    }

    fn session(directory: &Path) -> Option<String> {
        fs::read_to_string(cookies(directory).join(PLAYER)).ok()
    }

    #[test]
    fn android_and_yx_can_add_and_select_five_profiles_independently() {
        let state: AppState = gtk::glib::Object::new();
        state.set_account("Rosemary profile");
        for runtime in [Runtime::Android, Runtime::Yx] {
            state.set_runtime(runtime);
            assert_eq!(names(&state), [MAIN_ACCOUNT]);
            for index in 1..=5 {
                let name = format!("Profile {index}");
                add(&state, &name);
                assert_eq!(current(&state), name);
            }
            assert_eq!(names(&state).len(), 6);
            switch_to(&state, "Profile 2");
            assert_eq!(current(&state), "Profile 2");
            switch_to(&state, "Unlisted");
            assert_eq!(current(&state), "Profile 2");
        }
        state.set_runtime(Runtime::Android);
        assert_eq!(current(&state), "Profile 2");
        assert_eq!(state.account(), "Rosemary profile");
    }

    #[test]
    fn usernames_belong_to_the_profile_and_its_runtime() {
        let state: AppState = gtk::glib::Object::new();
        state.set_runtime(Runtime::Android);
        set_username(&state, MAIN_ACCOUNT, "@First_player");
        state.set_runtime(Runtime::Yx);
        assert_eq!(username(&state, MAIN_ACCOUNT), None);
        set_username(&state, MAIN_ACCOUNT, "Other_player");
        assert_eq!(
            username(&state, MAIN_ACCOUNT).as_deref(),
            Some("Other_player")
        );
        state.set_runtime(Runtime::Android);
        assert_eq!(
            username(&state, MAIN_ACCOUNT).as_deref(),
            Some("First_player")
        );
    }

    #[test]
    fn each_account_keeps_its_own_session() {
        let root = tempfile::tempdir().unwrap();
        let prefix = root.path().join("prefix");
        let names = ["main", "first", "second", "third", "fourth", "fifth"];
        let profiles = names.map(|name| root.path().join(name));

        sign_in(&prefix, names[0]);
        for index in 1..names.len() {
            swap(&prefix, &profiles[index - 1], &profiles[index]).unwrap();
            assert_eq!(session(&prefix), None);
            sign_in(&prefix, names[index]);
        }

        let mut current = names.len() - 1;
        for (index, arriving) in profiles.iter().enumerate() {
            swap(&prefix, &profiles[current], arriving).unwrap();
            assert_eq!(session(&prefix).as_deref(), Some(names[index]));
            current = index;
        }
    }

    #[test]
    fn a_failed_switch_changes_nothing() {
        let root = std::env::temp_dir().join(format!("xylarblox-stuck-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let [prefix, first, second] = ["prefix", "first", "second"].map(|name| root.join(name));

        sign_in(&prefix, "one");
        sign_in(&first, "in the way");
        assert!(swap(&prefix, &first, &second).is_err());
        assert_eq!(session(&prefix).as_deref(), Some("one"));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_switch_that_fails_halfway_puts_everything_back() {
        let root = std::env::temp_dir().join(format!("xylarblox-halfway-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let [prefix, first, second] = ["prefix", "first", "second"].map(|name| root.join(name));
        let cookies_of = |directory: &Path, user: &str| {
            directory
                .join(USERS_INSIDE_PREFIX)
                .join(user)
                .join(COOKIES_INSIDE_USER)
        };
        let users = ["a", "b", "c"];
        for user in users {
            fs::create_dir_all(cookies_of(&prefix, user)).unwrap();
        }
        let last_moved = fs::read_dir(prefix.join(USERS_INSIDE_PREFIX))
            .unwrap()
            .last()
            .unwrap()
            .unwrap()
            .file_name();
        fs::create_dir_all(cookies_of(&first, last_moved.to_str().unwrap())).unwrap();

        assert!(swap(&prefix, &first, &second).is_err());
        for user in users {
            assert!(cookies_of(&prefix, user).is_dir(), "{user}");
        }

        fs::remove_dir_all(&root).unwrap();
    }
}
