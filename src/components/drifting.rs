use crate::state::AppState;
use gtk::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{glib, graphene};
use std::cell::{Cell, OnceCell};

fn framing(height: f32, position: f64) -> (f32, f32) {
    let travel = (height * 0.045).min(60.0);
    let offset = position.clamp(0.0, 1.0) as f32 * travel;
    (1.0 + travel / height.max(1.0), offset)
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Drifting {
        pub(super) content: OnceCell<gtk::Widget>,
        pub(super) position: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Drifting {
        const NAME: &'static str = "XylarBloxDrifting";
        type Type = super::Drifting;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for Drifting {
        fn dispose(&self) {
            if let Some(content) = self.content.get() {
                content.unparent();
            }
        }
    }

    impl WidgetImpl for Drifting {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(content) = self.content.get() else {
                return;
            };
            let (width, height) = (self.obj().width() as f32, self.obj().height() as f32);
            let (scale, offset) = framing(height, self.position.get());
            snapshot.translate(&graphene::Point::new(-(scale - 1.0) * width / 2.0, -offset));
            snapshot.scale(scale, scale);
            self.obj().snapshot_child(content, snapshot);
            let dim = self.position.get().clamp(0.0, 1.0) as f32 * 0.17;
            snapshot.append_color(
                &gtk::gdk::RGBA::new(0.0, 0.0, 0.0, dim),
                &graphene::Rect::new(0.0, 0.0, width, height),
            );
        }
    }
}

glib::wrapper! {
    pub struct Drifting(ObjectSubclass<imp::Drifting>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

pub fn drifting_with_the_pages(content: &impl IsA<gtk::Widget>, state: &AppState) -> Drifting {
    let drifting: Drifting = glib::Object::builder()
        .property("overflow", gtk::Overflow::Hidden)
        .property("can-target", false)
        .build();
    content.set_parent(&drifting);
    drifting
        .imp()
        .content
        .set(content.clone().upcast())
        .expect("the content is set only here");
    state.follow_properties(
        &["page-position"],
        glib::clone!(
            #[weak]
            drifting,
            move |state| {
                drifting.imp().position.set(state.page_position());
                drifting.queue_draw();
            }
        ),
    );
    drifting
}

#[cfg(test)]
mod tests {
    #[test]
    fn drift_keeps_the_window_covered() {
        for height in [320.0, 720.0, 1080.0, 2160.0] {
            for position in [-0.1, 0.0, 0.5, 1.0, 1.1] {
                let (scale, y) = super::framing(height, position);
                assert!((0.0..=60.0).contains(&y));
                assert!(height * scale - y >= height - 0.001);
            }
        }
    }
}
