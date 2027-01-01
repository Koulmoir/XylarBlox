use super::bound_rows::switch_row;
use crate::backend;
use crate::components::file_row::dialog_for;
use crate::localization::{tr, tr_format};
use crate::state::{AppState, Choice, Runtime};
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::RefCell;
use std::path::PathBuf;

pub fn section(state: &AppState) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let runtimes = adw::PreferencesGroup::builder()
        .title(tr("Runtime manager"))
        .build();
    for runtime in Runtime::ALL {
        runtimes.add(&runtime_row(state, *runtime));
    }
    let repair = switch_row(state, "automatic-repair", tr("Automatic repair"));
    repair.set_subtitle(tr(
        "Check before launch. The first check may download the runtime again.",
    ));
    runtimes.add(&repair);
    section.append(&runtimes);
    let session = adw::PreferencesGroup::builder()
        .title(tr("During the game"))
        .build();
    let close = switch_row(
        state,
        "close-window-during-game",
        tr("Close the window without stopping Roblox"),
    );
    close.set_subtitle(tr("XylarBlox stays in the background until the game ends."));
    session.add(&close);
    let reports = switch_row(state, "session-reports", tr("Session report"));
    reports.set_subtitle(tr(
        "Show duration, average CPU and peak memory after playing.",
    ));
    session.add(&reports);
    let last = adw::ActionRow::builder()
        .title(tr("Last session"))
        .use_markup(false)
        .build();
    state.follow_properties(
        &["last-report", "session-reports"],
        glib::clone!(
            #[weak]
            last,
            move |s| {
                last.set_visible(s.session_reports() && !s.last_report().is_empty());
                last.set_subtitle(&s.last_report());
            }
        ),
    );
    session.add(&last);
    let analyzer = adw::ActionRow::builder()
        .title(tr("Crash analyzer"))
        .use_markup(false)
        .build();
    let analyze = action(tr("Analyze"));
    analyze.connect_clicked(glib::clone!(
        #[weak]
        state,
        #[weak]
        analyzer,
        move |_| {
            analyzer.set_subtitle(backend::analyze_session(&state));
        }
    ));
    state.connect_log_cleared(glib::clone!(
        #[weak]
        analyzer,
        move |_| analyzer.set_subtitle("")
    ));
    analyzer.add_suffix(&analyze);
    session.add(&analyzer);
    section.append(&session);
    let backup = adw::PreferencesGroup::builder()
        .title(tr("Settings backup"))
        .build();
    let row = adw::ActionRow::builder()
        .title(tr("Launcher preferences"))
        .subtitle(tr(
            "Includes commands and environment variables. Keep the file private.",
        ))
        .build();
    for export in [true, false] {
        let label = if export { tr("Export") } else { tr("Import") };
        let button = action(label);
        button.connect_clicked(glib::clone!(
            #[weak]
            state,
            move |button| pick_file(button, &state, export)
        ));
        row.add_suffix(&button);
    }
    idle_only(state, &row);
    backup.add(&row);
    section.append(&backup);
    let message = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build();
    state.follow_properties(
        &["maintenance-result", "busy"],
        glib::clone!(
            #[weak]
            message,
            move |state| {
                message.set_visible(!state.busy() && !state.maintenance_result().is_empty());
                message.set_text(&state.maintenance_result());
            }
        ),
    );
    section.append(&message);
    section
}

fn idle_only(state: &AppState, row: &adw::ActionRow) {
    state.follow_properties(
        &["busy", "running"],
        glib::clone!(
            #[weak]
            row,
            move |state| {
                row.set_sensitive(!state.busy() && !state.running());
            }
        ),
    );
}

fn action(label: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .valign(gtk::Align::Center)
        .build()
}

fn runtime_row(state: &AppState, runtime: Runtime) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(runtime.label())
        .use_markup(false)
        .build();
    if runtime == Runtime::Yx {
        row.set_subtitle(tr("Experimental runtime from XylarBloxHQ"));
        let update = action(tr("Install or update yx"));
        update.connect_clicked(glib::clone!(
            #[weak]
            state,
            move |_| {
                state.set_maintenance_result("");
                backend::update_yx_runtime(&state);
            }
        ));
        row.add_suffix(&update);
        idle_only(state, &row);
        return row;
    }
    if !backend::runtime_managed(runtime) {
        row.set_subtitle(tr("Managed externally"));
        return row;
    }
    let repair = action(tr("Repair"));
    repair.connect_clicked(glib::clone!(
        #[weak]
        state,
        move |_| {
            state.set_maintenance_result("");
            backend::repair_runtime(&state, runtime)
        }
    ));
    let versions = action(tr("Versions"));
    versions.add_css_class("suggested-action");
    versions.connect_clicked(glib::clone!(
        #[weak]
        state,
        move |button| {
            let Some(window) = button.root().and_downcast::<gtk::Window>() else {
                return;
            };
            state.set_maintenance_result("");
            backend::list_builds(&state, runtime, move |state, builds| {
                choose_version(state, &window, runtime, builds)
            });
        }
    ));
    row.add_suffix(&repair);
    row.add_suffix(&versions);
    idle_only(state, &row);
    state.follow_properties(
        &[
            "busy",
            "running",
            "android-engine-version",
            "rosemary-installed",
        ],
        glib::clone!(
            #[weak]
            row,
            #[weak]
            repair,
            move |_| {
                let version = backend::runtime_record(runtime);
                repair.set_sensitive(version.is_some());
                let text = match version {
                    Some(version) if backend::runtime_fixed(runtime) => {
                        tr_format!("{version} · Pinned", version = version)
                    }
                    Some(version) => version,
                    None => tr("Not installed").to_owned(),
                };
                row.set_subtitle(&text);
            }
        ),
    );
    row
}

fn choose_version(
    state: &AppState,
    window: &gtk::Window,
    runtime: Runtime,
    builds: Vec<backend::Build>,
) {
    let labels: Vec<_> = builds.iter().map(backend::Build::version).collect();
    let choices = gtk::DropDown::from_strings(&labels);
    let dialog = adw::AlertDialog::builder()
        .heading(runtime.label())
        .body(tr(
            "The first version updates automatically. Older versions stay pinned.",
        ))
        .extra_child(&choices)
        .build();
    dialog.add_response("cancel", tr("Cancel"));
    dialog.add_response("install", tr("Install"));
    dialog.set_response_appearance("install", adw::ResponseAppearance::Suggested);
    dialog.set_close_response("cancel");
    let available = RefCell::new(Some(builds));
    dialog.connect_response(
        Some("install"),
        glib::clone!(
            #[weak]
            state,
            move |_, _| {
                let selected = choices.selected() as usize;
                if let Some(build) = available
                    .take()
                    .and_then(|list| list.into_iter().nth(selected))
                {
                    backend::install_build(&state, build, selected != 0);
                }
            }
        ),
    );
    dialog.present(Some(window));
}

fn pick_file(button: &gtk::Button, state: &AppState, export: bool) {
    let Some(window) = button.root().and_downcast::<gtk::Window>() else {
        return;
    };
    state.set_maintenance_result("");
    let dialog = dialog_for(&["json"]);
    if export {
        dialog.set_initial_name(Some("XylarBlox.json"));
        dialog.save(
            Some(&window),
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak]
                state,
                move |result| {
                    if let Some(path) = result.ok().and_then(|f| f.path()) {
                        backend::export_settings(&state, path);
                    }
                }
            ),
        );
    } else {
        dialog.open(
            Some(&window),
            gio::Cancellable::NONE,
            glib::clone!(
                #[weak]
                state,
                #[weak]
                window,
                move |result| {
                    if let Some(path) = result.ok().and_then(|f| f.path()) {
                        confirm_import(&state, &window, path);
                    }
                }
            ),
        );
    }
}

fn confirm_import(state: &AppState, window: &gtk::Window, path: PathBuf) {
    let dialog=adw::AlertDialog::builder()
        .heading(tr("Replace settings and close XylarBlox?"))
        .body(tr("Only import trusted files. Commands can run at launch. Your current settings will be saved as before-import.json."))
        .build();
    dialog.add_response("cancel", tr("Cancel"));
    dialog.add_response("import", tr("Import"));
    dialog.set_response_appearance("import", adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    dialog.connect_response(
        Some("import"),
        glib::clone!(
            #[weak]
            state,
            move |_, _| backend::import_settings(&state, path.clone())
        ),
    );
    dialog.present(Some(window));
}
