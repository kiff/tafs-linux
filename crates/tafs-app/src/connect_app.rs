//! Connecting an app, as it's drawn (`design/connect-apps-mockup`, `desktop-2`): whom it's for, then the sign-in that leads, then the
//! app's other ways, each saying who keeps it. Nothing is picked beforehand, not even an only taf, and no way opens before the tap.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use tafs_core::connect::{called, App, Connectable, Route};

use crate::connect::{group, section_header, separator, Ctx};
use crate::widgets::{outline, primary, text};

/// One way (its entry), for one taf, and the box where what came of it is said.
type Connect = Rc<dyn Fn(String, String, &gtk::Box)>;

/// What the page does: connect one way for one taf (what came of it is said in the box), and a new taf with Coach.
pub(crate) struct Does {
    pub connect: Connect,
    pub new_taf: Rc<dyn Fn()>,
}

/// "Sign in · Composio holds it", "Key · tafs keeps it encrypted": who keeps it only where tafs cloud names them.
fn how_line(ctx: &Ctx, r: &Route) -> String {
    let how = ctx
        .w
        .line(if r.takes_key() {
            "connect.v2.key"
        } else {
            "connect.how.sign_in"
        })
        .unwrap_or_default();
    match &r.holder_words {
        Some(holder) => format!("{how} · {holder}"),
        None => how,
    }
}

/// The name of a way that isn't the leading one: a key, the app's own server, or as tafs cloud calls it.
fn way_name(ctx: &Ctx, app: &App, r: &Route) -> String {
    let w = &ctx.w;
    if r.takes_key() {
        return w.line("connect.how.key").unwrap_or_default();
    }
    if r.kind == "own" {
        return w
            .get("connect.v2.app_server", &[("app", called(app))])
            .unwrap_or_default();
    }
    r.name.clone().unwrap_or_else(|| called(app).to_string())
}

/// The page under its head. `picked` is a screenshot's: the first taf already tapped.
pub(crate) fn page(
    ctx: &Rc<Ctx>,
    app: &App,
    tafs: &[Connectable],
    does: Does,
    picked: bool,
) -> gtk::Box {
    let w = ctx.w.clone();
    let l = |k: &str| w.line(k).unwrap_or_default();
    let name = called(app).to_string();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    h.append(&crate::cloud_sites::app_mark(app, 48));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_valign(gtk::Align::Center);
    v.append(&text(
        &w.get("connect.prompt.connect_app", &[("vendor", &name)])
            .unwrap_or_else(|_| name.clone()),
        26,
        700,
        &["tafs-ink"],
    ));
    v.append(&text(&l("connect.v2.pick_taf"), 14, 400, &["tafs-soft"]));
    h.append(&v);
    page.append(&h);

    let ways = app.ways();
    let pick: Rc<RefCell<Option<String>>> = Rc::default();
    // Each way's button waits for the tap on a taf.
    let waits: Rc<RefCell<Vec<gtk::Button>>> = Rc::default();
    let said = crate::approval::refusal_slot();

    page.append(&section_header(&l("connect.v2.for")));
    let row = crate::widgets::wrap_row(8);
    let chips: Rc<RefCell<Vec<gtk::Button>>> = Rc::default();
    for t in tafs {
        let (_, color) = ctx.face_of(&t.id, &t.name);
        let b = crate::record::chip(&t.name, Some(color), false);
        b.set_widget_name("connect.for.taf");
        let (pick, waits, all, id, said) = (
            pick.clone(),
            waits.clone(),
            chips.clone(),
            t.id.clone(),
            said.clone(),
        );
        b.connect_clicked(move |me| {
            for c in all.borrow().iter() {
                let is = c == me;
                if is {
                    c.add_css_class("selected");
                } else {
                    c.remove_css_class("selected");
                }
                c.update_state(&[gtk::accessible::State::Selected(Some(is))]);
            }
            *pick.borrow_mut() = Some(id.clone());
            // What was said for the taf before isn't about this one.
            said.set_visible(false);
            for b in waits.borrow().iter() {
                b.set_sensitive(true);
            }
        });
        crate::widgets::in_row(&row, &b);
        chips.borrow_mut().push(b);
    }
    let new = crate::record::chip(&format!("+ {}", l("connect.v2.new_taf")), None, false);
    new.set_widget_name("connect.for.new");
    let new_taf = does.new_taf.clone();
    new.connect_clicked(move |_| new_taf());
    crate::widgets::in_row(&row, &new);
    page.append(&row);

    let press = |b: &gtk::Button, r: &Route| {
        b.set_sensitive(false);
        let (connect, pick, entry, said) = (
            does.connect.clone(),
            pick.clone(),
            r.entry.clone(),
            said.clone(),
        );
        b.connect_clicked(move |_| {
            let taf = pick.borrow().clone();
            if let Some(taf) = taf {
                connect(entry.clone(), taf, &said);
            }
        });
        waits.borrow_mut().push(b.clone());
    };
    if let Some(first) = ways.first() {
        page.append(&section_header(&l("connect.how.sign_in")));
        let g = group();
        let v = gtk::Box::new(gtk::Orientation::Vertical, 10);
        v.set_margin_top(14);
        v.set_margin_bottom(14);
        let b = primary(&if first.takes_key() {
            l("connect.v2.use_key")
        } else {
            w.get("connect.v2.sign_in_to", &[("app", &name)])
                .unwrap_or_default()
        });
        b.set_widget_name("connect.way.first");
        press(&b, first);
        v.append(&b);
        v.append(&text(&how_line(ctx, first), 14, 400, &["tafs-soft"]));
        g.append(&v);
        page.append(&g);
    }
    if ways.len() > 1 {
        page.append(&section_header(&l("connect.v2.other_ways")));
        let g = group();
        for (i, r) in ways[1..].iter().enumerate() {
            if i > 0 {
                g.append(&separator());
            }
            let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            h.set_margin_top(12);
            h.set_margin_bottom(12);
            let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
            v.set_hexpand(true);
            v.set_valign(gtk::Align::Center);
            v.append(&text(&way_name(ctx, app, r), 16, 500, &["tafs-ink"]));
            v.append(&text(&how_line(ctx, r), 13, 400, &["tafs-soft"]));
            h.append(&v);
            let b = outline(&l(if r.takes_key() {
                "connect.v2.use_key"
            } else {
                "connect.apps.connect"
            }));
            b.set_hexpand(false);
            b.set_valign(gtk::Align::Center);
            b.set_widget_name("connect.way.other");
            press(&b, r);
            h.append(&b);
            g.append(&h);
        }
        page.append(&g);
    }
    page.append(&said);
    if picked {
        if let Some(b) = chips.borrow().first() {
            b.emit_clicked();
        }
        if let Some(b) = waits.borrow().first() {
            b.emit_clicked();
        }
    }
    page
}

#[cfg(test)]
mod tests {
    /// Attack: an only taf is taken for the person's pick, or a way opens before they tapped one.
    #[test]
    fn nothing_is_picked_for_the_person() {
        let this = include_str!("connect_app.rs");
        let this = &this[..this.find("mod tests").unwrap()];
        assert_eq!(this.matches("*pick.borrow_mut() = Some(").count(), 1);
        assert!(this.contains("b.set_sensitive(false);\n        let (connect, pick, entry, said)"));
        assert!(this.contains("if let Some(taf) = taf {"));
        // Both kinds of way go through the one press.
        assert_eq!(this.matches("press(&b, ").count(), 2);
        assert_eq!(
            this.matches("connect(entry.clone(), taf, &said)").count(),
            1
        );
        // Tapped by itself only in a screenshot.
        let shot = this.find("if picked {").unwrap();
        assert!(this[..shot].matches("emit_clicked").count() == 0);
    }
}
