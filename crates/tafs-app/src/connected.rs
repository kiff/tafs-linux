//! The phone the pairing page draws (`SignInArt.phone`), in shapes only: never a letter, a number or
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
