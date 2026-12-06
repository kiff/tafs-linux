//! The mascot's Idle motion, from the shared layers and timing (`layers.json`, `idle.timing.json`):
//! where each layer is drawn at a moment of the loop. The app draws the approved still's layers and
//! moves them by these numbers; nothing here draws.
//!
//! Every wave is `amplitude * sin(2π * (cycles * t / loop + phase))` with whole cycles, so the loop's
//! last moment meets its first with no jump. With the system's reduced motion on, the app draws the
//! rest pose (`Pose::REST` for every layer): the approved still, cut out.

use std::collections::HashMap;

use serde::Deserialize;

/// What a layer is: the body (the face piece), an eye, or a detached piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Body,
    Eye,
    EyeClosed,
    Piece,
}

/// One layer, placed on the canvas (`layers.json`): its file, its spot, and the point it turns or
/// closes about, from its own top left.
#[derive(Debug, Clone, Deserialize)]
pub struct Layer {
    pub name: String,
    pub file: String,
    pub role: Role,
    pub z: i32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub pivot: Option<(f64, f64)>,
    /// A state drawn by swapping rather than moving (the closed eyes): not drawn by an app that
    /// moves the layers.
    #[serde(default = "drawn")]
    pub drawn: bool,
}

fn drawn() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Deserialize)]
struct Wave {
    amplitude: f64,
    cycles: f64,
    phase: f64,
}

impl Wave {
    fn at(&self, t: f64, period: f64) -> f64 {
        self.amplitude * (std::f64::consts::TAU * (self.cycles * t / period + self.phase)).sin()
    }
}

#[derive(Debug, Clone, Deserialize)]
struct Float {
    x: Wave,
    y: Wave,
}

#[derive(Debug, Clone, Deserialize)]
struct Drift {
    x: Wave,
    y: Wave,
    rotate_degrees: Wave,
}

#[derive(Debug, Clone, Deserialize)]
struct Blink {
    at_seconds: f64,
    close_seconds: f64,
    hold_seconds: f64,
    open_seconds: f64,
    min_scale_y: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct Timing {
    loop_seconds: f64,
    float: Float,
    drift: HashMap<String, serde_json::Value>,
    blink: Blink,
    #[serde(default)]
    settle: Option<Settle>,
    #[serde(default)]
    float_points: Option<FloatPoints>,
}

/// The float's height in points by the mascot's drawn size, the simple motion's rule: two anchors
/// `(drawn size, points top to bottom)`, linear between them, proportional below the first and
/// above the second.
#[derive(Debug, Clone, Deserialize)]
struct FloatPoints {
    anchors: [(f64, f64); 2],
}

/// How Idle comes to rest after a change: `loops` loops of motion, the last easing to the still.
#[derive(Debug, Clone, Deserialize)]
struct Settle {
    loops: u32,
}

#[derive(Debug, Clone, Deserialize)]
struct Canvas {
    canvas: (f64, f64),
    layers: Vec<Layer>,
}

/// Where a layer is drawn at a moment: moved by `dx`, `dy` (canvas units), turned and squashed
/// about its pivot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub dx: f64,
    pub dy: f64,
    pub rotate_degrees: f64,
    pub scale_y: f64,
}

impl Pose {
    /// The approved still's own place: no move, no turn, eyes as drawn.
    pub const REST: Pose = Pose {
        dx: 0.0,
        dy: 0.0,
        rotate_degrees: 0.0,
        scale_y: 1.0,
    };
}

/// The Idle state: its layers, back to front, and its motion.
#[derive(Debug, Clone)]
pub struct Idle {
    /// The canvas's side, in its units (the layers are placed on it).
    pub canvas: f64,
    /// The layers an app draws, back to front.
    pub layers: Vec<Layer>,
    timing: Timing,
    drift: HashMap<String, Drift>,
}

impl Idle {
    pub fn parse(layers_json: &str, timing_json: &str) -> Result<Idle, String> {
        let c: Canvas = serde_json::from_str(layers_json).map_err(|e| format!("layers: {e}"))?;
        let timing: Timing =
            serde_json::from_str(timing_json).map_err(|e| format!("timing: {e}"))?;
        if timing.loop_seconds <= 0.0 {
            return Err("timing: loop_seconds must be above 0".into());
        }
        if timing.settle.as_ref().is_some_and(|s| s.loops == 0) {
            return Err("timing: settle.loops must be at least 1".into());
        }
        if let Some(f) = &timing.float_points {
            let [(d0, p0), (d1, p1)] = f.anchors;
            if !(d0 > 0.0 && d1 > d0 && p0 > 0.0 && p1 > 0.0) {
                return Err("timing: float_points.anchors must be two growing sizes, each with points above 0".into());
            }
        }
        let mut drift = HashMap::new();
        for (name, v) in &timing.drift {
            // `applies_to` sits beside the pieces as a note.
            if v.is_object() {
                let d: Drift =
                    serde_json::from_value(v.clone()).map_err(|e| format!("drift {name}: {e}"))?;
                drift.insert(name.clone(), d);
            }
        }
        let mut layers: Vec<Layer> = c.layers.into_iter().filter(|l| l.drawn).collect();
        layers.sort_by_key(|l| l.z);
        Ok(Idle {
            canvas: c.canvas.0,
            layers,
            timing,
            drift,
        })
    }

    /// The square the drawing needs on the canvas, `(x, y, side)`: every layer's rectangle, with
    /// room around it for the float and the drift (`margin` canvas units), so an app can show the
    /// mascot as large as its spot allows without cutting a moving piece.
    pub fn bounds(&self, margin: f64) -> (f64, f64, f64) {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for l in &self.layers {
            x0 = x0.min(l.x);
            y0 = y0.min(l.y);
            x1 = x1.max(l.x + l.width);
            y1 = y1.max(l.y + l.height);
        }
        let side = (x1 - x0).max(y1 - y0) + 2.0 * margin;
        ((x0 + x1 - side) / 2.0, (y0 + y1 - side) / 2.0, side)
    }

    pub fn loop_seconds(&self) -> f64 {
        self.timing.loop_seconds
    }

    /// How long Idle moves after a change before it rests on the still (`None`: it never rests).
    pub fn settle_seconds(&self) -> Option<f64> {
        self.timing
            .settle
            .as_ref()
            .map(|s| f64::from(s.loops) * self.timing.loop_seconds)
    }

    /// Whether Idle has come to rest, `elapsed` seconds after a change.
    pub fn settled(&self, elapsed: f64) -> bool {
        self.settle_seconds().is_some_and(|end| elapsed >= end)
    }

    /// How far the float goes, top to bottom, in points, for the mascot drawn `drawn` points
    /// square (`None` when the timing gives no rule: the float's own amplitude holds).
    pub fn float_points(&self, drawn: f64) -> Option<f64> {
        let [(d0, p0), (d1, p1)] = self.timing.float_points.as_ref()?.anchors;
        Some(if drawn < d0 {
            p0 * drawn / d0
        } else if drawn > d1 {
            p1 * drawn / d1
        } else {
            p0 + (drawn - d0) * (p1 - p0) / (d1 - d0)
        })
    }

    /// The layer's pose `elapsed` seconds after a change. It loops; with a settle, the float and
    /// the drift ease to nothing over the last loop (half a cosine, so with no jump at either end),
    /// the blink keeps its time, and from then on it's the still.
    pub fn pose_after(&self, layer: &Layer, elapsed: f64) -> Pose {
        self.eased(layer, elapsed, self.timing.float.y.amplitude)
    }

    /// The same, for the mascot drawn `drawn` points square with `units_per_point` canvas units to
    /// a point: the float's height follows the size by the timing's points rule.
    pub fn pose_after_drawn(
        &self,
        layer: &Layer,
        elapsed: f64,
        drawn: f64,
        units_per_point: f64,
    ) -> Pose {
        let float_y = self
            .float_points(drawn)
            .map_or(self.timing.float.y.amplitude, |points| {
                points / 2.0 * units_per_point
            });
        self.eased(layer, elapsed, float_y)
    }

    fn eased(&self, layer: &Layer, elapsed: f64, float_y: f64) -> Pose {
        let Some(end) = self.settle_seconds() else {
            return self.pose_with(layer, elapsed, float_y);
        };
        if elapsed >= end {
            return Pose::REST;
        }
        let mut pose = self.pose_with(layer, elapsed, float_y);
        let last = end - self.timing.loop_seconds;
        if elapsed > last {
            let u = (elapsed - last) / self.timing.loop_seconds;
            let k = 0.5 * (1.0 + (std::f64::consts::PI * u).cos());
            pose.dx *= k;
            pose.dy *= k;
            pose.rotate_degrees *= k;
        }
        pose
    }

    /// The layer's pose `t` seconds into the loop (any `t`: it's taken within the loop).
    pub fn pose(&self, layer: &Layer, t: f64) -> Pose {
        self.pose_with(layer, t, self.timing.float.y.amplitude)
    }

    fn pose_with(&self, layer: &Layer, t: f64, float_y: f64) -> Pose {
        let period = self.timing.loop_seconds;
        let t = t.rem_euclid(period);
        let f = &self.timing.float;
        let y = Wave {
            amplitude: float_y,
            ..f.y
        };
        let mut pose = Pose {
            dx: f.x.at(t, period),
            dy: y.at(t, period),
            ..Pose::REST
        };
        match layer.role {
            Role::Piece => {
                if let Some(d) = self.drift.get(&layer.name) {
                    pose.dx += d.x.at(t, period);
                    pose.dy += d.y.at(t, period);
                    pose.rotate_degrees = d.rotate_degrees.at(t, period);
                }
            }
            Role::Eye => pose.scale_y = self.blink(t),
            Role::Body | Role::EyeClosed => {}
        }
        pose
    }

    /// The eyes' height (1 open, `min_scale_y` shut) `t` seconds into the loop: one blink.
    fn blink(&self, t: f64) -> f64 {
        let b = &self.timing.blink;
        let ease = |x: f64| {
            let x = x.clamp(0.0, 1.0);
            if x < 0.5 {
                4.0 * x * x * x
            } else {
                1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
            }
        };
        let shut = 1.0 - b.min_scale_y;
        let s = t - b.at_seconds;
        if s < 0.0 {
            1.0
        } else if s < b.close_seconds {
            1.0 - shut * ease(s / b.close_seconds)
        } else if s < b.close_seconds + b.hold_seconds {
            b.min_scale_y
        } else if s < b.close_seconds + b.hold_seconds + b.open_seconds {
            b.min_scale_y + shut * ease((s - b.close_seconds - b.hold_seconds) / b.open_seconds)
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYERS: &str = include_str!("../../tafs-app/assets/mascot/idle/layers.json");
    const TIMING: &str = include_str!("../../tafs-app/assets/mascot/idle/idle.timing.json");

    fn idle() -> Idle {
        Idle::parse(LAYERS, TIMING).unwrap()
    }

    #[test]
    fn the_layers_are_the_body_two_eyes_and_four_pieces_back_to_front() {
        let i = idle();
        assert_eq!(i.canvas, 512.0);
        let roles: Vec<Role> = i.layers.iter().map(|l| l.role).collect();
        assert_eq!(roles.iter().filter(|r| **r == Role::Body).count(), 1);
        assert_eq!(roles.iter().filter(|r| **r == Role::Eye).count(), 2);
        assert_eq!(roles.iter().filter(|r| **r == Role::Piece).count(), 4);
        // The closed eyes are a swap state, never drawn over the open ones.
        assert!(!roles.contains(&Role::EyeClosed));
        assert!(i.layers.windows(2).all(|w| w[0].z <= w[1].z));
        // Every piece moves on its own.
        for l in i.layers.iter().filter(|l| l.role == Role::Piece) {
            assert!(i.drift.contains_key(&l.name), "{} has no drift", l.name);
        }
    }

    /// The loop's last moment meets its first: every layer's pose at the end is its pose at the
    /// start, so there's no jump at the seam.
    #[test]
    fn the_loop_meets_itself_with_no_jump() {
        let i = idle();
        let end = i.loop_seconds();
        for l in &i.layers {
            let (a, b) = (i.pose(l, 0.0), i.pose(l, end - 1e-9));
            assert!((a.dx - b.dx).abs() < 1e-6, "{}", l.name);
            assert!((a.dy - b.dy).abs() < 1e-6, "{}", l.name);
            assert!(
                (a.rotate_degrees - b.rotate_degrees).abs() < 1e-6,
                "{}",
                l.name
            );
            assert!((a.scale_y - b.scale_y).abs() < 1e-6, "{}", l.name);
            // A second loop is the first again.
            let (c, d) = (i.pose(l, 0.7), i.pose(l, 0.7 + end));
            assert!(
                (c.dx - d.dx).abs() < 1e-9 && (c.dy - d.dy).abs() < 1e-9,
                "{}",
                l.name
            );
        }
    }

    /// One soft blink a loop: the eyes shut once, to their least height, and are open otherwise.
    #[test]
    fn the_eyes_blink_once_a_loop() {
        let i = idle();
        let eye = i.layers.iter().find(|l| l.role == Role::Eye).unwrap();
        let steps = 2400;
        let heights: Vec<f64> = (0..steps)
            .map(|k| {
                i.pose(eye, i.loop_seconds() * k as f64 / steps as f64)
                    .scale_y
            })
            .collect();
        let closings = heights
            .windows(2)
            .filter(|w| w[0] >= 0.5 && w[1] < 0.5)
            .count();
        assert_eq!(closings, 1);
        let least = heights.iter().cloned().fold(f64::MAX, f64::min);
        assert!((least - 0.1).abs() < 1e-9);
        assert_eq!(heights[0], 1.0);
        // The body doesn't blink, and moves only with the float.
        let body = i.layers.iter().find(|l| l.role == Role::Body).unwrap();
        assert_eq!(i.pose(body, 2.4).scale_y, 1.0);
        assert_eq!(i.pose(body, 2.4).rotate_degrees, 0.0);
    }

    /// The float stays small: a few canvas units, and a piece's drift a few more.
    #[test]
    fn the_float_and_the_drift_stay_small() {
        let i = idle();
        for l in &i.layers {
            for k in 0..200 {
                let p = i.pose(l, i.loop_seconds() * f64::from(k) / 200.0);
                assert!(p.dx.abs() <= 12.0 && p.dy.abs() <= 16.0, "{}", l.name);
                assert!(p.rotate_degrees.abs() <= 10.0, "{}", l.name);
            }
        }
    }

    /// The square fits every layer with room to move, and stays inside the canvas's scale.
    #[test]
    fn the_bounds_hold_every_layer_with_room_to_move() {
        let i = idle();
        let (x, y, side) = i.bounds(16.0);
        for l in &i.layers {
            assert!(
                l.x >= x + 16.0 - 1e-9 && l.y >= y + 16.0 - 1e-9,
                "{}",
                l.name
            );
            assert!(l.x + l.width <= x + side - 16.0 + 1e-9, "{}", l.name);
            assert!(l.y + l.height <= y + side - 16.0 + 1e-9, "{}", l.name);
        }
        assert!(side < i.canvas);
    }

    #[test]
    fn a_broken_timing_is_refused() {
        assert!(Idle::parse(LAYERS, "{}").is_err());
        assert!(Idle::parse("[]", TIMING).is_err());
        let zero = TIMING.replace("\"loop_seconds\": 4.0", "\"loop_seconds\": 0");
        assert_ne!(zero, TIMING);
        assert!(Idle::parse(LAYERS, &zero).is_err());
        let never = TIMING.replace("\"loops\": 3", "\"loops\": 0");
        assert_ne!(never, TIMING);
        assert!(Idle::parse(LAYERS, &never).is_err());
    }

    /// After a change Idle moves for its loops, comes to rest on the still with no jump, and stays.
    #[test]
    fn idle_settles_on_the_still_with_no_jump() {
        let i = idle();
        let end = i.settle_seconds().expect("the timing settles");
        assert!((end - 3.0 * i.loop_seconds()).abs() < 1e-9);
        let steps = 3000;
        for l in &i.layers {
            let mut before = i.pose_after(l, 0.0);
            assert_eq!(
                before,
                i.pose(l, 0.0),
                "{}: moves as the loop does at first",
                l.name
            );
            for k in 1..=steps {
                let t = end * f64::from(k) / f64::from(steps);
                let p = i.pose_after(l, t);
                // A frame at 30 fps moves a piece at most a few units, even while it eases out.
                assert!(
                    (p.dx - before.dx).abs() < 1.0 && (p.dy - before.dy).abs() < 1.0,
                    "{} at {t}",
                    l.name
                );
                assert!(
                    (p.rotate_degrees - before.rotate_degrees).abs() < 0.5,
                    "{}",
                    l.name
                );
                before = p;
            }
            assert_eq!(i.pose_after(l, end), Pose::REST, "{}", l.name);
            assert_eq!(i.pose_after(l, end + 100.0), Pose::REST, "{}", l.name);
        }
        assert!(!i.settled(end - 0.01) && i.settled(end));
    }

    /// The loop and the float follow the simple motion's: 4 s, and the float's height by drawn
    /// size from its two anchors (a 46-point face floats 3, a 200-point mascot 8).
    #[test]
    fn the_loop_and_float_follow_simple() {
        let i = idle();
        assert_eq!(i.loop_seconds(), 4.0);
        for (drawn, points) in [
            (23.0, 1.5),
            (44.0, 2.87),
            (46.0, 3.0),
            (120.0, 5.4),
            (200.0, 8.0),
            (220.0, 8.8),
        ] {
            let got = i.float_points(drawn).unwrap();
            assert!((got - points).abs() < 0.01, "{drawn}: {got}");
        }
        // Drawn: the body's float, top to bottom, is that many points at each size.
        let (_, _, side) = i.bounds(16.0);
        let body = i.layers.iter().find(|l| l.role == Role::Body).unwrap();
        for drawn in [46.0, 200.0] {
            let (mut lo, mut hi) = (f64::MAX, f64::MIN);
            for k in 0..400 {
                let dy = i
                    .pose_after_drawn(
                        body,
                        i.loop_seconds() * f64::from(k) / 400.0,
                        drawn,
                        side / drawn,
                    )
                    .dy;
                lo = lo.min(dy);
                hi = hi.max(dy);
            }
            let points = (hi - lo) * drawn / side;
            assert!(
                (points - i.float_points(drawn).unwrap()).abs() < 0.02,
                "{drawn}: {points}"
            );
        }
    }
}
