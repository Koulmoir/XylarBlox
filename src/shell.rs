use crate::components::settings_search::settings_search;
use crate::theme::Theme;
use adw::prelude::*;
use gtk::glib;

pub struct Settings {
    pub entry: gtk::SearchEntry,
    pub content: gtk::Box,
}

pub fn layout(
    toolbar: &adw::ToolbarView,
    pages: &adw::ViewStack,
    settings: &Settings,
    workspace: &impl IsA<gtk::Widget>,
) {
    use crate::components::{navigation_rail, window_controls};

    toolbar.add_css_class("launcher-shell");
    let compact = navigation_rail::compact_button();
    compact.set_halign(gtk::Align::Start);
    let navigation = gtk::Box::new(gtk::Orientation::Vertical, 0);
    navigation.append(&compact);
    navigation.append(&navigation_rail::rail(pages, &settings.entry, &compact));

    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.add_css_class("launcher-workspace");
    row.append(&navigation);
    workspace.set_hexpand(true);
    workspace.set_margin_top(44);
    row.append(workspace);

    let controls = window_controls::controls();
    controls.set_halign(gtk::Align::End);
    controls.set_valign(gtk::Align::Start);
    let layout = gtk::Overlay::builder().child(&row).build();
    layout.add_overlay(&controls);
    toolbar.set_content(Some(&layout));
}

pub fn settings(stack: &adw::ViewStack, fill_sections: impl Fn() + 'static) -> Settings {
    let search = settings_search(stack, fill_sections);
    let sections = adw::ViewSwitcherSidebar::builder()
        .stack(stack)
        .width_request(220)
        .build();
    let popover = gtk::Popover::builder().child(&sections).build();
    let selector = gtk::MenuButton::builder()
        .popover(&popover)
        .direction(gtk::ArrowType::Down)
        .halign(gtk::Align::Start)
        .css_classes(["settings-sections"])
        .build();
    let set_title = glib::clone!(
        #[weak]
        selector,
        move |stack: &adw::ViewStack| {
            let title = stack
                .visible_child()
                .and_then(|child| stack.page(&child).title());
            selector.set_label(&title.unwrap_or_default());
        }
    );
    set_title(stack);
    stack.connect_visible_child_notify(set_title);
    sections.connect_activated(glib::clone!(
        #[weak]
        popover,
        move |_| popover.popdown()
    ));
    search.entry.connect_search_changed(glib::clone!(
        #[weak]
        selector,
        move |entry| selector.set_visible(entry.text().trim().is_empty())
    ));

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .css_classes(["settings-page"])
        .build();
    content.append(&crate::components::header::settings_search_bar(
        &search.entry,
    ));
    content.append(
        &adw::Clamp::builder()
            .maximum_size(600)
            .child(&selector)
            .build(),
    );
    content.append(&search.content);
    crate::utils::unfocus_on_outside_click(&content);
    Settings {
        entry: search.entry,
        content,
    }
}

pub fn surface(content: &impl IsA<gtk::Widget>, state: &crate::state::AppState) -> gtk::Overlay {
    let backdrop = crate::components::glass::backdrop(state);
    let backgrounds = gtk::Stack::new();
    backgrounds.add_named(
        &crate::components::line_field_backdrop::line_field_backdrop(),
        Some("monochrome"),
    );
    backgrounds.add_named(&backdrop, Some("glass"));
    backgrounds.add_named(
        &crate::components::scenery::scenery_backdrop(state),
        Some("scenery"),
    );
    #[cfg(target_os = "linux")]
    backgrounds.add_named(
        &crate::components::drifting::drifting_with_the_pages(
            &crate::components::video_backdrop::video_backdrop(state),
            state,
        ),
        Some("video"),
    );
    state.follow_properties(
        &["theme", "theme-video"],
        gtk::glib::clone!(
            #[weak]
            backgrounds,
            move |state| {
                backgrounds.set_visible_child_name(match state.theme() {
                    Theme::Monochrome => "monochrome",
                    Theme::MacTahoe | Theme::Noctalia => "glass",
                    #[cfg(target_os = "linux")]
                    theme if theme.is_video() && !state.theme_video().is_empty() => "video",
                    theme if theme.is_video() => "monochrome",
                    _ => "scenery",
                });
            }
        ),
    );
    let overlay = gtk::Overlay::builder().child(&backgrounds).build();
    state.follow_properties(
        &["theme"],
        glib::clone!(
            #[weak]
            overlay,
            move |state| {
                for theme in Theme::ALL {
                    overlay.remove_css_class(theme.css_class());
                }
                overlay.add_css_class(state.theme().css_class());
            }
        ),
    );
    overlay.add_overlay(content);
    overlay.set_measure_overlay(content, true);
    crate::components::glass::track_pointer(&overlay);
    overlay
}

#[cfg(target_os = "macos")]
pub fn animate_page(page: &gtk::Widget) {
    if !gtk::Settings::default().is_some_and(|settings| settings.is_gtk_enable_animations()) {
        page.set_opacity(1.0);
        return;
    }
    page.set_opacity(0.0);
    let started = std::time::Instant::now();
    page.add_tick_callback(move |page, _| {
        let t = (started.elapsed().as_secs_f64() / 0.16).min(1.0);
        page.set_opacity(1.0 - (1.0 - t).powi(3));
        if t >= 1.0 {
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}
