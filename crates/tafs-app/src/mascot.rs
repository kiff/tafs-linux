//! The mascot's Idle state, drawn from the approved still's layers and moved by the shared timing
//! (`tafs_core::mascot`): a small float, each detached piece drifting on its own, one soft blink.
//! With the desktop's animations off (reduced motion), it's the approved still, cut out, and stays.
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
        /// The frame clock's time when the loop started, in microseconds.
        pub start: Cell<Option<i64>>,
        /// Seconds into the loop, for this frame.
        pub now: Cell<f64>,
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
            let moving = self.tick.borrow().is_some();
            let t = self.now.get();
            for (layer, texture) in d.idle.layers.iter().zip(&d.textures) {
                let pose = if moving {
                    d.idle.pose(layer, t)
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

    /// Moving while the desktop animates; the approved still while it doesn't.
    fn follow_motion(&self) {
        let animate = gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations());
        let imp = self.imp();
        let ticking = imp.tick.borrow().is_some();
        match (animate, ticking) {
            (true, false) => {
                imp.start.set(None);
                let tick = self.add_tick_callback(|m, clock| {
                    let imp = m.imp();
                    let now = clock.frame_time();
                    let start = *imp.start.get().get_or_insert(now);
                    imp.start.set(Some(start));
                    let period = drawn().idle.loop_seconds();
                    imp.now.set(((now - start) as f64 / 1e6).rem_euclid(period));
                    m.queue_draw();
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

/// The trial's preview page (`--page mascot-idle`): Idle at the call screen's size (220), and in the
/// chat's bubble (a 56-point round button, a subtle surface in either appearance, with the mascot
/// drawn 48 inside it), on the app's own
/// background, in the appearance asked for (`--theme light|dark`).
pub fn preview(window: &adw::ApplicationWindow) {
    let page = gtk::Box::new(gtk::Orientation::Vertical, 32);
    page.set_valign(gtk::Align::Center);
    page.set_halign(gtk::Align::Center);
    page.append(&Mascot::idle(220.0));
    let bubble = gtk::Button::builder()
        .child(&Mascot::idle(48.0))
        .width_request(56)
        .height_request(56)
        .halign(gtk::Align::Center)
        .css_classes(["circular", "mascot-bubble"])
        .build();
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
