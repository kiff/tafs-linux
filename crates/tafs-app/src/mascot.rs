//! The mascot's Idle state, drawn from the approved still's layers and moved by the shared timing
//! (`tafs_core::mascot`): a small float, each detached piece drifting on its own, one soft blink.
//! After a change it moves for the timing's settle loops, then rests on the still until the next
//! change (`Mascot::wake`). It moves only while it's on screen. With the desktop's animations off
//! (reduced motion), it's the approved still, cut out, and stays.
//! A screen reader skips it: it's a picture, and whatever it stands for says so in words.
//!
//! A trial: only Idle, only on the preview page (`--page mascot-idle`), until the look is approved.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use tafs_core::mascot::{Idle, Pose};

const LAYERS: &str = include_str!("../assets/mascot/idle/layers.json");
const TIMING: &str = include_str!("../assets/mascot/idle/idle.timing.json");
/// Room around the drawing for the float and the drift, in canvas units: the largest move the
/// timing makes (a piece's float plus its drift), and a little more.
const MOTION_ROOM: f64 = 16.0;

/// The Idle state and its layers' pictures, read once.
struct Drawn {
    idle: Idle,
    textures: Vec<gdk::Texture>,
}

fn drawn() -> Rc<Drawn> {
    thread_local! {
        static DRAWN: RefCell<Option<Rc<Drawn>>> = const { RefCell::new(None) };
    }
    DRAWN.with(|d| {
        d.borrow_mut()
            .get_or_insert_with(|| {
                let idle = Idle::parse(LAYERS, TIMING).expect("the mascot's layers and timing");
                let textures = idle
                    .layers
                    .iter()
                    .map(|l| {
                        gdk::Texture::from_resource(&format!(
                            "/dev/kiff/tafs/mascot/idle/{}",
                            l.file
                        ))
                    })
                    .collect();
                Rc::new(Drawn { idle, textures })
            })
            .clone()
    })
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Mascot {
        /// Its side, in points.
        pub side: Cell<f64>,
        /// The frame clock's time that counts as the change, in microseconds, while it moves.
        pub start: Cell<Option<i64>>,
        /// Seconds since the last change, for this frame (kept while it's off screen).
        pub elapsed: Cell<f64>,
        /// Whether the desktop animates (reduced motion off).
        pub animate: Cell<bool>,
        pub tick: RefCell<Option<gtk::TickCallbackId>>,
        pub motion: RefCell<Option<glib::SignalHandlerId>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Mascot {
        const NAME: &'static str = "TafsMascot";
        type Type = super::Mascot;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Mascot {
        fn dispose(&self) {
            if let Some(id) = self.motion.take() {
                if let Some(settings) = gtk::Settings::default() {
                    settings.disconnect(id);
                }
            }
            if let Some(tick) = self.tick.take() {
                tick.remove();
            }
        }
    }

    impl WidgetImpl for Mascot {
        fn map(&self) {
            self.parent_map();
            self.obj().follow_motion();
        }

        fn unmap(&self) {
            // Off screen it stops; back on, it goes on from where it was.
            if let Some(tick) = self.tick.take() {
                tick.remove();
            }
            self.parent_unmap();
        }

        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let side = self.side.get().ceil() as i32;
            (side, side, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let d = drawn();
            let obj = self.obj();
            let side = self.side.get();
            // The drawing's own square (the still's empty margin left out, room kept for the
            // motion), scaled to the side and in the middle of the room it's given.
            let (bx, by, bside) = d.idle.bounds(MOTION_ROOM);
            let scale = side / bside;
            let ox = (f64::from(obj.width()) - side) / 2.0 - bx * scale;
            let oy = (f64::from(obj.height()) - side) / 2.0 - by * scale;
            let elapsed = self.elapsed.get();
            for (layer, texture) in d.idle.layers.iter().zip(&d.textures) {
                // The float's height follows the drawn size, as the simple motion's does.
                let pose = if self.animate.get() {
                    d.idle.pose_after_drawn(layer, elapsed, side, bside / side)
                } else {
                    Pose::REST
                };
                snapshot.save();
                snapshot.translate(&graphene::Point::new(
                    (ox + (layer.x + pose.dx) * scale) as f32,
                    (oy + (layer.y + pose.dy) * scale) as f32,
                ));
                // About its pivot, or its middle when the layers name none, so a turn or a blink
                // is never dropped.
                let (px, py) = layer
                    .pivot
                    .unwrap_or((layer.width / 2.0, layer.height / 2.0));
                let pivot = graphene::Point::new((px * scale) as f32, (py * scale) as f32);
                snapshot.translate(&pivot);
                snapshot.rotate(pose.rotate_degrees as f32);
                snapshot.scale(1.0, pose.scale_y as f32);
                snapshot.translate(&graphene::Point::new(-pivot.x(), -pivot.y()));
                // Trilinear: a 512-point drawing shown at 48 keeps its gloss, never shimmers.
                snapshot.append_scaled_texture(
                    texture,
                    gsk::ScalingFilter::Trilinear,
                    &graphene::Rect::new(
                        0.0,
                        0.0,
                        (layer.width * scale) as f32,
                        (layer.height * scale) as f32,
                    ),
                );
                snapshot.restore();
            }
        }
    }
}

glib::wrapper! {
    /// The mascot in its Idle state, `side` points square.
    pub struct Mascot(ObjectSubclass<imp::Mascot>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Mascot {
    pub fn idle(side: f64) -> Mascot {
        let m: Mascot = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Presentation)
            .build();
        m.imp().side.set(side);
        m.set_halign(gtk::Align::Center);
        m.set_valign(gtk::Align::Center);
        if let Some(settings) = gtk::Settings::default() {
            let weak = m.downgrade();
            let id = settings.connect_gtk_enable_animations_notify(move |_| {
                if let Some(m) = weak.upgrade() {
                    m.follow_motion();
                }
            });
            m.imp().motion.replace(Some(id));
        }
        m.follow_motion();
        m
    }

    /// Something changed (a new state, or the mascot shown again for it): Idle moves its settle
    /// loops again from the start.
    pub fn wake(&self) {
        let imp = self.imp();
        imp.elapsed.set(0.0);
        imp.start.set(None);
        self.follow_motion();
    }

    /// Moving while the desktop animates, it's on screen and it hasn't settled; the approved still
    /// otherwise.
    fn follow_motion(&self) {
        let animate = gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations());
        let imp = self.imp();
        imp.animate.set(animate);
        let move_now = animate && self.is_mapped() && !drawn().idle.settled(imp.elapsed.get());
        let ticking = imp.tick.borrow().is_some();
        match (move_now, ticking) {
            (true, false) => {
                imp.start.set(None);
                let tick = self.add_tick_callback(|m, clock| {
                    let imp = m.imp();
                    let now = clock.frame_time();
                    // Going on from where it was: a first frame, or back on screen.
                    let start = *imp
                        .start
                        .get()
                        .get_or_insert(now - (imp.elapsed.get() * 1e6) as i64);
                    imp.start.set(Some(start));
                    let elapsed = (now - start) as f64 / 1e6;
                    imp.elapsed.set(elapsed);
                    m.queue_draw();
                    if drawn().idle.settled(elapsed) {
                        imp.tick.take();
                        return glib::ControlFlow::Break;
                    }
                    glib::ControlFlow::Continue
                });
                imp.tick.replace(Some(tick));
            }
            (false, true) => {
                if let Some(tick) = imp.tick.take() {
                    tick.remove();
                }
            }
            _ => {}
        }
        self.queue_draw();
    }
}

/// The trial's preview page (`--page mascot-idle`): Idle at the call screen's size (200), and in the
/// chat's bubble (a 56-point round button, a subtle surface in either appearance, with the face
/// drawn 46 inside it, as every app draws it), on the app's own background, in the appearance asked
/// for (`--theme light|dark`). A tap on either is a change: both move again.
pub fn preview(window: &adw::ApplicationWindow) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 32);
    page.set_valign(gtk::Align::Center);
    page.set_halign(gtk::Align::Center);
    let big = Mascot::idle(200.0);
    let small = Mascot::idle(46.0);
    page.append(&big);
    let bubble = gtk::Button::builder()
        .child(&small)
        .width_request(56)
        .height_request(56)
        .halign(gtk::Align::Center)
        .css_classes(["circular", "mascot-bubble"])
        .build();
    let both = [big.clone(), small.clone()];
    bubble.connect_clicked(move |_| both.iter().for_each(Mascot::wake));
    let tap = gtk::GestureClick::new();
    let both = [big.clone(), small];
    tap.connect_released(move |_, _, _, _| both.iter().for_each(Mascot::wake));
    big.add_controller(tap);
    page.append(&bubble);
    let css = gtk::CssProvider::new();
    css.load_from_string(
        "button.mascot-bubble { padding: 0; min-width: 56px; min-height: 56px; background: alpha(currentColor, 0.08); border: 1px solid alpha(currentColor, 0.10); box-shadow: 0 4px 14px alpha(black, 0.18); }",
    );
    gtk::style_context_add_provider_for_display(
        &gtk::prelude::WidgetExt::display(window),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    window.set_content(Some(&page));
    window.present();
}
