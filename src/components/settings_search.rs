use crate::localization::tr;
use crate::utils::{scroll_into_view_once_shown, scrollable};
use adw::prelude::*;
use gtk::glib;
use std::cell::RefCell;
use std::rc::Rc;

const FIND_SHORTCUT: &str = "<Control>f";
const MOST_SHOWN_RESULTS: usize = 30;
const SECTIONS_PAGE: &str = "sections";
const RESULTS_PAGE: &str = "results";
const NOTHING_FOUND_PAGE: &str = "nothing-found";

#[derive(Clone)]
struct Setting {
    title: String,
    details: String,
    place: String,
    row: adw::PreferencesRow,
    section: gtk::Widget,
}

pub struct SettingsSearch {
    pub entry: gtk::SearchEntry,
    pub content: gtk::Stack,
}

pub fn settings_search(
    sections: &adw::ViewStack,
    fill_sections: impl Fn() + 'static,
) -> SettingsSearch {
    let entry = gtk::SearchEntry::builder()
        .placeholder_text(tr("Find a setting"))
        .tooltip_text(tr("Ctrl+F"))
        .build();
    let results = adw::PreferencesGroup::builder()
        .margin_top(12)
        .margin_bottom(12)
        .build();
    let nothing_found = adw::StatusPage::builder()
        .icon_name("xb-search-symbolic")
        .title(tr("Nothing found"))
        .description(tr(
            "Expert options only show up here once they're turned on in General.",
        ))
        .build();

    let content = gtk::Stack::builder().hexpand(true).vexpand(true).build();
    content.add_named(sections, Some(SECTIONS_PAGE));
    content.add_named(&scrollable(&results), Some(RESULTS_PAGE));
    content.add_named(&nothing_found, Some(NOTHING_FOUND_PAGE));

    let shown_rows: Rc<RefCell<Vec<adw::ActionRow>>> = Rc::default();
    entry.connect_search_changed(glib::clone!(
        #[weak]
        sections,
        #[weak]
        content,
        #[weak]
        results,
        #[strong]
        shown_rows,
        move |entry| {
            for row in shown_rows.take() {
                results.remove(&row);
            }
            let words = words_in(&entry.text());
            if words.is_empty() {
                content.set_visible_child_name(SECTIONS_PAGE);
                return;
            }
            fill_sections();
            let rows: Vec<adw::ActionRow> = matching(settings_in(&sections), &words)
                .into_iter()
                .map(|setting| result_row(setting, entry, &sections))
                .collect();
            for row in &rows {
                results.add(row);
            }
            content.set_visible_child_name(if rows.is_empty() {
                NOTHING_FOUND_PAGE
            } else {
                RESULTS_PAGE
            });
            shown_rows.replace(rows);
        }
    ));
    entry.connect_activate(move |_| {
        let best = shown_rows.borrow().first().cloned();
        if let Some(best) = best {
            adw::prelude::ActionRowExt::activate(&best);
        }
    });
    entry.connect_stop_search(|entry| entry.set_text(""));
    entry.add_controller(find_shortcut(&entry));

    SettingsSearch { entry, content }
}

fn find_shortcut(entry: &gtk::SearchEntry) -> gtk::ShortcutController {
    let focus_entry = gtk::CallbackAction::new(glib::clone!(
        #[weak]
        entry,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, _| {
            if !entry.is_mapped() {
                return glib::Propagation::Proceed;
            }
            entry.grab_focus();
            glib::Propagation::Stop
        }
    ));
    let shortcuts = gtk::ShortcutController::new();
    shortcuts.set_scope(gtk::ShortcutScope::Global);
    shortcuts.add_shortcut(gtk::Shortcut::new(
        gtk::ShortcutTrigger::parse_string(FIND_SHORTCUT),
        Some(focus_entry),
    ));
    shortcuts
}

fn result_row(
    setting: Setting,
    entry: &gtk::SearchEntry,
    sections: &adw::ViewStack,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(&setting.title)
        .subtitle(&setting.place)
        .use_markup(false)
        .activatable(true)
        .build();
    row.add_suffix(&gtk::Image::from_icon_name("xb-chevron-right-symbolic"));
    row.connect_activated(glib::clone!(
        #[weak]
        entry,
        #[weak]
        sections,
        move |_| {
            entry.set_text("");
            sections.set_visible_child(&setting.section);
            reveal(&setting.row);
        }
    ));
    row
}

fn reveal(row: &adw::PreferencesRow) {
    let mut ancestor = row.parent();
    while let Some(widget) = ancestor {
        if let Some(expander) = widget.downcast_ref::<adw::ExpanderRow>() {
            expander.set_expanded(true);
        }
        ancestor = widget.parent();
    }
    scroll_into_view_once_shown(row);
    glib::idle_add_local_once(glib::clone!(
        #[weak]
        row,
        move || {
            row.grab_focus();
            if let Some(window) = row.root().and_downcast::<gtk::Window>() {
                gtk::prelude::GtkWindowExt::set_focus_visible(&window, true);
            }
        }
    ));
}

fn settings_in(sections: &adw::ViewStack) -> Vec<Setting> {
    let mut settings = Vec::new();
    for page in sections.pages().iter::<adw::ViewStackPage>().flatten() {
        if page.is_visible() {
            let section = page.child();
            let place = page.title().unwrap_or_default().to_string();
            collect_settings(&section, &section, &place, None, &mut settings);
        }
    }
    settings
}

fn collect_settings(
    widget: &gtk::Widget,
    section: &gtk::Widget,
    place: &str,
    title_around: Option<&str>,
    settings: &mut Vec<Setting>,
) {
    if !widget.get_visible() || widget.is::<gtk::Popover>() {
        return;
    }
    let group_place = widget
        .downcast_ref::<adw::PreferencesGroup>()
        .map(|group| without_markup(&group.title()))
        .filter(|title| !title.is_empty())
        .map(|title| format!("{place} • {title}"));
    let place = group_place.as_deref().unwrap_or(place);

    let title = widget.downcast_ref::<adw::PreferencesRow>().map(|row| {
        let title = if row.uses_markup() {
            without_markup(&row.title())
        } else {
            row.title().to_string()
        };
        if !title.is_empty() && title_around != Some(title.as_str()) {
            settings.push(Setting {
                title: title.clone(),
                details: subtitle_of(row),
                place: place.to_owned(),
                row: row.clone(),
                section: section.clone(),
            });
        }
        title
    });
    let title_around = title.as_deref().or(title_around);

    let mut child = widget.first_child();
    while let Some(widget) = child {
        collect_settings(&widget, section, place, title_around, settings);
        child = widget.next_sibling();
    }
}

fn without_markup(text: &str) -> String {
    gtk::pango::parse_markup(text, '\0')
        .map(|(_, plain, _)| plain.to_string())
        .unwrap_or_else(|_| text.to_owned())
}

fn subtitle_of(row: &adw::PreferencesRow) -> String {
    if row.has_property_with_type("subtitle", String::static_type()) {
        row.property::<Option<String>>("subtitle")
            .unwrap_or_default()
    } else {
        String::new()
    }
}

fn words_in(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

fn matching(settings: Vec<Setting>, words: &[String]) -> Vec<Setting> {
    let mut found: Vec<(Match, Setting)> = settings
        .into_iter()
        .filter_map(|setting| {
            let quality = match_of(words, &setting.title, &setting.details, &setting.place)?;
            Some((quality, setting))
        })
        .collect();
    found.sort_by_key(|(quality, _)| *quality);
    found.truncate(MOST_SHOWN_RESULTS);
    found.into_iter().map(|(_, setting)| setting).collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    StartOfTitle,
    Title,
    Description,
}

fn match_of(words: &[String], title: &str, details: &str, place: &str) -> Option<Match> {
    let title = title.to_lowercase();
    if words.iter().all(|word| title.contains(word)) {
        let begins = words.first().is_some_and(|word| title.starts_with(word));
        return Some(if begins {
            Match::StartOfTitle
        } else {
            Match::Title
        });
    }
    let everything = format!("{title}\n{details}\n{place}").to_lowercase();
    words
        .iter()
        .all(|word| everything.contains(word))
        .then_some(Match::Description)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Option<Match> {
        match_of(
            &words_in(text),
            "Block voice chat",
            "Calls to Roblox's servers fail",
            "Privacy • Network",
        )
    }

    #[test]
    fn titles_are_shown_without_markup() {
        assert_eq!(
            without_markup("Keyboard, mouse &amp; window"),
            "Keyboard, mouse & window"
        );
        assert_eq!(without_markup("Mouse & window"), "Mouse & window");
    }

    #[test]
    fn titles_match_better_than_descriptions() {
        assert_eq!(found("block"), Some(Match::StartOfTitle));
        assert_eq!(found("CHAT voice"), Some(Match::Title));
        assert_eq!(found("servers"), Some(Match::Description));
        assert_eq!(found("voice network"), Some(Match::Description));
        assert_eq!(found("voice discord"), None);
        assert!(Match::StartOfTitle < Match::Title && Match::Title < Match::Description);
    }
}
