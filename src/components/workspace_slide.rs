use crate::state::AppState;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, graphene, gsk};
use std::cell::{Cell, OnceCell, RefCell};

const DURATION_IN_MILLISECONDS: u32 = 340;
const SHUTTER_IN_MILLISECONDS: f64 = 4.0;
const SPEED_AT_THE_START: f64 = 5.0;
const SLOWDOWN_OF_EASE_OUT_QUINT: f64 = 0.8;
const SMALLEST_VISIBLE_SMEAR: f64 = 2.0;
const LARGEST_GAP_BETWEEN_COPIES: f64 = 6.0;
const MOST_COPIES: usize = 4;
mod imp {
    use super::*;

    #[derive(Default)]
    pub struct WorkspaceSlide {
        pub(super) pages: OnceCell<adw::ViewStack>,
        pub(super) animation: OnceCell<adw::TimedAnimation>,
        pub(super) progress: Cell<f64>,
        pub(super) direction: Cell<f64>,
        pub(super) position: Cell<u32>,
        pub(super) drift: Cell<(f64, f64)>,
        pub(super) state: OnceCell<AppState>,
        pub(super) leaving: RefCell<Option<gsk::RenderNode>>,
        pub(super) page: RefCell<Option<gsk::RenderNode>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WorkspaceSlide {
        const NAME: &'static str = "XylarBloxWorkspaceSlide";
        type Type = super::WorkspaceSlide;
        type ParentType = gtk::Widget;

        fn class_init(class: &mut Self::Class) {
            class.set_layout_manager_type::<gtk::BinLayout>();
        }
    }

    impl ObjectImpl for WorkspaceSlide {
        fn dispose(&self) {
            if let Some(pages) = self.pages.get() {
                pages.unparent();
            }
        }
    }

    impl WidgetImpl for WorkspaceSlide {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let Some(pages) = self.pages.get() else {
                return;
            };
            let slide = self.obj();
            let page = gtk::Snapshot::new();
            slide.snapshot_child(pages, &page);
            let page = page.to_node();
            let height = f64::from(slide.height());
            let travelled = self.progress.get();
            let leaving = self.leaving.borrow();
            if let Some(previous) = leaving.as_ref().filter(|_| travelled < 1.0) {
                let frame = gtk::Snapshot::new();
                let direction = self.direction.get();
                let (outgoing, incoming) = offsets(direction, travelled, height);
                append_moved(&frame, Some(previous), outgoing);
                append_moved(&frame, page.as_ref(), incoming);
                if let Some(drawn) = frame.to_node() {
                    snapshot.push_clip(&graphene::Rect::new(
                        0.0,
                        0.0,
                        slide.width() as f32,
                        height as f32,
                    ));
                    append_smeared(snapshot, &drawn, smear_length(travelled, height));
                    snapshot.pop();
                }
            } else if let Some(current) = &page {
                snapshot.append_node(current);
            }
            self.page.replace(page);
        }
    }
}

glib::wrapper! {
    pub struct WorkspaceSlide(ObjectSubclass<imp::WorkspaceSlide>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

fn offsets(direction: f64, progress: f64, height: f64) -> (f64, f64) {
    let outgoing = (-direction * progress * height).round();
    (outgoing, outgoing + direction * height)
}

#[test]
fn page_edges_meet_without_overlap_in_both_directions() {
    for direction in [-1.0, 1.0] {
        for step in 0..=100 {
            let (outgoing, incoming) = offsets(direction, step as f64 / 100.0, 720.0);
            assert_eq!(incoming - outgoing, direction * 720.0);
        }
        assert_eq!(offsets(direction, 1.0, 720.0).1, 0.0);
    }
}

fn smear_length(progress: f64, height: f64) -> f64 {
    let initial =
        SPEED_AT_THE_START * height * SHUTTER_IN_MILLISECONDS / f64::from(DURATION_IN_MILLISECONDS);
    initial.min(18.0) * (1.0 - progress).max(0.0).powf(SLOWDOWN_OF_EASE_OUT_QUINT)
}

fn append_moved(snapshot: &gtk::Snapshot, node: Option<&gsk::RenderNode>, distance: f64) {
    if let Some(node) = node {
        snapshot.save();
        snapshot.translate(&graphene::Point::new(0.0, distance as f32));
        snapshot.append_node(node);
        snapshot.restore();
    }
}

fn copies_for(smear: f64) -> usize {
    ((smear / LARGEST_GAP_BETWEEN_COPIES).ceil() as usize)
        .next_power_of_two()
        .clamp(2, MOST_COPIES)
}

fn append_smeared(snapshot: &gtk::Snapshot, drawn: &gsk::RenderNode, smear: f64) {
    if smear < SMALLEST_VISIBLE_SMEAR {
        snapshot.append_node(drawn);
        return;
    }
    let copies = copies_for(smear);
    let gap = smear / (copies - 1) as f64;
    append_average_of_copies(snapshot, drawn, -smear / 2.0, gap, copies);
}

fn append_average_of_copies(
    snapshot: &gtk::Snapshot,
    drawn: &gsk::RenderNode,
    offset: f64,
    gap: f64,
    copies: usize,
) {
    if copies == 1 {
        snapshot.save();
        snapshot.translate(&graphene::Point::new(0.0, offset as f32));
        snapshot.append_node(drawn);
        snapshot.restore();
        return;
    }
    let half = copies / 2;
    snapshot.push_cross_fade(0.5);
    append_average_of_copies(snapshot, drawn, offset, gap, half);
    snapshot.pop();
    append_average_of_copies(snapshot, drawn, offset + gap * half as f64, gap, half);
    snapshot.pop();
}

pub fn workspace_slide(pages: &adw::ViewStack, state: &AppState) -> WorkspaceSlide {
    let slide: WorkspaceSlide = glib::Object::builder()
        .property("overflow", gtk::Overflow::Hidden)
        .build();
    pages.set_enable_transitions(false);
    pages.set_parent(&slide);
    let inner = slide.imp();
    inner.position.set(position_of_visible_page(pages));
    inner
        .state
        .set(state.clone())
        .expect("the state is set only here");
    inner
        .pages
        .set(pages.clone())
        .expect("the pages are set only here");
    inner
        .animation
        .set(slide_animation(&slide))
        .expect("the animation is set only here");
    pages.connect_visible_child_notify(glib::clone!(
        #[weak]
        slide,
        move |pages| slide.move_to(position_of_visible_page(pages))
    ));
    slide
}

impl WorkspaceSlide {
    fn move_to(&self, position: u32) {
        let inner = self.imp();
        let earlier = inner.position.replace(position);
        if earlier == position {
            return;
        }
        inner
            .direction
            .set(if position > earlier { 1.0 } else { -1.0 });
        if let Some(state) = inner.state.get() {
            let last = inner.pages.get().map_or(0, |pages| pages.pages().n_items());
            let destination = f64::from(position) / f64::from(last.saturating_sub(1).max(1));
            inner.drift.set((state.page_position(), destination));
        }
        if let Some(animation) = inner.animation.get() {
            animation.reset();
            inner.leaving.replace(inner.page.take());
            inner.progress.set(0.0);
            animation.play();
        }
    }
}

fn slide_animation(slide: &WorkspaceSlide) -> adw::TimedAnimation {
    let target = adw::CallbackAnimationTarget::new(glib::clone!(
        #[weak]
        slide,
        move |progress| {
            let inner = slide.imp();
            inner.progress.set(progress);
            if let Some(state) = inner.state.get() {
                let (from, to) = inner.drift.get();
                state.set_page_position(from + (to - from) * progress);
            }
            slide.queue_draw();
        }
    ));
    let animation = adw::TimedAnimation::builder()
        .widget(slide)
        .value_from(0.0)
        .value_to(1.0)
        .duration(DURATION_IN_MILLISECONDS)
        .easing(adw::Easing::EaseOutQuint)
        .target(&target)
        .build();
    animation.connect_done(glib::clone!(
        #[weak]
        slide,
        move |_| {
            slide.imp().leaving.take();
            slide.imp().progress.set(1.0);
            slide.queue_draw();
        }
    ));
    animation
}

fn position_of_visible_page(pages: &adw::ViewStack) -> u32 {
    let visible = pages.visible_child();
    pages
        .pages()
        .iter::<adw::ViewStackPage>()
        .flatten()
        .position(|page| Some(page.child()) == visible)
        .unwrap_or_default() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_smear_is_strongest_at_the_start_and_gone_at_the_end() {
        let lengths = [0.0, 0.5, 0.9, 1.0].map(|progress| smear_length(progress, 1200.0));
        assert!(lengths.is_sorted_by(|earlier, later| earlier > later));
        assert!(lengths[0] > SMALLEST_VISIBLE_SMEAR);
        assert_eq!(lengths[3], 0.0);
    }

    #[test]
    fn longer_smears_use_more_copies_up_to_a_limit() {
        assert_eq!(
            [3.0, 20.0, 40.0, 900.0].map(copies_for),
            [2, 4, 4, MOST_COPIES]
        );
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires a GTK display"]
fn rapid_switches_leave_only_the_last_page() {
    adw::init().unwrap();
    let state: AppState = glib::Object::new();
    let pages = adw::ViewStack::new();
    for name in ["Home", "Settings", "Downloads"] {
        pages.add_named(&gtk::Label::new(Some(name)), Some(name));
    }
    let slide = workspace_slide(&pages, &state);
    let window = gtk::Window::builder()
        .child(&slide)
        .default_width(640)
        .default_height(360)
        .build();
    window.present();
    let pump = |ms| {
        let context = glib::MainContext::default();
        let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        while std::time::Instant::now() < end {
            context.iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    };
    pump(100);
    for _ in 0..8 {
        for name in ["Home", "Settings", "Downloads"] {
            pages.set_visible_child_name(name);
            pump(35);
        }
    }
    pump(500);
    assert_eq!(pages.visible_child_name().as_deref(), Some("Downloads"));
    assert!(slide.imp().leaving.borrow().is_none());
    assert!(slide.imp().page.borrow().is_some());
    assert_eq!(state.page_position(), 1.0);
    window.close();
}
