//! The phone the pairing page draws (`SignInArt.phone`), and the security key a yes is given with
//! here, in shapes only: never a letter, a number or
//! a word (rule 14).

use std::f64::consts::PI;

use gtk::cairo;

use crate::illustrations::{area, capsule, rgb, rounded, tone};

/// `SignInArt.phone`: a phone holding a code of squares (a pattern, never a real code), with the
/// scan's corners and a check, `size` across.
pub fn phone_art(size: i32) -> gtk::DrawingArea {
    let s = f64::from(size);
    area(size, size, move |cr| {
        let mid = s / 2.0;
        cr.arc(mid, mid, mid, 0.0, 2.0 * PI);
        rgb(cr, tone("pink"), 0.12);
        let _ = cr.fill();
        // The phone, 0.4 by 0.68, with its speaker.
        rounded(cr, s * 0.3, s * 0.16, s * 0.4, s * 0.68, s * 0.09);
        rgb(cr, tone("panel"), 1.0);
        let _ = cr.fill_preserve();
        rgb(cr, tone("ink"), 0.7);
        cr.set_line_width(s * 0.022);
        let _ = cr.stroke();
        capsule(cr, s * 0.45, s * 0.2, s * 0.1, s * 0.022, tone("ink"), 0.7);
        // The code: nine squares, six of them filled.
        let filled = [true, false, true, false, true, true, true, false, true];
        for (i, on) in filled.iter().enumerate() {
            let (column, row) = ((i % 3) as f64, (i / 3) as f64);
            let (x, y) = (s * (0.39 + column * 0.08), s * (0.37 + row * 0.08));
            rounded(cr, x, y, s * 0.06, s * 0.06, s * 0.012);
            if *on {
                rgb(cr, tone("pink"), 1.0);
            } else {
                rgb(cr, tone("ink"), 0.12);
            }
            let _ = cr.fill();
        }
        // The camera's corners round it.
        rgb(cr, tone("amber"), 1.0);
        cr.set_line_width((s * 0.016).max(1.5));
        cr.set_line_cap(cairo::LineCap::Round);
        let (l, r, t, b, arm) = (s * 0.345, s * 0.655, s * 0.325, s * 0.635, s * 0.06);
        for (x, y, dx, dy) in [
            (l, t, arm, arm),
            (r, t, -arm, arm),
            (l, b, arm, -arm),
            (r, b, -arm, -arm),
        ] {
            cr.move_to(x + dx, y);
            cr.line_to(x, y);
            cr.line_to(x, y + dy);
            let _ = cr.stroke();
        }
        // The check.
        let (kx, ky) = (s * 0.72, s * 0.74);
        cr.arc(kx, ky, s * 0.08, 0.0, 2.0 * PI);
        rgb(cr, tone("amber_text"), 1.0);
        let _ = cr.fill();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.set_line_width(s * 0.016);
        cr.move_to(kx - s * 0.03, ky);
        cr.line_to(kx - s * 0.008, ky + s * 0.024);
        cr.line_to(kx + s * 0.034, ky - s * 0.024);
        let _ = cr.stroke();
    })
}

/// The lines of a finger, `size` across, round (`x`, `y`), in one colour.
fn finger(cr: &cairo::Context, x: f64, y: f64, size: f64, colour: u32) {
    rgb(cr, colour, 1.0);
    cr.set_line_width(size * 0.085);
    cr.set_line_cap(cairo::LineCap::Round);
    // Three ridges, open below, the outer ones longer on the left as a finger's are.
    for (r, left, right) in [(0.44, 0.06, 0.02), (0.27, 0.34, 0.20), (0.10, 0.44, 0.36)] {
        let r = size * r;
        cr.new_path();
        cr.move_to(x - r - size * 0.04 * left, y + size * left);
        cr.line_to(x - r, y);
        cr.arc(x, y, r, PI, 2.0 * PI);
        cr.line_to(x + r - size * 0.05 * right, y + size * right);
        let _ = cr.stroke();
    }
    cr.new_path();
    cr.move_to(x - size * 0.42, y + size * 0.30);
    cr.line_to(x - size * 0.46, y + size * 0.36);
    let _ = cr.stroke();
}

/// The guide's first picture's badge: a finger's lines on a white disc.
pub fn finger_art(size: i32) -> gtk::DrawingArea {
    let s = f64::from(size);
    area(size, size, move |cr| {
        cr.arc(s / 2.0, s / 2.0, s * 0.48, 0.0, 2.0 * PI);
        cr.set_source_rgb(1.0, 1.0, 1.0);
        let _ = cr.fill();
        finger(cr, s / 2.0, s * 0.46, s * 0.46, tone("amber_text"));
    })
}

/// The guide's second picture: this computer, and the phone that reads a finger for it.
pub fn computer_and_phone_art(height: i32) -> gtk::DrawingArea {
    let h = f64::from(height);
    area(height * 2, height, move |cr| {
        let ink = tone("ink");
        // The computer: its screen, then its base.
        rounded(cr, h * 0.14, h * 0.26, h * 0.74, h * 0.50, h * 0.05);
        rgb(cr, tone("panel"), 1.0);
        let _ = cr.fill_preserve();
        rgb(cr, ink, 1.0);
        cr.set_line_width(h * 0.04);
        let _ = cr.stroke();
        rounded(cr, h * 0.04, h * 0.77, h * 0.94, h * 0.07, h * 0.03);
        let _ = cr.fill();
        // What goes from one to the other.
        rgb(cr, tone("amber"), 1.0);
        cr.set_line_width(h * 0.03);
        cr.set_line_cap(cairo::LineCap::Round);
        for i in 0..3 {
            let x = h * (1.07 + 0.07 * f64::from(i));
            cr.move_to(x, h * 0.46);
            cr.line_to(x + h * 0.035, h * 0.51);
            cr.line_to(x, h * 0.56);
            let _ = cr.stroke();
        }
        // The phone.
        rounded(cr, h * 1.38, h * 0.06, h * 0.50, h * 0.88, h * 0.08);
        rgb(cr, tone("panel"), 1.0);
        let _ = cr.fill_preserve();
        rgb(cr, ink, 1.0);
        cr.set_line_width(h * 0.04);
        let _ = cr.stroke();
        finger(cr, h * 1.63, h * 0.47, h * 0.22, tone("blue"));
    })
}

/// A security key, touched: its body, the plug, and the ring round what's touched, on a white disc.
pub fn key_art(size: i32) -> gtk::DrawingArea {
    let s = f64::from(size);
    area(size, size, move |cr| {
        let mid = s / 2.0;
        cr.arc(mid, mid, mid, 0.0, 2.0 * PI);
        rgb(cr, tone("panel"), 1.0);
        let _ = cr.fill();
        // The plug, then the body over it.
        rounded(cr, s * 0.43, s * 0.68, s * 0.14, s * 0.13, s * 0.012);
        rgb(cr, tone("ink"), 0.35);
        let _ = cr.fill();
        rounded(cr, s * 0.37, s * 0.2, s * 0.26, s * 0.5, s * 0.06);
        rgb(cr, tone("ink"), 1.0);
        let _ = cr.fill();
        // What's touched, and its ring.
        cr.arc(mid, s * 0.47, s * 0.075, 0.0, 2.0 * PI);
        rgb(cr, tone("amber"), 1.0);
        let _ = cr.fill();
        cr.arc(mid, s * 0.47, s * 0.105, 0.0, 2.0 * PI);
        cr.set_line_width(s * 0.014);
        rgb(cr, tone("amber"), 0.6);
        let _ = cr.stroke();
        // The hole for a key ring.
        cr.arc(mid, s * 0.265, s * 0.026, 0.0, 2.0 * PI);
        rgb(cr, tone("panel"), 1.0);
        let _ = cr.fill();
    })
}
