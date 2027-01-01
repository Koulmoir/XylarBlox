use crate::components::glass_lens;
use crate::localization::tr;
use crate::state::{AppState, Choice, Client, Runtime};
use adw::prelude::*;
use gtk::glib;

const DISTANCE_FROM_THE_CORNER: i32 = 18;
const GLASS_STRENGTH: f64 = 10.0;
const GLASS_STYLE: &str = "runtime-chooser";

pub fn runtime_corner(state: &AppState, client: Client) -> gtk::Widget {
    let glass = match client {
        Client::Player => {
            glass_lens::wrap(&runtime_chooser(state), state, GLASS_STRENGTH).upcast::<gtk::Widget>()
        }
        Client::Studio => glass_lens::wrap(&only_rosemary(), state, GLASS_STRENGTH).upcast(),
    };
    glass.set_halign(gtk::Align::End);
    glass.set_valign(gtk::Align::End);
    glass.set_margin_end(DISTANCE_FROM_THE_CORNER);
    glass.set_margin_bottom(DISTANCE_FROM_THE_CORNER);
    glass
}

fn runtime_chooser(state: &AppState) -> gtk::DropDown {
    let chooser = gtk::DropDown::builder()
        .model(&gtk::StringList::new(&Runtime::labels()))
        .tooltip_text(tr("What runs Roblox"))
        .css_classes([GLASS_STYLE])
        .build();
    if let Some(button) = chooser.first_child() {
        button.add_css_class("flat");
    }
    chooser.update_property(&[gtk::accessible::Property::Label(tr("What runs Roblox"))]);

    state
        .bind_property("runtime", &chooser, "selected")
        .transform_to(|_, runtime: Runtime| Some(runtime.position()))
        .transform_from(|_, position: u32| Runtime::at_position(position))
        .bidirectional()
        .sync_create()
        .build();
    state.follow_properties(
        &["busy", "running"],
        glib::clone!(
            #[weak]
            chooser,
            move |state| chooser.set_sensitive(!state.busy() && !state.running())
        ),
    );

    chooser
}

fn only_rosemary() -> gtk::Box {
    let name = gtk::Box::builder()
        .spacing(6)
        .css_classes(["locked-runtime"])
        .build();
    name.append(&gtk::Image::from_icon_name("xb-lock-keyhole-symbolic"));
    name.append(&gtk::Label::new(Some(Runtime::Rosemary.label())));
    let locked = gtk::Box::builder()
        .css_classes([GLASS_STYLE])
        .tooltip_text(tr("Studio always runs with Rosemary"))
        .build();
    locked.append(&name);
    locked
}
