//! The celebration after signing in either way (`ConnectedView`): its drawing
//! (`SignInArt.connected`) in shapes only, never a letter, a number or a word (rule 14), the
//! computer and the phone joined; `sign_in.connected` and `sign_in.connected_line`; Let's go.

use std::f64::consts::PI;
use std::rc::Rc;

use adw::prelude::*;
use gtk::cairo;
use tafs_core::words::WordBook;

use crate::illustrations::{area, capsule, mark, rgb, rounded, tone};
use crate::widgets::{primary, text};

/// `SignInArt.connected`: the computer and the phone, a check between them.
pub fn connected_art() -> gtk::DrawingArea {
    area(360, 170, |cr| {
        let (ink, check) = (tone("ink"), tone("amber_text"));
        // The computer, 200 × 136, and the phone, 80 × 156, 40 apart, on one baseline.
        let base = 165.0;
        let (cx, cy, cw, ch) = (20.0, base - 136.0, 200.0, 136.0);
        let (px, py, pw, ph) = (cx + cw + 40.0, base - 156.0, 80.0, 156.0);
        for (x, y, w, h, r) in [(cx, cy, cw, ch, 16.0), (px, py, pw, ph, 22.0)] {
            rounded(cr, x, y, w, h, r);
            cr.set_source_rgb(1.0, 1.0, 1.0);
            let _ = cr.fill_preserve();
            rgb(cr, ink, 1.0);
            cr.set_line_width(3.0);
            let _ = cr.stroke();
        }
        mark(cr, cx + 16.0, cy + 16.0, 30.0, 9.0);
        capsule(cr, cx + 16.0, cy + 54.0, 110.0, 8.0, 0x1B1726, 0.8);
        capsule(cr, cx + 16.0, cy + 70.0, 80.0, 8.0, 0x1B1726, 0.18);
        // The check, 52 across, 60 right of the middle.
        let (kx, ky) = (180.0 + 60.0, base - 78.0);
        for i in 1..=5 {
            cr.arc(kx, ky + 8.0, 26.0 + i as f64 * 2.0, 0.0, 2.0 * PI);
            rgb(cr, tone("amber"), 0.05);
            let _ = cr.fill();
        }
        cr.arc(kx, ky, 26.0, 0.0, 2.0 * PI);
        rgb(cr, check, 1.0);
        let _ = cr.fill();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.set_line_width(4.0);
        cr.set_line_cap(cairo::LineCap::Round);
        cr.set_line_join(cairo::LineJoin::Round);
        cr.move_to(kx - 10.0, ky + 1.0);
        cr.line_to(kx - 3.0, ky + 8.0);
        cr.line_to(kx + 11.0, ky - 8.0);
        let _ = cr.stroke();
    })
}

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

/// `ConnectedView`, over the window after signing in either way: the drawing, the two lines (30
/// bold), Let's go. Closing it is Let's go.
pub fn present(parent: &impl IsA<gtk::Widget>, w: &Rc<WordBook>) {
    present_then(parent, w, || {});
}

/// The celebration, then `after` once it closes (the three cards follow it).
pub fn present_then(parent: &impl IsA<gtk::Widget>, w: &Rc<WordBook>, after: impl Fn() + 'static) {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 32);
    column.set_margin_start(32);
    column.set_margin_end(32);
    column.set_margin_top(48);
    column.set_margin_bottom(48);
    column.set_valign(gtk::Align::Center);
    column.append(&connected_art());
    let lines = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for key in ["sign_in.connected", "sign_in.connected_line"] {
        let l = text(&w.line(key).unwrap_or_default(), 30, 700, &["tafs-ink"]);
        l.set_xalign(0.5);
        l.set_justify(gtk::Justification::Center);
        lines.append(&l);
    }
    column.append(&lines);
    let go = primary(&w.line("sign_in.lets_go").unwrap_or_default());
    go.set_widget_name("signIn.letsGo");
    go.set_halign(gtk::Align::Center);
    go.set_size_request(320, -1);
    go.set_hexpand(false);
    column.append(&go);
    // The screen's own background, edge to edge, the drawing and the words in its middle.
    let screen = gtk::Box::new(gtk::Orientation::Vertical, 0);
    screen.set_vexpand(true);
    screen.append(&column);
    column.set_vexpand(true);
    crate::widgets::ground(&screen);
    let dialog = adw::Dialog::new();
    dialog.set_child(Some(&screen));
    dialog.set_content_width(640);
    dialog.set_content_height(560);
    {
        let dialog = dialog.clone();
        go.connect_clicked(move |_| {
            dialog.close();
        });
    }
    dialog.connect_closed(move |_| after());
    dialog.present(Some(parent));
}
