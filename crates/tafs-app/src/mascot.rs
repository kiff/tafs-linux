//! The mascot in a taf's state. Under `simple`, every app's default, the state's own still floats
//! and breathes (Idle three times, then it rests) and Success bounces once. Only under `rich` does
//! its body move, scaled and turned about its pivot (the shared `body`: Idle breathes, Calling
//! bobs, Working wiggles, Needs you hops, Success jumps once). Calling's rings, Working's dots and
//! Needs you's glow are drawn around either (`tafs_core::mascot_motion`, every number from the
//! shared file). It moves only while it's on screen and the desktop animates (GTK's
//! `gtk-enable-animations`); otherwise it's the still.
//! A screen reader skips the picture: whatever holds it (the Talk button) says what it is in words.

use std::cell::{Cell, RefCell};

use adw::prelude::*;
use gtk::subclass::prelude::*;
use gtk::{gdk, glib, graphene, gsk};
use tafs_core::mascot_motion::{self, Motion, State};

/// The state's still: its whole drawing (`body` false: at rest, and under reduced motion), or its
/// body without the floating pieces, which the motion moves (`body` true).
fn still(state: State, body: bool) -> gdk::Texture {
    thread_local! {
        static STILLS: RefCell<Vec<(State, bool, gdk::Texture)>> = const { RefCell::new(Vec::new()) };
    }
    STILLS.with(|s| {
        let mut s = s.borrow_mut();
        if let Some((_, _, t)) = s.iter().find(|(k, b, _)| *k == state && *b == body) {
            return t.clone();
        }
        let dir = if body { "mascot/body" } else { "mascot" };
        let t = gdk::Texture::from_resource(&format!("/dev/kiff/tafs/{dir}/{}", state.still()));
        s.push((state, body, t.clone()));
        t
    })
}

fn rgba(hex: &str, alpha: f64) -> gdk::RGBA {
    let c = gdk::RGBA::parse(hex).unwrap_or(gdk::RGBA::WHITE);
    gdk::RGBA::new(c.red(), c.green(), c.blue(), alpha as f32)
}

mod imp {
    use super::*;

    pub struct Mascot {
        /// The drawn face, in points (46 in the Talk button, 200 on the call).
        pub drawn: Cell<f64>,
        /// The room it's given, in points (56 in the Talk button, 220 on the call).
        pub frame: Cell<f64>,
        pub state: Cell<State>,
        /// As tafs cloud serves it on Home.
        pub motion: Cell<Motion>,
        /// Milliseconds since the state was shown, kept while off screen.
        pub elapsed: Cell<f64>,
        pub start: Cell<Option<i64>>,
        /// Calling's ring period, changed only at the end of a cycle.
        pub ring_period: Cell<f64>,
        pub ring_wanted: Cell<f64>,
        pub tick: RefCell<Option<gtk::TickCallbackId>>,
        pub animations: RefCell<Option<glib::SignalHandlerId>>,
        /// The chat's Talk button: unseen, it rests, and its motion isn't replayed when it's seen
        /// again (`chat_button.while_unseen`).
        pub chat: Cell<bool>,
        /// Calling draws no rings: Talk's button. The call's mascot draws them.
        pub no_rings: Cell<bool>,
    }

    impl Default for Mascot {
        fn default() -> Self {
            let period = mascot_motion::timing().ring_period_ms;
            Mascot {
                drawn: Cell::new(46.0),
                frame: Cell::new(56.0),
                state: Cell::new(State::Idle),
                motion: Cell::new(Motion::Simple),
                elapsed: Cell::new(0.0),
                start: Cell::new(None),
                ring_period: Cell::new(period),
                ring_wanted: Cell::new(period),
                tick: RefCell::new(None),
                animations: RefCell::new(None),
                chat: Cell::new(false),
                no_rings: Cell::new(false),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Mascot {
        const NAME: &'static str = "TafsMascotState";
        type Type = super::Mascot;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Mascot {
        fn dispose(&self) {
            if let Some(id) = self.animations.take() {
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
            self.obj().follow();
        }

        fn unmap(&self) {
            if let Some(tick) = self.tick.take() {
                tick.remove();
            }
            // Unseen, the chat's button rests: its motion isn't replayed when it's seen again.
            if self.chat.get() {
                self.obj().rest();
            }
            self.parent_unmap();
        }

        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            let side = self.frame.get().ceil() as i32;
            (side, side, -1, -1)
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let t = mascot_motion::timing();
            let d = self.drawn.get();
            let shown = self.motion.get().shown(animations_on());
            let f = mascot_motion::frame(
                self.state.get(),
                shown,
                d,
                self.elapsed.get(),
                self.ring_period.get(),
            );
            let cx = f64::from(obj.width()) / 2.0;
            let cy = f64::from(obj.height()) / 2.0;
            let point = |x: f64, y: f64| graphene::Point::new(x as f32, y as f32);

            // Needs you: a soft glow behind it, 1.1 × d across, solid to 0.55 of its radius, then
            // clear at the edge: a gradient, never a blur.
            if let Some(alpha) = f.glow {
                let r = 1.1 * d / 2.0;
                let colour = rgba(&t.glow_color, alpha);
                let clear = rgba(&t.glow_color, 0.0);
                snapshot.append_radial_gradient(
                    &graphene::Rect::new(
                        (cx - r) as f32,
                        (cy - r) as f32,
                        (2.0 * r) as f32,
                        (2.0 * r) as f32,
                    ),
                    &point(cx, cy),
                    r as f32,
                    r as f32,
                    0.0,
                    1.0,
                    &[
                        gsk::ColorStop::new(0.0, colour),
                        gsk::ColorStop::new(0.55, colour),
                        gsk::ColorStop::new(1.0, clear),
                    ],
                );
            }

            // Calling: rings from 0.9 × d to 1.25 × d across, fading out.
            let stroke = t.ring_stroke(d) as f32;
            for ring in f.rings.iter().filter(|_| !self.no_rings.get()) {
                let r = (d * ring.scale / 2.0) as f32;
                let rect = graphene::Rect::new(cx as f32 - r, cy as f32 - r, 2.0 * r, 2.0 * r);
                let rounded = gsk::RoundedRect::from_rect(rect, r);
                let c = rgba(&t.ring_color, ring.opacity);
                snapshot.append_border(&rounded, &[stroke; 4], &[c, c, c, c]);
            }

            // The still, centred, and moving: moved by (dx, dy) × d, then scaled and turned
            // (clockwise) about its pivot, every frame the screen draws. Under `simple` it's the
            // state's own still, floated and breathed about its centre.
            snapshot.save();
            let p = f.pose;
            snapshot.translate(&point(cx + p.dx * d, cy + p.dy * d));
            let pivot = point((f.pivot.0 - 0.5) * d, (f.pivot.1 - 0.5) * d);
            snapshot.translate(&pivot);
            snapshot.rotate(p.rot.to_degrees() as f32);
            snapshot.scale(p.sx as f32, p.sy as f32);
            snapshot.translate(&point(-(f.pivot.0 - 0.5) * d, -(f.pivot.1 - 0.5) * d));
            let half = (d / 2.0) as f32;
            snapshot.append_scaled_texture(
                &still(self.state.get(), f.body),
                gsk::ScalingFilter::Trilinear,
                &graphene::Rect::new(-half, -half, 2.0 * half, 2.0 * half),
            );
            snapshot.restore();

            // Working: six dots turning round it, on a circle 0.52 × d from its centre.
            if let Some(turn) = f.dots_turn {
                let size = t.dot_px(d) as f32;
                let colour = rgba(&t.dot_color, 1.0);
                let radius = t.dots_radius * d;
                for k in 0..t.dots {
                    let a = turn + std::f64::consts::TAU * k as f64 / t.dots as f64;
                    let (x, y) = (cx + radius * a.sin(), cy - radius * a.cos());
                    let rect = graphene::Rect::new(
                        x as f32 - size / 2.0,
                        y as f32 - size / 2.0,
                        size,
                        size,
                    );
                    snapshot.push_rounded_clip(&gsk::RoundedRect::from_rect(rect, size / 2.0));
                    snapshot.append_color(&colour, &rect);
                    snapshot.pop();
                }
            }
        }
    }
}

glib::wrapper! {
    /// The mascot showing a taf's state.
    pub struct Mascot(ObjectSubclass<imp::Mascot>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

/// Whether the desktop animates: GTK's `gtk-enable-animations`, followed live.
fn animations_on() -> bool {
    gtk::Settings::default().is_none_or(|s| s.is_gtk_enable_animations())
}

impl Mascot {
    /// The mascot with its face drawn `drawn` points wide in a `frame`-point square: 46 in 56 for
    /// the Talk button, 200 in 220 on the call.
    pub fn new(drawn: f64, frame: f64, state: State) -> Mascot {
        let m: Mascot = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::Presentation)
            .build();
        let imp = m.imp();
        imp.drawn.set(drawn);
        imp.frame.set(frame);
        imp.state.set(state);
        m.set_halign(gtk::Align::Center);
        m.set_valign(gtk::Align::Center);
        if let Some(settings) = gtk::Settings::default() {
            let weak = m.downgrade();
            let id = settings.connect_gtk_enable_animations_notify(move |_| {
                if let Some(m) = weak.upgrade() {
                    m.follow();
                }
            });
            imp.animations.replace(Some(id));
        }
        m
    }

    /// As the chat's Talk button: see `imp::Mascot::chat`.
    pub fn in_chat(&self) {
        self.imp().chat.set(true);
    }

    /// The still of the state it would show when seen again, with no motion left to play.
    fn rest(&self) {
        let imp = self.imp();
        let state = mascot_motion::when_seen_again(imp.state.get());
        imp.state.set(state);
        imp.start.set(None);
        // Idle and Success rest once their motion has played; Calling, Working and Needs you move
        // for as long as they last.
        let shown = imp.motion.get().shown(animations_on());
        imp.elapsed
            .set(mascot_motion::rests_after(state, shown).unwrap_or(0.0));
    }

    /// Calling with no rings: Talk's button.
    pub fn without_rings(&self) {
        self.imp().no_rings.set(true);
        self.queue_draw();
    }

    pub fn state(&self) -> State {
        self.imp().state.get()
    }

    /// A new state: its still, and its motion from the start (Idle floats its settle loops again,
    /// Success bounces once).
    pub fn set_state(&self, state: State) {
        let imp = self.imp();
        if imp.state.get() == state && state != State::Success {
            return;
        }
        imp.state.set(state);
        imp.elapsed.set(0.0);
        imp.start.set(None);
        if imp.chat.get() && !self.is_mapped() {
            self.rest();
        }
        self.follow();
    }

    /// How tafs cloud says to move it (`look.mascot_motion`).
    pub fn set_motion(&self, motion: Motion) {
        self.imp().motion.set(motion);
        self.follow();
    }

    /// Calling's voice level, 0 to 1: the rings' period follows it in three steps, changing only
    /// when a cycle ends.
    pub fn set_voice_level(&self, level: f64) {
        self.imp()
            .ring_wanted
            .set(mascot_motion::timing().ring_period_for(level));
    }

    fn settled(&self) -> bool {
        let imp = self.imp();
        let shown = imp.motion.get().shown(animations_on());
        mascot_motion::frame(
            imp.state.get(),
            shown,
            imp.drawn.get(),
            imp.elapsed.get(),
            imp.ring_period.get(),
        )
        .settled
    }

    /// Moving while it's on screen, the desktop animates and its state hasn't settled; the still
    /// otherwise.
    fn follow(&self) {
        let imp = self.imp();
        let move_now = self.is_mapped() && !self.settled();
        let ticking = imp.tick.borrow().is_some();
        match (move_now, ticking) {
            (true, false) => {
                imp.start.set(None);
                let tick = self.add_tick_callback(|m, clock| {
                    let imp = m.imp();
                    let now = clock.frame_time();
                    let start = *imp
                        .start
                        .get()
                        .get_or_insert(now - (imp.elapsed.get() * 1000.0) as i64);
                    imp.start.set(Some(start));
                    let before = imp.elapsed.get();
                    let elapsed = (now - start) as f64 / 1000.0;
                    // Calling's period changes only as a cycle ends.
                    let period = imp.ring_period.get();
                    if (before / period).floor() != (elapsed / period).floor() {
                        imp.ring_period.set(imp.ring_wanted.get());
                    }
                    imp.elapsed.set(elapsed);
                    m.queue_draw();
                    if m.settled() {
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

/// The preview page (`--page mascot[:<state>]`): every state at the call's 200 in its 220 frame,
/// and in the Talk button (the face 46 inside 56, with **Talk** under it), on the app's own
/// background in the appearance asked for (`--theme`). With a state named, only that one. A
/// screenshot shows each state at a fixed moment (`TAFS_MASCOT_AT_MS`, default the float's top).
pub fn preview(window: &adw::ApplicationWindow, only: Option<&str>, talk: &str) {
    let states: Vec<State> = State::ALL
        .into_iter()
        .filter(|s| only.is_none_or(|k| k == s.key()))
        .collect();
    let at = std::env::var("TAFS_MASCOT_AT_MS")
        .ok()
        .and_then(|v| v.parse::<f64>().ok());
    let grid = gtk::Grid::builder()
        .column_spacing(28)
        .row_spacing(20)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    for (i, state) in states.into_iter().enumerate() {
        let col = i as i32;
        let big = Mascot::new(200.0, 220.0, state);
        let small = Mascot::new(46.0, 56.0, state);
        if let Some(ms) = at {
            for m in [&big, &small] {
                m.imp().elapsed.set(ms);
                m.imp().motion.set(Motion::Simple);
            }
        }
        grid.attach(&big, col, 0, 1, 1);
        let button = talk_button(&small, talk);
        grid.attach(&button, col, 1, 1, 1);
        let name = gtk::Label::builder()
            .label(state.key())
            .css_classes(["dim-label", "caption"])
            .build();
        grid.attach(&name, col, 2, 1, 1);
    }
    window.set_content(Some(&grid));
    window.present();
}

/// The Talk button as voice F draws it: the mascot in a 56-point round surface with **Talk**
/// under it, visible. Screen readers read `voice.bubble.label` ("Talk to {taf}") from the caller.
pub fn talk_button(face: &Mascot, talk: &str) -> gtk::Button {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let surface = gtk::Box::builder()
        .width_request(56)
        .height_request(56)
        .halign(gtk::Align::Center)
        .css_classes(["talk-face"])
        .build();
    surface.append(face);
    face.set_hexpand(true);
    face.set_vexpand(true);
    column.append(&surface);
    column.append(
        &gtk::Label::builder()
            .label(talk)
            .css_classes(["caption-heading"])
            .build(),
    );
    let button = gtk::Button::builder()
        .child(&column)
        .css_classes(["flat", "talk-button"])
        .halign(gtk::Align::Center)
        .build();
    let css = gtk::CssProvider::new();
    css.load_from_string(
        ".talk-face { border-radius: 9999px; background: alpha(currentColor, 0.08); border: 1px solid alpha(currentColor, 0.10); box-shadow: 0 4px 14px alpha(black, 0.18); } button.talk-button { padding: 4px; }",
    );
    gtk::style_context_add_provider_for_display(
        &gtk::prelude::WidgetExt::display(&button),
        &css,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    button
}
