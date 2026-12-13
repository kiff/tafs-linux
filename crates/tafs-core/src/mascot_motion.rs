//! The mascot's `simple` motion: each state is its cut-out still, moved by the app's own code.
//! Every number here is read from tafs's shared `vectors/mascot-motion.json` at the pin, never
//! typed again, so the Linux app floats, breathes, rings, turns, glows and bounces exactly as the
//! phones and the Mac do. This is the rules: what a frame looks like at a time. Drawing it is the
//! app's (`tafs-app`'s mascot widget).

use std::f64::consts::PI;
use std::sync::OnceLock;

/// The shared timing file, as pinned (`shared-pin.json`).
const VECTOR: &str = include_str!("../../../shared/vectors/mascot-motion.json");

/// How the apps move the mascot, as tafs cloud serves it on Home (`look.mascot_motion`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Simple,
    Rich,
    Still,
}

impl Motion {
    /// The served value. Anything unknown, or nothing yet, is `simple`, so a value added later
    /// never breaks this build.
    pub fn of(served: Option<&str>) -> Motion {
        match served.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("rich") => Motion::Rich,
            Some("still") => Motion::Still,
            _ => Motion::Simple,
        }
    }

    /// What's drawn: the still when the desktop's animations are off (GTK's
    /// `gtk-enable-animations`), or when tafs cloud says `still`; otherwise what tafs cloud says.
    /// `simple` floats the state's own still; only `rich` moves the body.
    pub fn shown(self, animations_on: bool) -> Motion {
        if !animations_on {
            Motion::Still
        } else {
            self
        }
    }
}

/// A taf's state, as the mascot shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum State {
    Idle,
    Calling,
    Working,
    NeedsYou,
    Success,
}

impl State {
    pub const ALL: [State; 5] = [
        State::Idle,
        State::Calling,
        State::Working,
        State::NeedsYou,
        State::Success,
    ];

    /// The state's key in the shared file.
    pub fn key(self) -> &'static str {
        match self {
            State::Idle => "idle",
            State::Calling => "calling",
            State::Working => "working",
            State::NeedsYou => "needs_you",
            State::Success => "success",
        }
    }

    /// Its place in `State::ALL`.
    pub fn index(self) -> usize {
        State::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// The still's file name, as the shared file lists it (only Needs you's has a dash).
    pub fn still(self) -> &'static str {
        match self {
            State::Idle => "idle.png",
            State::Calling => "calling.png",
            State::Working => "working.png",
            State::NeedsYou => "needs-you.png",
            State::Success => "success.png",
        }
    }
}

/// The shared numbers, read once from the file.
#[derive(Debug, Clone)]
pub struct Timing {
    pub float_period_ms: f64,
    pub idle_settle_loops: f64,
    pub breathe_scale: f64,
    pub breathe_period_ms: f64,
    pub ring_from: f64,
    pub ring_to: f64,
    pub ring_opacity: f64,
    pub ring_period_ms: f64,
    pub rings: usize,
    pub ring_stagger_ms: f64,
    pub ring_color: String,
    pub ring_stroke_divisor: f64,
    pub ring_min_stroke: f64,
    pub dots: usize,
    pub dots_turn_ms: f64,
    pub dots_radius: f64,
    pub dot_px_at_220: f64,
    pub dot_color: String,
    pub glow_from: f64,
    pub glow_to: f64,
    pub glow_period_ms: f64,
    pub glow_color: String,
    pub bounce_px_at_220: f64,
    pub bounce_ms: f64,
    pub button_pt: f64,
    pub button_face_pt: f64,
    pub call_frame_pt: f64,
    pub call_drawn_pt: f64,
    /// `body`: each state's pivot (fractions of the still's width and height) and loop, by
    /// `State::ALL`'s order.
    pub body_pivot: [(f64, f64); 5],
    pub body_loop_ms: [f64; 5],
}

fn num(v: &serde_json::Value, path: &[&str]) -> f64 {
    path.iter()
        .fold(v, |v, k| match k.parse::<usize>() {
            Ok(i) if v.is_array() => &v[i],
            _ => &v[*k],
        })
        .as_f64()
        .unwrap_or_else(|| panic!("mascot-motion.json has no number at {}", path.join(".")))
}

fn text(v: &serde_json::Value, path: &[&str]) -> String {
    path.iter()
        .fold(v, |v, k| &v[*k])
        .as_str()
        .unwrap_or_else(|| panic!("mascot-motion.json has no text at {}", path.join(".")))
        .to_string()
}

/// The shared timing. The file is part of the build, so a broken one fails the tests, not a run.
pub fn timing() -> &'static Timing {
    static T: OnceLock<Timing> = OnceLock::new();
    T.get_or_init(|| {
        let v: serde_json::Value =
            serde_json::from_str(VECTOR).expect("mascot-motion.json reads as JSON");
        let ring: [&'static str; 3] = ["states", "calling", "ring_pulse"];
        let dots: [&'static str; 3] = ["states", "working", "dots"];
        let glow: [&'static str; 3] = ["states", "needs_you", "glow"];
        let bounce: [&'static str; 3] = ["states", "success", "bounce"];
        fn at(base: &[&'static str; 3], k: &'static str) -> [&'static str; 4] {
            [base[0], base[1], base[2], k]
        }
        Timing {
            float_period_ms: num(&v, &["all", "float", "period_ms"]),
            idle_settle_loops: num(&v, &["all", "float", "idle_settle_loops"]),
            breathe_scale: num(&v, &["all", "breathe", "scale"]),
            breathe_period_ms: num(&v, &["all", "breathe", "period_ms"]),
            ring_from: num(&v, &at(&ring, "from_scale")),
            ring_to: num(&v, &at(&ring, "to_scale")),
            ring_opacity: num(&v, &at(&ring, "from_opacity")),
            ring_period_ms: num(&v, &at(&ring, "period_ms")),
            rings: num(&v, &at(&ring, "rings")) as usize,
            ring_stagger_ms: num(&v, &at(&ring, "stagger_ms")),
            ring_color: text(&v, &at(&ring, "color")),
            ring_stroke_divisor: num(&v, &at(&ring, "stroke_d_divisor")),
            ring_min_stroke: num(&v, &at(&ring, "min_stroke_pt")),
            dots: num(&v, &at(&dots, "count")) as usize,
            dots_turn_ms: num(&v, &at(&dots, "turn_ms")),
            dots_radius: num(&v, &at(&dots, "radius_ratio")),
            dot_px_at_220: num(&v, &at(&dots, "dot_px_at_220")),
            dot_color: text(&v, &at(&dots, "color")),
            glow_from: num(&v, &at(&glow, "from_opacity")),
            glow_to: num(&v, &at(&glow, "to_opacity")),
            glow_period_ms: num(&v, &at(&glow, "period_ms")),
            glow_color: text(&v, &at(&glow, "color")),
            bounce_px_at_220: num(&v, &at(&bounce, "px_at_220")),
            bounce_ms: num(&v, &at(&bounce, "duration_ms")),
            button_pt: num(&v, &["sizes", "button_pt"]),
            button_face_pt: num(&v, &["sizes", "button_face_pt"]),
            call_frame_pt: num(&v, &["sizes", "call_frame_pt"]),
            call_drawn_pt: num(&v, &["sizes", "call_drawn_pt"]),
            body_pivot: State::ALL.map(|s| {
                (
                    num(&v, &["body", "states", s.key(), "pivot", "0"]),
                    num(&v, &["body", "states", s.key(), "pivot", "1"]),
                )
            }),
            body_loop_ms: State::ALL.map(|s| num(&v, &["body", "states", s.key(), "loop_ms"])),
        }
    })
}

impl Timing {
    /// The float's height for a face drawn `d` wide (the file's `px_rule`): 3 at the button's 46,
    /// 8 at the call's 200, linear between, in proportion below 46 and above 200.
    pub fn float_px(&self, d: f64) -> f64 {
        let (small, big) = (self.button_face_pt, self.call_drawn_pt);
        if d < small {
            3.0 * d / small
        } else if d > big {
            8.0 * d / big
        } else {
            3.0 + (d - small) * 5.0 / (big - small)
        }
    }

    /// The bounce's height: the file's 14 at the call's drawn 200, in proportion.
    pub fn bounce_px(&self, d: f64) -> f64 {
        self.bounce_px_at_220 * d / self.call_drawn_pt
    }

    /// A dot's size: 6 at the call's drawn 200, in proportion, never under 2.
    pub fn dot_px(&self, d: f64) -> f64 {
        (self.dot_px_at_220 * d / self.call_drawn_pt).max(2.0)
    }

    /// A ring's stroke: max(1, d / 60).
    pub fn ring_stroke(&self, d: f64) -> f64 {
        (d / self.ring_stroke_divisor).max(self.ring_min_stroke)
    }

    /// The ring's period for a voice level from 0 (quiet) to 1 (full): 1600, 1250 or 900 ms,
    /// never anything between, so it changes in at most three steps.
    pub fn ring_period_for(&self, level: f64) -> f64 {
        let steps = [self.ring_period_ms, 1250.0, 900.0];
        let i = ((level.clamp(0.0, 1.0) * 3.0).floor() as usize).min(2);
        steps[i]
    }
}

/// One ring of the Calling pulse: its scale (1 is the drawn face's width across) and opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    pub scale: f64,
    pub opacity: f64,
}

/// The body's pose at one moment (`body`'s units): `dx` and `dy` as fractions of the drawn still's
/// width (y down, so a negative `dy` is up); `sx` and `sy` scale about the pivot; `rot` in radians,
/// clockwise, about the pivot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub dx: f64,
    pub dy: f64,
    pub sx: f64,
    pub sy: f64,
    pub rot: f64,
}

impl Pose {
    pub const REST: Pose = Pose {
        dx: 0.0,
        dy: 0.0,
        sx: 1.0,
        sy: 1.0,
        rot: 0.0,
    };
}

/// The drawings' own width, in which the body's amplitudes were set (`scripts/mascot_body.py`).
const U: f64 = 1024.0;
/// Idle's breath: from rest and back each 3.2 s, so `idle_settle_loops` breaths end exactly on the
/// still.
pub const IDLE_BREATH_MS: f64 = 3200.0;

fn bump(q: f64) -> f64 {
    (q * PI).sin()
}

/// `state`'s body pose `s` seconds after it began: tafs's `scripts/mascot_body.py`, the functions
/// the shared file's samples were taken from, so this app moves as every other does.
pub fn pose(state: State, s: f64) -> Pose {
    let at = |dx: f64, dy: f64, sx: f64, sy: f64, rot: f64| Pose {
        dx,
        dy,
        sx,
        sy,
        rot,
    };
    match state {
        State::Idle => {
            let b = (s * 2.0 * PI / 3.2).sin();
            at(
                0.0,
                -8.0 * (1.0 - (s * 2.0 * PI / 3.2).cos()) / U,
                1.0 + 0.015 * b,
                1.0 - 0.015 * b,
                0.02 * (s * 2.0 * PI / 6.4).sin(),
            )
        }
        State::Calling => {
            let h = bump(s.rem_euclid(1.2) / 1.2);
            at(
                0.0,
                -26.0 * h / U,
                1.0 - 0.03 * h,
                1.0 + 0.03 * h,
                0.05 * (s * 2.0 * PI / 2.4).sin(),
            )
        }
        State::Working => {
            let w = (s * 2.0 * PI / 0.7).sin();
            at(8.0 * w / U, 0.0, 1.0, 1.0, 0.07 * w)
        }
        State::NeedsYou => {
            let p = s.rem_euclid(1.6) / 1.6;
            if p < 0.12 {
                let k = bump(p / 0.12);
                at(0.0, 0.0, 1.0 + 0.06 * k, 1.0 - 0.06 * k, 0.0)
            } else if p < 0.5 {
                let k = bump((p - 0.12) / 0.38);
                at(0.0, -60.0 * k / U, 1.0 - 0.03 * k, 1.0 + 0.03 * k, 0.0)
            } else if p < 0.6 {
                let k = bump((p - 0.5) / 0.1);
                at(0.0, 0.0, 1.0 + 0.05 * k, 1.0 - 0.05 * k, 0.0)
            } else {
                Pose::REST
            }
        }
        State::Success => {
            let p = s.rem_euclid(2.0) / 2.0;
            if p < 0.1 {
                let k = bump(p / 0.1);
                at(0.0, 0.0, 1.0 + 0.08 * k, 1.0 - 0.08 * k, 0.0)
            } else if p < 0.55 {
                let q = (p - 0.1) / 0.45;
                let k = bump(q);
                at(
                    0.0,
                    -120.0 * k / U,
                    1.0 - 0.05 * k,
                    1.0 + 0.05 * k,
                    0.12 * (q * 2.0 * PI).sin(),
                )
            } else if p < 0.68 {
                let k = bump((p - 0.55) / 0.13);
                at(0.0, 0.0, 1.0 + 0.1 * k, 1.0 - 0.1 * k, 0.0)
            } else {
                Pose::REST
            }
        }
    }
}

/// What to draw at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// The pose about `pivot`; `Pose::REST` when it rests. Under `simple`, the float, breathe and
    /// Success bounce of the state's own still, about its centre; under `rich`, the body's pose.
    pub pose: Pose,
    /// The state's pivot, as fractions of the still's width and height.
    pub pivot: (f64, f64),
    /// True only under `rich` while it moves: the body's still (`body`'s stills, no floating
    /// pieces) is drawn, posed. Otherwise the state's own still.
    pub body: bool,
    /// Calling's rings, oldest first; empty in every other state.
    pub rings: Vec<Ring>,
    /// Working's dots: the first dot's angle in radians, clockwise from the top; None otherwise.
    pub dots_turn: Option<f64>,
    /// Needs you's glow opacity; None otherwise.
    pub glow: Option<f64>,
    /// True once the mascot rests on its still and needs no more frames (Idle after its loops,
    /// Success after its bounce, or motion off).
    pub settled: bool,
}

impl Frame {
    fn rest() -> Frame {
        Frame {
            pose: Pose::REST,
            pivot: (0.5, 0.5),
            body: false,
            rings: Vec::new(),
            dots_turn: None,
            glow: None,
            settled: true,
        }
    }
}

/// CSS's `cubic-bezier(x1, y1, x2, y2)` at progress `x` (0 to 1): the curve's y where its x is `x`.
pub fn cubic_bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    let bez = |a: f64, b: f64, t: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if bez(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    bez(y1, y2, (lo + hi) / 2.0)
}

/// The Success bounce's height as a share of its full height, `t` ms in: it rises for the first
/// half on `cubic-bezier(.3,1.6,.5,1)` (a small overshoot), then falls on `cubic-bezier(.42,0,1,1)`.
fn bounce(t: f64, total: f64) -> f64 {
    let half = total / 2.0;
    if t < half {
        cubic_bezier(0.3, 1.6, 0.5, 1.0, t / half)
    } else {
        1.0 - cubic_bezier(0.42, 0.0, 1.0, 1.0, (t - half) / half)
    }
}

/// How long `state` moves under `motion` before it rests on its still: Idle after
/// `idle_settle_loops` floats (breaths under `rich`), Success after its bounce (its body loop
/// under `rich`); None for the states that move while they last.
pub fn rests_after(state: State, motion: Motion) -> Option<f64> {
    let tm = timing();
    let rich = motion == Motion::Rich;
    match state {
        State::Idle if rich => Some(tm.idle_settle_loops * IDLE_BREATH_MS),
        State::Idle => Some(tm.idle_settle_loops * tm.float_period_ms),
        State::Success if rich => Some(tm.body_loop_ms[State::Success.index()]),
        State::Success => Some(tm.bounce_ms),
        _ => None,
    }
}

/// The frame for `state` drawn `d` points wide, `t` ms after it was shown, under `motion` as
/// shown (`Motion::shown`). `ring_period` is Calling's current period (`ring_period_for`).
/// Under `simple` (every app's default) the state's own still floats and breathes, and Success
/// bounces once; only under `rich` does the body move (`pose`). Calling's rings, Working's dots
/// and Needs you's glow are drawn around either. Idle and Success rest on their still after
/// `rests_after`; the others move while they last.
pub fn frame(state: State, motion: Motion, d: f64, t: f64, ring_period: f64) -> Frame {
    let tm = timing();
    if motion == Motion::Still {
        return Frame::rest();
    }
    let t = t.max(0.0);
    if rests_after(state, motion).is_some_and(|end| t >= end) {
        return Frame::rest();
    }
    let mut f = if motion == Motion::Rich {
        Frame {
            pose: pose(state, t / 1000.0),
            pivot: tm.body_pivot[state.index()],
            body: true,
            ..Frame::rest()
        }
    } else {
        // The float's and bounce's heights are in points; the pose's are shares of the width.
        let d = d.max(1.0);
        let (dy, scale) = if state == State::Success {
            (-tm.bounce_px(d) * bounce(t, tm.bounce_ms) / d, 1.0)
        } else {
            (
                -tm.float_px(d) * wave(t, tm.float_period_ms) / d,
                1.0 + (tm.breathe_scale - 1.0) * wave(t, tm.breathe_period_ms),
            )
        };
        Frame {
            pose: Pose {
                dy,
                sx: scale,
                sy: scale,
                ..Pose::REST
            },
            ..Frame::rest()
        }
    };
    f.settled = false;
    match state {
        State::Calling => {
            for i in 0..tm.rings {
                let local = t - i as f64 * tm.ring_stagger_ms;
                if local < 0.0 {
                    continue;
                }
                let p = local.rem_euclid(ring_period) / ring_period;
                f.rings.push(Ring {
                    scale: tm.ring_from + (tm.ring_to - tm.ring_from) * p,
                    opacity: tm.ring_opacity * (1.0 - p),
                });
            }
        }
        State::Working => {
            f.dots_turn = Some(2.0 * PI * t.rem_euclid(tm.dots_turn_ms) / tm.dots_turn_ms);
        }
        State::NeedsYou => {
            f.glow = Some(tm.glow_from + (tm.glow_to - tm.glow_from) * wave(t, tm.glow_period_ms));
        }
        State::Idle | State::Success => {}
    }
    f
}

/// ease-in-out over one period: 0 at the ends, 1 in the middle (Needs you's glow).
fn wave(t: f64, period: f64) -> f64 {
    let p = (t.rem_euclid(period)) / period;
    0.5 - 0.5 * (2.0 * PI * p).cos()
}

/// The state the chat's Talk button shows when it comes back into view after `missed`, the
/// state that changed while it was unseen: missed motion isn't replayed, and a missed Success
/// shows Idle (the file's `chat_button.while_unseen`).
pub fn when_seen_again(missed: State) -> State {
    if missed == State::Success {
        State::Idle
    } else {
        missed
    }
}

/// The face on the chat's Talk button: the Calling still, the one the call shows, floating slowly,
/// whatever the taf's state, with no rings and no bounce. The taf's state stays on its row
/// (`talk_face`).
pub const TALK_BUTTON_FACE: State = State::Calling;

/// A taf's row face for `state`, as tafs cloud names it (the page's chip), and only that:
/// Working while it runs, Needs you while it waits, else Idle, as the phones draw it. A held call
/// changes nothing here.
pub fn talk_face(state: Option<crate::taf_page::TafState>) -> State {
    use crate::taf_page::TafState;
    match state {
        Some(TafState::Waiting) => State::NeedsYou,
        Some(TafState::Working) => State::Working,
        _ => State::Idle,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn talks_button_is_the_calling_mascot() {
        assert_eq!(TALK_BUTTON_FACE, State::Calling);
    }

    #[test]
    fn a_row_s_face_is_the_tafs_state_as_tafs_cloud_names_it() {
        use crate::taf_page::TafState;
        assert_eq!(talk_face(Some(TafState::Working)), State::Working);
        assert_eq!(talk_face(Some(TafState::Waiting)), State::NeedsYou);
        assert_eq!(talk_face(Some(TafState::Paused)), State::Idle);
        assert_eq!(talk_face(None), State::Idle);
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn the_numbers_are_the_shared_files() {
        let v: serde_json::Value = serde_json::from_str(VECTOR).unwrap();
        let t = timing();
        assert_eq!(
            t.float_period_ms,
            v["all"]["float"]["period_ms"].as_f64().unwrap()
        );
        assert_eq!(
            t.breathe_scale,
            v["all"]["breathe"]["scale"].as_f64().unwrap()
        );
        assert_eq!(t.rings, 2);
        assert_eq!(t.dots, 6);
        assert_eq!(t.ring_color, "#41e0ff");
        assert_eq!(t.dot_color, "#45d98c");
        assert_eq!(t.glow_color, "#ffb347");
        assert_eq!((t.button_pt, t.button_face_pt), (56.0, 46.0));
        assert_eq!((t.call_frame_pt, t.call_drawn_pt), (220.0, 200.0));
        // Every state the file names is one this app draws, with its still.
        let states: Vec<&str> = v["states"]
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        for s in State::ALL {
            assert!(
                states.contains(&s.key()),
                "{} missing from the file",
                s.key()
            );
            assert_eq!(
                v["stills"][s.key()].as_str().unwrap(),
                format!("docs/brand/mascot/{}", s.still())
            );
        }
        assert_eq!(states.len(), State::ALL.len());
    }

    #[test]
    fn the_float_follows_the_px_rule() {
        let t = timing();
        assert!(close(t.float_px(46.0), 3.0));
        assert!(close(t.float_px(200.0), 8.0));
        assert!((t.float_px(44.0) - 2.87).abs() < 0.01);
        assert!(close(t.float_px(120.0), 3.0 + 74.0 * 5.0 / 154.0));
        assert!(close(t.float_px(400.0), 16.0));
        assert!(close(t.bounce_px(200.0), 14.0));
        assert!(close(t.dot_px(200.0), 6.0));
        assert!(close(t.dot_px(10.0), 2.0));
        assert!(close(t.ring_stroke(46.0), 1.0));
        assert!(close(t.ring_stroke(200.0), 200.0 / 60.0));
    }

    #[test]
    fn motion_reads_as_served_and_stills_when_animations_are_off() {
        assert_eq!(Motion::of(None), Motion::Simple);
        assert_eq!(Motion::of(Some("still")), Motion::Still);
        assert_eq!(Motion::of(Some(" Rich ")), Motion::Rich);
        assert_eq!(Motion::of(Some("sparkly")), Motion::Simple);
        assert_eq!(Motion::Simple.shown(false), Motion::Still);
        assert_eq!(Motion::Rich.shown(false), Motion::Still);
        assert_eq!(Motion::Simple.shown(true), Motion::Simple);
        assert_eq!(Motion::Rich.shown(true), Motion::Rich);
        assert_eq!(Motion::Still.shown(true), Motion::Still);
        for s in State::ALL {
            assert_eq!(
                frame(s, Motion::Still, 200.0, 1234.0, 1600.0),
                Frame::rest()
            );
        }
    }

    /// The gate: under `simple`, every app's default, no state ever draws the body; it floats,
    /// breathes and bounces the state's own still. The body moves only under `rich`.
    #[test]
    fn simple_never_draws_the_body_and_rich_does() {
        for s in State::ALL {
            for ms in (0..8000).step_by(50) {
                let t = ms as f64;
                let f = frame(s, Motion::Simple, 200.0, t, 1600.0);
                assert!(
                    !f.body,
                    "{} at {ms} ms draws the body under simple",
                    s.key()
                );
                assert!(close(f.pose.dx, 0.0) && close(f.pose.rot, 0.0), "{f:?}");
                assert!(close(f.pose.sx, f.pose.sy), "{f:?}");
                let r = frame(s, Motion::Rich, 200.0, t, 1600.0);
                if !r.settled {
                    assert!(r.body, "{} at {ms} ms", s.key());
                    assert_eq!(r.pose, pose(s, t / 1000.0));
                    assert_eq!(r.pivot, timing().body_pivot[s.index()]);
                }
            }
        }
    }

    #[test]
    fn idle_floats_three_loops_then_rests_on_its_still() {
        let p = timing().float_period_ms;
        // Half a float in, at 46 wide, it's 3 up and breathed to 1.03.
        let top = frame(State::Idle, Motion::Simple, 46.0, p / 2.0, 1600.0);
        assert!(close(top.pose.dy * 46.0, -3.0));
        assert!(close(top.pose.sx, 1.03) && close(top.pose.sy, 1.03));
        assert!(!top.settled && !top.body);
        assert_eq!(top.pivot, (0.5, 0.5));
        let start = frame(State::Idle, Motion::Simple, 46.0, 0.0, 1600.0);
        assert!(close(start.pose.dy, 0.0) && close(start.pose.sx, 1.0));
        assert!(!frame(State::Idle, Motion::Simple, 46.0, 3.0 * p - 1.0, 1600.0).settled);
        assert!(frame(State::Idle, Motion::Simple, 46.0, 3.0 * p, 1600.0).settled);
        assert_eq!(rests_after(State::Idle, Motion::Simple), Some(3.0 * p));
    }

    #[test]
    fn under_rich_idle_breathes_three_times_then_rests_on_its_still() {
        let end = timing().idle_settle_loops * IDLE_BREATH_MS;
        let mid = frame(
            State::Idle,
            Motion::Rich,
            200.0,
            IDLE_BREATH_MS / 2.0,
            1600.0,
        );
        assert!(mid.body && !mid.settled);
        // Half a breath in, it's at its top: 16/1024 of its width up.
        assert!(close(mid.pose.dy, -16.0 / 1024.0));
        assert!(!frame(State::Idle, Motion::Rich, 200.0, end - 1.0, 1600.0).settled);
        let rest = frame(State::Idle, Motion::Rich, 200.0, end, 1600.0);
        assert!(rest.settled && !rest.body && rest.pose == Pose::REST);
        // The third breath ends exactly at rest, so the still takes over with no jump.
        let last = pose(State::Idle, end / 1000.0);
        for (a, b) in [
            (last.dx, 0.0),
            (last.dy, 0.0),
            (last.sx, 1.0),
            (last.sy, 1.0),
            (last.rot, 0.0),
        ] {
            assert!(close(a, b), "{last:?}");
        }
    }

    #[test]
    fn calling_pulses_two_staggered_rings_and_never_settles() {
        let f = frame(State::Calling, Motion::Simple, 200.0, 0.0, 1600.0);
        assert_eq!(f.rings.len(), 1);
        assert!(close(f.rings[0].scale, 0.9) && close(f.rings[0].opacity, 0.55));
        let f = frame(State::Calling, Motion::Simple, 200.0, 1200.0, 1600.0);
        assert_eq!(f.rings.len(), 2);
        assert!(close(f.rings[0].scale, 0.9 + 0.35 * 0.75));
        assert!(close(f.rings[1].scale, 0.9 + 0.35 * 0.25));
        assert!(!frame(State::Calling, Motion::Simple, 200.0, 60_000.0, 1600.0).settled);
        let t = timing();
        assert_eq!(t.ring_period_for(0.0), 1600.0);
        assert_eq!(t.ring_period_for(0.5), 1250.0);
        assert_eq!(t.ring_period_for(1.0), 900.0);
    }

    #[test]
    fn working_turns_once_in_its_period() {
        let f = frame(State::Working, Motion::Simple, 200.0, 600.0, 1600.0);
        assert!(close(f.dots_turn.unwrap(), PI / 2.0));
        assert!(close(
            frame(State::Working, Motion::Simple, 200.0, 2400.0, 1600.0)
                .dots_turn
                .unwrap(),
            0.0
        ));
    }

    #[test]
    fn needs_you_glows_between_its_two_opacities() {
        let lo = frame(State::NeedsYou, Motion::Simple, 200.0, 0.0, 1600.0)
            .glow
            .unwrap();
        let hi = frame(State::NeedsYou, Motion::Simple, 200.0, 1500.0, 1600.0)
            .glow
            .unwrap();
        assert!(close(lo, 0.25) && close(hi, 0.5));
    }

    #[test]
    fn success_bounces_once_with_an_overshoot_then_rests() {
        let t = timing();
        let mid = frame(
            State::Success,
            Motion::Simple,
            200.0,
            t.bounce_ms / 2.0,
            1600.0,
        );
        assert!(close(mid.pose.dy * 200.0, -14.0) && !mid.body);
        assert!(close(mid.pose.sx, 1.0));
        assert!(mid.rings.is_empty() && mid.glow.is_none() && mid.dots_turn.is_none());
        // The rise overshoots its top before it settles there.
        let peak = (1..350)
            .map(|ms| {
                -frame(State::Success, Motion::Simple, 200.0, ms as f64, 1600.0)
                    .pose
                    .dy
            })
            .fold(0.0, f64::max);
        assert!(peak * 200.0 > 14.0);
        assert!(
            !frame(
                State::Success,
                Motion::Simple,
                200.0,
                t.bounce_ms - 1.0,
                1600.0
            )
            .settled
        );
        assert!(frame(State::Success, Motion::Simple, 200.0, t.bounce_ms, 1600.0).settled);
        assert_eq!(when_seen_again(State::Success), State::Idle);
        assert_eq!(when_seen_again(State::Working), State::Working);
    }

    #[test]
    fn under_rich_success_jumps_once_then_rests_on_its_still() {
        let t = timing();
        let loop_ms = t.body_loop_ms[State::Success.index()];
        let jump = frame(State::Success, Motion::Rich, 200.0, 650.0, 1600.0);
        assert!(jump.body && !jump.settled && jump.pose.dy < 0.0);
        assert!(!frame(State::Success, Motion::Rich, 200.0, loop_ms - 1.0, 1600.0).settled);
        assert!(frame(State::Success, Motion::Rich, 200.0, loop_ms, 1600.0).settled);
    }

    /// Every app's test: each state's pose at the shared file's sample times is the file's own,
    /// and each pivot and loop is the file's.
    #[test]
    fn the_body_moves_as_the_shared_samples_say() {
        let v: serde_json::Value = serde_json::from_str(VECTOR).unwrap();
        let t = timing();
        for s in State::ALL {
            let spec = &v["body"]["states"][s.key()];
            assert_eq!(t.body_loop_ms[s.index()], spec["loop_ms"].as_f64().unwrap());
            assert_eq!(
                t.body_pivot[s.index()].0,
                spec["pivot"][0].as_f64().unwrap()
            );
            assert_eq!(
                t.body_pivot[s.index()].1,
                spec["pivot"][1].as_f64().unwrap()
            );
            let samples = spec["samples"].as_array().unwrap();
            assert!(samples.len() >= 8, "{}", s.key());
            for row in samples {
                let r: Vec<f64> = row
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_f64().unwrap())
                    .collect();
                let p = pose(s, r[0] / 1000.0);
                for (got, want) in [p.dx, p.dy, p.sx, p.sy, p.rot].iter().zip(&r[1..]) {
                    assert!(
                        (got - want).abs() < 2e-6,
                        "{} at {} ms: {p:?} against {r:?}",
                        s.key(),
                        r[0]
                    );
                }
            }
            // At rest at its start.
            assert_eq!(pose(s, 0.0), Pose::REST, "{}", s.key());
            // Its body's still is the file's.
            assert_eq!(
                v["body"]["stills"][s.key()].as_str().unwrap(),
                format!("docs/brand/mascot/body/{}", s.still())
            );
        }
        // The file offers the body under both; this app, like every other for now, draws it
        // under `rich` only (`simple_never_draws_the_body_and_rich_does`).
        assert_eq!(
            v["body"]["drawn_under"],
            serde_json::json!(["simple", "rich"])
        );
    }

    /// The app bundles the pinned stills, body and whole, byte for byte.
    #[test]
    fn the_app_s_stills_are_the_pinned_ones() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for s in State::ALL {
            for (dir, assets) in [
                ("docs/brand/mascot", "mascot"),
                ("docs/brand/mascot/body", "mascot/body"),
            ] {
                let shared = std::fs::read(root.join("shared").join(dir).join(s.still())).unwrap();
                let bundled = std::fs::read(
                    root.join("crates/tafs-app/assets")
                        .join(assets)
                        .join(s.still()),
                )
                .unwrap();
                assert!(
                    shared == bundled,
                    "{assets}/{} isn't the pinned one",
                    s.still()
                );
            }
        }
    }
}
