use crate::backend::video_themes::{VIDEO_EXTENSIONS, fetch, presets};
use crate::components::{file_row::dialog_for, video_backdrop::reason_for_failure};
use crate::localization::tr;
use crate::state::{AppState, Theme};
use adw::prelude::*;
use gtk::{gio, glib};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

fn button(icon: &str, tooltip: &str) -> gtk::Button {
    gtk::Button::builder()
        .icon_name(icon)
        .tooltip_text(tooltip)
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build()
}

fn choices(files: &[String], has_previous: bool) -> impl Iterator<Item = (Theme, &str)> {
    let builtin = Theme::ALL.iter().copied().map(|theme| (theme, ""));
    builtin
        .clone()
        .filter(|(theme, _)| !theme.is_video())
        .chain(files.iter().map(|file| (Theme::OwnVideo, file.as_str())))
        .chain(has_previous.then_some((Theme::OwnVideo, "")))
        .chain(builtin.filter(|(theme, _)| theme.wallpaper().is_some()))
}

fn previous_name(path: &str) -> Option<&str> {
    Path::new(path).file_name()?.to_str()
}

fn position(theme: Theme, selected: &str, files: &[String], has_previous: bool) -> usize {
    let file = if theme == Theme::OwnVideo && files.iter().any(|f| f == selected) {
        selected
    } else {
        ""
    };
    choices(files, has_previous)
        .position(|choice| choice == (theme, file))
        .unwrap_or_default()
}

pub fn theme_row(state: &AppState) -> adw::ComboRow {
    let row = adw::ComboRow::builder()
        .title(tr("App theme"))
        .use_markup(false)
        .build();
    let add = button("xb-plus-symbolic", tr("Add video theme"));
    add.add_css_class("video-preset-add");
    let remove = button("xb-trash-2-symbolic", tr("Remove this preset"));
    row.add_suffix(&remove);
    row.add_suffix(&add);
    for button in [&add, &remove] {
        state
            .bind_property("busy", button, "sensitive")
            .invert_boolean()
            .sync_create()
            .build();
    }
    add.connect_clicked(glib::clone!(
        #[weak]
        state,
        move |button| {
            let window = button.root().and_downcast::<gtk::Window>();
            dialog_for(VIDEO_EXTENSIONS).open(
                window.as_ref(),
                gio::Cancellable::NONE,
                glib::clone!(
                    #[weak]
                    state,
                    #[weak]
                    button,
                    move |result| {
                        if let Some(path) = result.ok().and_then(|file| file.path()) {
                            name_dialog(&button, &state, path);
                        }
                    }
                ),
            );
        }
    ));
    remove.connect_clicked(glib::clone!(
        #[weak]
        state,
        move |button| confirm_removal(button, &state)
    ));

    let updating = Rc::new(Cell::new(false));
    state.follow_properties(
        &["video-presets", "video-theme-file"],
        glib::clone!(
            #[weak]
            row,
            #[strong]
            updating,
            move |state| {
                let files = state.video_presets();
                let path = state.video_theme_file();
                let previous = previous_name(&path);
                let labels: Vec<_> = choices(&files, previous.is_some())
                    .map(|(theme, file)| match (theme, file) {
                        (Theme::OwnVideo, "") => previous.unwrap_or_default(),
                        (Theme::OwnVideo, file) => presets::name(file),
                        _ => tr(theme.label()),
                    })
                    .collect();
                updating.set(true);
                row.set_model(Some(&gtk::StringList::new(&labels)));
                updating.set(false);
            }
        ),
    );
    state.follow_properties(
        &["theme", "video-preset", "video-presets", "video-theme-file"],
        glib::clone!(
            #[weak]
            row,
            #[weak]
            remove,
            #[strong]
            updating,
            move |state| {
                let index = position(
                    state.theme(),
                    &state.video_preset(),
                    &state.video_presets(),
                    previous_name(&state.video_theme_file()).is_some(),
                );
                updating.set(true);
                row.set_selected(index as u32);
                updating.set(false);
                remove.set_visible(
                    state.theme() == Theme::OwnVideo && presets::selected_path(state).is_some(),
                );
            }
        ),
    );
    row.connect_selected_notify(glib::clone!(
        #[strong]
        state,
        move |row| {
            if updating.get() {
                return;
            }
            if let Some((theme, file)) = choices(
                &state.video_presets(),
                previous_name(&state.video_theme_file()).is_some(),
            )
            .nth(row.selected() as usize)
            {
                if theme == Theme::OwnVideo {
                    presets::select(&state, file);
                } else {
                    state.set_theme(theme);
                    if theme.wallpaper().is_some() && state.theme_video().is_empty() {
                        fetch(&state, false);
                    }
                }
            }
        }
    ));
    row
}

fn name_dialog(parent: &gtk::Button, state: &AppState, source: PathBuf) {
    let media = gtk::MediaFile::for_filename(&source);
    media.set_muted(true);
    let preview = gtk::Picture::for_paintable(&media);
    preview.set_size_request(280, 145);
    preview.set_can_shrink(true);
    let name = gtk::Entry::builder()
        .placeholder_text(tr("Video theme name"))
        .max_length(60)
        .build();
    name.set_text(
        source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default(),
    );
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.append(&preview);
    content.append(&name);
    let dialog = adw::AlertDialog::builder()
        .heading(tr("Add video theme"))
        .extra_child(&content)
        .build();
    dialog.add_response("cancel", tr("Cancel"));
    dialog.add_response("save", tr("Save video theme"));
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");
    let validate = glib::clone!(
        #[weak]
        dialog,
        #[weak]
        name,
        #[weak]
        media,
        #[weak]
        state,
        move || {
            let valid = presets::available(&name.text(), &state.video_presets());
            let failed = media.error().is_some() || (media.is_prepared() && !media.has_video());
            dialog.set_response_enabled(
                "save",
                valid && media.is_prepared() && !failed && !state.busy(),
            );
            dialog.set_body(if failed {
                reason_for_failure(&media)
            } else if !valid {
                tr("Choose a different video name.")
            } else {
                tr("A local copy will be saved with your themes.")
            });
        }
    );
    validate();
    for property in ["prepared", "error", "has-video"] {
        let validate = validate.clone();
        media.connect_notify_local(Some(property), move |_, _| validate());
    }
    name.connect_changed(move |_| validate());
    name.connect_activate(glib::clone!(
        #[weak]
        dialog,
        move |_| {
            if dialog.is_response_enabled("save") {
                dialog.set_close_response("save");
                dialog.close();
            }
        }
    ));
    dialog.connect_response(
        Some("save"),
        glib::clone!(
            #[strong]
            state,
            move |_, _| presets::save(&state, source.clone(), name.text().trim().to_owned())
        ),
    );
    dialog.present(Some(parent));
}

fn confirm_removal(parent: &gtk::Button, state: &AppState) {
    let file = state.video_preset();
    let dialog = adw::AlertDialog::builder()
        .heading(presets::name(&file))
        .body(tr(
            "Remove this preset and its local copy? The original video will stay where it is.",
        ))
        .build();
    dialog.add_response("cancel", tr("Cancel"));
    dialog.add_response("remove", tr("Remove"));
    dialog.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    dialog.connect_response(
        Some("remove"),
        glib::clone!(
            #[strong]
            state,
            move |_, _| presets::remove(&state, &file)
        ),
    );
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_previously_chosen_file_adds_an_extra_video_entry() {
        assert_eq!(previous_name(""), None);
        assert_eq!(previous_name("/old/Night.mp4"), Some("Night.mp4"));
        let files = vec!["Alba.webm".to_owned()];
        let videos = |previous| {
            choices(&files, previous)
                .filter(|(theme, _)| *theme == Theme::OwnVideo)
                .map(|(_, file)| file)
                .collect::<Vec<_>>()
        };
        assert_eq!(videos(false), ["Alba.webm"]);
        assert_eq!(videos(true), ["Alba.webm", ""]);
        assert_eq!(position(Theme::OwnVideo, "", &[], false), 0);
    }

    #[test]
    fn builtins_and_saved_videos_keep_their_selection_when_the_order_changes() {
        let files = vec!["Alba.mp4".into(), "Oceano.webm".into()];
        for (index, (theme, file)) in choices(&files, true).enumerate() {
            assert_eq!(position(theme, file, &files, true), index);
        }
        let current = |theme, file| {
            choices(&files, true)
                .nth(position(theme, file, &files, true))
                .unwrap()
        };
        assert_eq!(
            current(Theme::Monochrome, "Alba.mp4"),
            (Theme::Monochrome, "")
        );
        assert_eq!(
            current(Theme::OwnVideo, "missing.mp4"),
            (Theme::OwnVideo, "")
        );
        assert_eq!(
            current(Theme::OwnVideo, "Oceano.webm"),
            (Theme::OwnVideo, "Oceano.webm")
        );
    }
}
