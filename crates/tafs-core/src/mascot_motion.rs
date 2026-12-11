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
    /// `gtk-enable-animations`), or when tafs cloud says `still`. `rich` isn't built in this app,
    /// so it moves as `simple`, its floor.
    pub fn shown(self, animations_on: bool) -> Motion {
        if !animations_on || self == Motion::Still {
            Motion::Still
        } else {
            Motion::Simple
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
}

fn num(v: &serde_json::Value, path: &[&str]) -> f64 {
    path.iter()
        .fold(v, |v, k| &v[*k])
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

/// What to draw at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// The still's vertical move in points, up negative.
    pub dy: f64,
    /// The still's scale around its centre.
    pub scale: f64,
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
            dy: 0.0,
            scale: 1.0,
            rings: Vec::new(),
            dots_turn: None,
            glow: None,
            settled: true,
        }
    }
}

/// ease-in-out over one period: 0 at the ends, 1 in the middle.
fn wave(t: f64, period: f64) -> f64 {
    let p = (t.rem_euclid(period)) / period;
    0.5 - 0.5 * (2.0 * PI * p).cos()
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

/// The frame for `state` drawn `d` points wide, `t` ms after it was shown, under `motion` as
/// shown (`Motion::shown`). `ring_period` is Calling's current period (`ring_period_for`).
pub fn frame(state: State, motion: Motion, d: f64, t: f64, ring_period: f64) -> Frame {
    let tm = timing();
    if motion == Motion::Still {
        return Frame::rest();
    }
    let t = t.max(0.0);
    match state {
        State::Idle if t >= tm.idle_settle_loops * tm.float_period_ms => return Frame::rest(),
        State::Success => {
            if t >= tm.bounce_ms {
                return Frame::rest();
            }
            return Frame {
                dy: -tm.bounce_px(d) * bounce(t, tm.bounce_ms),
                settled: false,
                ..Frame::rest()
            };
        }
        _ => {}
    }
    let mut f = Frame {
        dy: -tm.float_px(d) * wave(t, tm.float_period_ms),
        scale: 1.0 + (tm.breathe_scale - 1.0) * wave(t, tm.breathe_period_ms),
        rings: Vec::new(),
        dots_turn: None,
        glow: None,
        settled: false,
    };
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

/// The face on the chat's Talk button: the Calling mascot, the one the call shows, whatever the
/// taf's state. A result arriving still bounces it once as Success (`result_arrived`), then it
/// shows Calling again. The taf's state stays on its row (`talk_face`).
pub const TALK_BUTTON_FACE: State = State::Calling;

/// A taf's row face for `state`, as tafs cloud names it (the page's chip), and only that:
/// Working while it runs, Needs you while it waits, else Idle, as the phones draw it. A held call
/// changes nothing here. Success is apart: `result_arrived`.
pub fn talk_face(state: Option<crate::taf_page::TafState>) -> State {
    use crate::taf_page::TafState;
    match state {
        Some(TafState::Waiting) => State::NeedsYou,
        Some(TafState::Working) => State::Working,
        _ => State::Idle,
    }
}

/// Whether a result just arrived in the chat (the mascot's Success, `chat_button.success`): a run
/// the chat showed working or waiting (`before`, by id) is now done with something to show. A run
/// first seen already done isn't one: nothing says it arrived while the chat was open. The phones'
/// rule, so it reads the same everywhere.
pub fn result_arrived(
    before: &std::collections::HashMap<String, crate::taf_result::State>,
    now: &[crate::taf_result::RunResult],
) -> bool {
    use crate::taf_result::State as Run;
    now.iter().any(|r| {
        r.state == Run::Done
            && (r.result.is_some() || r.answer.as_deref().is_some_and(|a| !a.trim().is_empty()))
            && matches!(before.get(&r.id), Some(Run::Working | Run::Waiting { .. }))
    })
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

    #[test]
    fn success_is_a_result_arriving_in_the_chat_never_one_already_there() {
        use crate::taf_result::{RunResult, State as Run};
        use std::collections::HashMap;
        let run = |state: Run, answer: Option<&str>| RunResult {
            id: "result.r1".into(),
            at: "2026-12-08T05:00:00Z".parse().unwrap(),
            session: "s1".into(),
            run: "r1".into(),
            from: "By hand".into(),
            state,
            result: None,
            answer: answer.map(str::to_string),
            answer_cut: false,
        };
        let done = || vec![run(Run::Done, Some("Three new mails."))];
        let was = |s: Run| HashMap::from([("result.r1".to_string(), s)]);
        assert!(
            result_arrived(&was(Run::Working), &done()),
            "working, then done with an answer"
        );
        assert!(
            result_arrived(&was(Run::Waiting { on_app: true }), &done()),
            "waiting, then done"
        );
        assert!(
            !result_arrived(&HashMap::new(), &done()),
            "first seen already done"
        );
        assert!(
            !result_arrived(&was(Run::Done), &done()),
            "done, read again"
        );
        assert!(
            !result_arrived(&was(Run::Working), &[run(Run::Stopped, Some("x"))]),
            "stopped isn't a result"
        );
        assert!(
            !result_arrived(&was(Run::Working), &[run(Run::Done, None)]),
            "done with nothing to show"
        );
        assert!(
            !result_arrived(&was(Run::Working), &[run(Run::Working, None)]),
            "still working"
        );
        assert!(
            !result_arrived(&was(Run::Working), &[run(Run::Done, Some(""))]),
            "an empty answer is nothing to show"
        );
        assert!(
            !result_arrived(&was(Run::Working), &[run(Run::Done, Some("  \n"))]),
            "nor is a blank one"
        );
        let carded = RunResult {
            result: Some(crate::taf_result::TafResult {
                title: "Mail".into(),
                spoken: crate::taf_result::Spoken {
                    short: "Three new mails.".into(),
                    more: None,
                },
                body: crate::taf_result::Body::Other,
            }),
            ..run(Run::Done, None)
        };
        assert!(
            result_arrived(&was(Run::Working), &[carded]),
            "done with a result card and no answer"
        );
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
        assert_eq!(Motion::Rich.shown(true), Motion::Simple);
        assert_eq!(Motion::Still.shown(true), Motion::Still);
        for s in State::ALL {
            assert_eq!(frame(s, Motion::Still, 46.0, 1234.0, 1600.0), Frame::rest());
        }
    }

    #[test]
    fn idle_floats_three_loops_then_rests() {
        let p = timing().float_period_ms;
        let top = frame(State::Idle, Motion::Simple, 46.0, p / 2.0, 1600.0);
        assert!(close(top.dy, -3.0));
        assert!(close(top.scale, 1.03));
        assert!(!top.settled);
        let start = frame(State::Idle, Motion::Simple, 46.0, 0.0, 1600.0);
        assert!(close(start.dy, 0.0) && close(start.scale, 1.0));
        assert!(!frame(State::Idle, Motion::Simple, 46.0, 3.0 * p - 1.0, 1600.0).settled);
        assert!(frame(State::Idle, Motion::Simple, 46.0, 3.0 * p, 1600.0).settled);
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
        let f = frame(State::Working, Motion::Simple, 46.0, 600.0, 1600.0);
        assert!(close(f.dots_turn.unwrap(), PI / 2.0));
        assert!(close(
            frame(State::Working, Motion::Simple, 46.0, 2400.0, 1600.0)
                .dots_turn
                .unwrap(),
            0.0
        ));
    }

    #[test]
    fn needs_you_glows_between_its_two_opacities() {
        let lo = frame(State::NeedsYou, Motion::Simple, 46.0, 0.0, 1600.0)
            .glow
            .unwrap();
        let hi = frame(State::NeedsYou, Motion::Simple, 46.0, 1500.0, 1600.0)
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
        assert!(close(mid.dy, -14.0));
        assert!(mid.rings.is_empty() && mid.glow.is_none() && mid.dots_turn.is_none());
        // The rise overshoots its top before it settles there.
        let peak = (1..350)
            .map(|ms| -frame(State::Success, Motion::Simple, 200.0, ms as f64, 1600.0).dy)
            .fold(0.0, f64::max);
        assert!(peak > 14.0);
        assert!(frame(State::Success, Motion::Simple, 200.0, t.bounce_ms, 1600.0).settled);
        assert_eq!(when_seen_again(State::Success), State::Idle);
        assert_eq!(when_seen_again(State::Working), State::Working);
    }

    #[test]
    fn cubic_bezier_is_cssess() {
        assert!(close(cubic_bezier(0.42, 0.0, 1.0, 1.0, 0.0), 0.0));
        assert!(close(cubic_bezier(0.42, 0.0, 1.0, 1.0, 1.0), 1.0));
        // linear when the handles sit on the diagonal
        assert!((cubic_bezier(1.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0, 0.3) - 0.3).abs() < 1e-6);
    }
}
