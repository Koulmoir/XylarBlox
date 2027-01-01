use super::background::run_quietly;
use super::{account, accounts, prefix, roblox_web, session_vault, yx};
use crate::state::{AppState, Runtime};
use gtk::glib;
use serde::Deserialize;
use std::cell::Cell;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CHECK_EVERY: Duration = Duration::from_secs(3);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Clone, PartialEq, Eq)]
struct Profile {
    runtime: Runtime,
    name: String,
    rosemary_prefix: Option<PathBuf>,
}

impl Profile {
    fn selected(state: &AppState) -> Self {
        Self {
            runtime: state.runtime(),
            name: accounts::current(state),
            rosemary_prefix: prefix::directory_for(&state.prefix()),
        }
    }

    fn username(&self) -> Option<String> {
        match self.runtime {
            Runtime::Rosemary => {
                username_for_cookie(account::session_cookie(self.rosemary_prefix.as_deref()?)?)
            }
            Runtime::Android => android_username(&session_vault::android_identity(&self.name)?),
            Runtime::Yx => {
                let path =
                    yx::profile_root(&self.name).join("data/yx/cookies/com.roblox.RobloxPlayer");
                let cookies = fs::read_to_string(path).ok()?;
                let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
                username_for_cookie(yx_cookie(&cookies, now)?.to_owned())
            }
        }
    }
}

struct Lookup {
    cookie: String,
    username: Option<String>,
    at: Instant,
}

static LAST_LOOKUP: Mutex<Option<Lookup>> = Mutex::new(None);

thread_local! {
    static IDENTIFYING: Cell<bool> = const { Cell::new(false) };
    static WATCHING_SIGN_IN: Cell<bool> = const { Cell::new(false) };
}

fn username_for_cookie(cookie: String) -> Option<String> {
    let cached = LAST_LOOKUP
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(last) = cached.as_ref()
        && last.cookie == cookie
        && (last.username.is_some() || last.at.elapsed() < Duration::from_secs(30))
    {
        return last.username.clone();
    }
    drop(cached);
    let session = roblox_web::Session::new(cookie.clone())?;
    let username = roblox_web::people::authenticated_name(&session).ok();
    *LAST_LOOKUP
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(Lookup {
        cookie,
        username: username.clone(),
        at: Instant::now(),
    });
    username
}

fn yx_cookie(cookies: &str, now: u64) -> Option<&str> {
    cookies
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            let [domain, path, name, value, expires, _, _, _, _, created, _] = fields.as_slice()
            else {
                return None;
            };
            (domain
                .trim_start_matches('.')
                .eq_ignore_ascii_case("roblox.com")
                && *path == "/"
                && name
                    .trim_start_matches('.')
                    .eq_ignore_ascii_case("ROBLOSECURITY")
                && !value.is_empty()
                && expires.parse::<u64>().is_ok_and(|expiry| expiry > now))
            .then(|| (created.parse::<u64>().unwrap_or_default(), *value))
        })
        .max_by_key(|(created, _)| *created)
        .map(|(_, value)| value)
}

fn android_username(contents: &str) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Identity {
        schema: u32,
        user_id: u64,
        username: String,
    }

    let identity: Identity = serde_json::from_str(contents).ok()?;
    (identity.schema == 1 && identity.user_id > 0 && !identity.username.is_empty())
        .then_some(identity.username)
}

pub fn identify(state: &AppState) {
    if IDENTIFYING.replace(true) {
        return;
    }
    let profile = Profile::selected(state);
    let source = profile.clone();
    let state = state.clone();
    run_quietly(
        move || Ok(source.username()),
        move |result| {
            IDENTIFYING.set(false);
            if Profile::selected(&state) != profile {
                identify(&state);
            } else if let Ok(Some(username)) = result {
                accounts::set_username(&state, &profile.name, &username);
            }
        },
    );
}

pub fn watch_sign_in(state: &AppState) {
    if WATCHING_SIGN_IN.replace(true) {
        return;
    }
    let profile = Profile::selected(state);
    let state = state.clone();
    glib::spawn_future_local(async move {
        let started = Instant::now();
        while Profile::selected(&state) == profile {
            identify(&state);
            if (!state.busy() && !state.running()) || started.elapsed() >= SIGN_IN_TIMEOUT {
                break;
            }
            glib::timeout_future(CHECK_EVERY).await;
        }
        WATCHING_SIGN_IN.set(false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yx_uses_the_newest_valid_roblox_session() {
        let cookies = concat!(
            ".roblox.com\t/\t.ROBLOSECURITY\tolder\t20\t1\t1\t0\t\t1\t\n",
            ".roblox.com\t/\t.ROBLOSECURITY\tcurrent\t20\t1\t1\t0\t\t2\t\n",
            ".roblox.com\t/\t.ROBLOSECURITY\texpired\t2\t1\t1\t0\t\t3\t\n",
            "fake-roblox.com\t/\t.ROBLOSECURITY\tforeign\t20\t1\t1\t0\t\t4\t\n"
        );
        assert_eq!(yx_cookie(cookies, 5), Some("current"));
        assert_eq!(yx_cookie(cookies, 20), None);
    }

    #[test]
    fn android_uses_a_signed_in_identity_record() {
        assert_eq!(
            android_username(r#"{"schema":1,"userId":42,"username":"Example"}"#).as_deref(),
            Some("Example")
        );
        assert_eq!(
            android_username(r#"{"schema":1,"userId":0,"username":"Guest"}"#),
            None
        );
    }
}
