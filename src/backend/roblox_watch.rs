use crate::localization::tr;
use crate::state::AppState;
use gtk::gio;
use gtk::gio::prelude::*;

const MICROPHONE_NOTIFICATION: &str = "microphone";
const MICROPHONE_ON: &str = "rosemary: microphone: on";
const MICROPHONE_OFF: &str = "rosemary: microphone: off";
const REFUSED_BY: &str = ": refused (ROSEMARY_BLOCK_HOST names it)";
const ROSEMARY_SAYS: &str = "rosemary: ";

pub fn initialize(state: &AppState) {
    state.connect_log_appended(|state, output| {
        for line in output.lines() {
            match line.trim() {
                MICROPHONE_ON => state.set_microphone_in_use(true),
                MICROPHONE_OFF => state.set_microphone_in_use(false),
                line => {
                    if let Some(host) = refused_host(line) {
                        remember_refusal(state, host);
                    }
                }
            }
        }
    });
    state.connect_notify_local(Some("microphone-in-use"), |state, _| {
        show_microphone_use(state)
    });
    state.connect_notify_local(Some("running"), |state, _| {
        if state.running() {
            state.set_refused_hosts(Vec::<String>::new());
        } else {
            state.set_microphone_in_use(false);
        }
    });
}

fn refused_host(line: &str) -> Option<&str> {
    line.strip_prefix(ROSEMARY_SAYS)?.strip_suffix(REFUSED_BY)
}

fn remember_refusal(state: &AppState, host: &str) {
    let mut hosts = state.refused_hosts();
    if !hosts.iter().any(|known| known == host) {
        hosts.push(host.to_owned());
        state.set_refused_hosts(hosts);
    }
}

fn show_microphone_use(state: &AppState) {
    let Some(application) = gio::Application::default() else {
        return;
    };
    if state.microphone_in_use() && state.notify_microphone() {
        let notification = gio::Notification::new(tr("Roblox is listening"));
        notification.set_body(Some(tr("Your microphone is on")));
        notification.set_icon(&gio::ThemedIcon::new("xb-mic-symbolic"));
        application.send_notification(Some(MICROPHONE_NOTIFICATION), &notification);
    } else {
        application.withdraw_notification(MICROPHONE_NOTIFICATION);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gtk::glib;

    #[test]
    fn rosemary_tells_about_the_microphone_and_refused_hosts() {
        let state: AppState = glib::Object::new();
        initialize(&state);
        state.append_log("rosemary: microphone: on\n");
        assert!(state.microphone_in_use());
        state.append_log(
            "rosemary: a.com: refused (ROSEMARY_BLOCK_HOST names it)\nrosemary: a.com: refused (ROSEMARY_BLOCK_HOST names it)\nrosemary: microphone: off\n",
        );
        assert!(!state.microphone_in_use());
        assert_eq!(state.refused_hosts(), ["a.com"]);
    }
}
