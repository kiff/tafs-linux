//! Get tafs ready, at the top of Home, signed in with KIFF: tafs cloud's checklist (`GET
//! /v1/ready`, read as the session each time Home is drawn and each time the window comes back to
//! the front, so a step taken elsewhere and come back from is ticked), "{done} of {total} done"
//! over a bar, each step's title, why and button, and the optional ones behind Show. It isn't drawn
//! when every counted step is done, when the read fails, or once the person hides it on this
//! computer. The lines are in `tafs-core/src/ready.rs`.

use std::rc::Rc;

use adw::prelude::*;
use tafs_core::ready::{lines, Opens, Ready, ReadyLines, StepLine};
use tafs_core::sidebar::Selection;
use tafs_core::words::WordBook;

use crate::widgets::{outline, panel, symbol, text};

/// Where the checklist is read: tafs cloud as the session.
#[derive(Clone)]
pub struct ReadySource {
    pub token: String,
    pub languages: Vec<&'static str>,
}

/// The checklist's place on Home: empty until tafs cloud answers, and left empty when it
/// shouldn't show.
pub fn checklist(
    w: Rc<WordBook>,
    source: Option<&ReadySource>,
    open: Rc<dyn Fn(Selection)>,
) -> gtk::Box {
    let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let Some(source) = source.cloned() else {
        return slot;
    };
    if crate::store::ready_hidden() {
        return slot;
    }
    let reading = Rc::new(std::cell::Cell::new(false));
    read(&w, &source, &slot, &open, &reading);
    // Back from the browser (a plan bought on kiff.dev, a step taken there): read again.
    let weak = slot.downgrade();
    crate::widgets::on_front(
        &slot,
        Rc::new(move || {
            if let Some(slot) = weak.upgrade() {
                if !crate::store::ready_hidden() {
                    read(&w, &source, &slot, &open, &reading);
                }
            }
        }),
    );
    slot
}

/// Reads the checklist and draws it in `slot` in place of what was there; one that fails
/// leaves `slot` as it was, and nothing left to do empties it. One read at a time.
fn read(
    w: &Rc<WordBook>,
    source: &ReadySource,
    slot: &gtk::Box,
    open: &Rc<dyn Fn(Selection)>,
    reading: &Rc<std::cell::Cell<bool>>,
) {
    if reading.replace(true) {
        return;
    }
    let (w, source, open, reading) = (w.clone(), source.clone(), open.clone(), reading.clone());
    let weak = slot.downgrade();
    gtk::glib::spawn_future_local(async move {
        let read = gtk::gio::spawn_blocking(move || {
            crate::kiff::ready(&source.token, &source.languages)
                .ok()
                .and_then(|a| Ready::from_cloud(&a))
        })
        .await
        .ok()
        .flatten();
        reading.set(false);
        let Some(slot) = weak.upgrade() else {
            return;
        };
        // A read that failed: what was drawn stays.
        let Some(r) = read else {
            return;
        };
        while let Some(c) = slot.first_child() {
            slot.remove(&c);
        }
        // Nothing left: not drawn.
        if !r.shows() || crate::store::ready_hidden() {
            return;
        }
        if let Ok(l) = lines(&w, &r) {
            slot.append(&drawn(&l, &slot, &open));
        }
    });
}

fn drawn(l: &ReadyLines, slot: &gtk::Box, open: &Rc<dyn Fn(Selection)>) -> gtk::Box {
    let p = panel(false);
    p.set_widget_name("home.ready");
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let title = text(&l.title, 17, 700, &["tafs-ink"]);
    title.set_hexpand(true);
    head.append(&title);
    let hide = gtk::Button::with_label(&l.hide);
    hide.add_css_class("flat");
    hide.set_widget_name("home.ready.hide");
    {
        let slot = slot.downgrade();
        hide.connect_clicked(move |_| {
            crate::store::set_ready_hidden(true);
            if let Some(slot) = slot.upgrade() {
                while let Some(c) = slot.first_child() {
                    slot.remove(&c);
                }
            }
        });
    }
    head.append(&hide);
    p.append(&head);
    p.append(&text(&l.progress, 13, 400, &["tafs-dim"]));
    p.append(&crate::usage::meter(
        l.fraction,
        tafs_core::usage::Tone::Calm,
    ));
    for s in &l.steps {
        p.append(&step_row(s, open));
    }
    if let Some(label) = &l.optional_label {
        let more = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        let words = text(label, 13, 400, &["tafs-soft"]);
        words.set_hexpand(true);
        more.append(&words);
        let show = gtk::Button::with_label(&l.show);
        show.add_css_class("flat");
        show.set_widget_name("home.ready.show");
        more.append(&show);
        p.append(&more);
        let optional = gtk::Box::new(gtk::Orientation::Vertical, 12);
        for s in &l.optional {
            optional.append(&step_row(s, open));
        }
        let revealer = gtk::Revealer::new();
        revealer.set_child(Some(&optional));
        show.connect_clicked({
            let revealer = revealer.clone();
            move |b| {
                revealer.set_reveal_child(true);
                b.set_visible(false);
            }
        });
        p.append(&revealer);
    }
    p.append(&text(&l.leaves, 12, 400, &["tafs-dim"]));
    p
}

/// A step: ticked or open, its title and why, and its button while it's left.
fn step_row(s: &StepLine, open: &Rc<dyn Fn(Selection)>) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let mark: gtk::Widget = if s.done {
        let tick = symbol("tafs-check-circle-fill-symbolic", 18);
        tick.add_css_class("tafs-ok");
        tick.upcast()
    } else {
        ring().upcast()
    };
    mark.set_valign(gtk::Align::Start);
    row.append(&mark);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    words.set_hexpand(true);
    words.append(&text(
        &s.title,
        14,
        600,
        &[if s.done { "tafs-dim" } else { "tafs-ink" }],
    ));
    if let Some(why) = s.why.as_deref().filter(|_| !s.done) {
        words.append(&text(why, 13, 400, &["tafs-dim"]));
    }
    row.append(&words);
    // Where the step is taken on the phone, the line that says so stands in the button's place.
    if let Some(instead) = &s.instead {
        let line = text(instead, 13, 400, &["tafs-soft"]);
        line.set_valign(gtk::Align::Center);
        line.set_max_width_chars(28);
        row.append(&line);
    }
    if let Some((label, opens)) = &s.button {
        let b = outline(label);
        b.set_hexpand(false);
        b.set_valign(gtk::Align::Center);
        b.update_property(&[gtk::accessible::Property::Label(&format!(
            "{label}, {}",
            s.title
        ))]);
        let (open, opens) = (open.clone(), *opens);
        b.connect_clicked(move |_| match opens {
            Opens::Plans => {
                crate::usage::open_plans();
                open(Selection::Usage);
            }
            Opens::ConnectApps => open(Selection::ConnectApps),
            Opens::Coach => open(Selection::Coach),
            Opens::Chrome => open(Selection::Chrome),
            Opens::Devices => open(Selection::Devices),
        });
        row.append(&b);
    }
    row
}

/// A step still to do: an empty ring in the dim colour, the size of the tick.
fn ring() -> gtk::DrawingArea {
    let ring = gtk::DrawingArea::new();
    ring.set_content_width(18);
    ring.set_content_height(18);
    ring.add_css_class("tafs-dim");
    ring.set_draw_func(|area, cr, width, height| {
        let c = area.color();
        cr.set_source_rgba(
            c.red() as f64,
            c.green() as f64,
            c.blue() as f64,
            c.alpha() as f64,
        );
        cr.set_line_width(1.5);
        let r = (width.min(height) as f64 - 3.0) / 2.0;
        cr.arc(
            width as f64 / 2.0,
            height as f64 / 2.0,
            r,
            0.0,
            std::f64::consts::TAU,
        );
        let _ = cr.stroke();
    });
    ring
}
