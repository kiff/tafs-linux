//! A paired Chrome's page in Connect apps as it's drawn (`design/connect-apps-mockup`, `desktop-3`, 28 December): its computer's name, when
//! it was paired, its tafs each with Remove access, the one line on what a taf may do there, Unpair this Chrome and Pair another Chrome.
//! No Limited or Full: what each taf may do there is its Card's.

use std::rc::Rc;

use gtk::prelude::*;
use tafs_core::chrome::Chrome;

use crate::connect::{group, section_header, separator, Ctx};
use crate::widgets::{one_line, outline, text};

/// "Used by Rae and Bo", else when it was paired, for its row and under its name.
pub(crate) fn line(ctx: &Ctx, c: &Chrome) -> String {
    let w = &ctx.w;
    if !c.tafs.is_empty() {
        let mut names: Vec<String> = vec![];
        for t in &c.tafs {
            if !names.contains(&t.name) {
                names.push(t.name.clone());
            }
        }
        let tafs = tafs_core::words::list(w.language(), &names);
        return w
            .get("connect.apps.used_by", &[("tafs", &tafs)])
            .unwrap_or_default();
    }
    paired(ctx, c)
}

fn paired(ctx: &Ctx, c: &Chrome) -> String {
    let w = &ctx.w;
    c.paired_at
        .and_then(|at| {
            let day = at.with_timezone(&chrono::Local).date_naive();
            let date = tafs_core::locale::short_date(w.language(), day);
            w.get("connect.v2.paired_on", &[("date", &date)]).ok()
        })
        .unwrap_or_default()
}

fn button(words: &str, removes: bool) -> gtk::Button {
    let b = outline(words);
    b.set_hexpand(false);
    b.set_valign(gtk::Align::Center);
    if removes {
        b.add_css_class("tafs-no");
    }
    b
}

/// The page under its head. `unpair` asks first, and what it ends is in its question; `pair` opens where a Chrome is paired.
pub(crate) fn page(
    ctx: &Rc<Ctx>,
    c: &Chrome,
    unpair: impl Fn(&gtk::Button) + 'static,
    pair: Rc<dyn Fn()>,
) -> gtk::Box {
    let l = |k: &str| ctx.w.line(k).unwrap_or_default();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    let letter = tafs_core::sidebar::initial(&c.name);
    h.append(&crate::cloud_sites::tile(&letter, 48));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_valign(gtk::Align::Center);
    v.append(&text(&c.name, 26, 700, &["tafs-ink"]));
    v.append(&text(&paired(ctx, c), 14, 400, &["tafs-soft"]));
    h.append(&v);
    page.append(&h);
    // What a press can't do here is said under the rows.
    let under = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let tafs: Vec<_> = c.tafs.iter().filter(|t| !ctx.is_over(&t.grant)).collect();
    if !tafs.is_empty() {
        page.append(&section_header(&l("connect.v2.its_tafs")));
        let rows = group();
        for (i, t) in tafs.iter().enumerate() {
            if i > 0 {
                rows.append(&separator());
            }
            let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            r.set_margin_top(12);
            r.set_margin_bottom(12);
            let (initial, color) = ctx.face_named(&t.name);
            r.append(&crate::widgets::taf_avatar(&initial, color, 26, None));
            let name = one_line(&t.name, 16, 500, &["tafs-ink"]);
            name.set_hexpand(true);
            r.append(&name);
            // Only on a connection this computer read itself: what's signed is what planque holds.
            let grant = ctx
                .grants
                .borrow()
                .iter()
                .find(|g| g.id == t.grant)
                .cloned();
            if let Some(g) = grant.filter(|_| ctx.manages()) {
                let b = button(&l("connect.disconnect_button"), true);
                b.set_widget_name("connect.chrome.remove-access");
                let (ctx, under) = (ctx.clone(), under.clone());
                b.connect_clicked(move |b| crate::connections::remove(&ctx, &g, b, &under));
                r.append(&b);
            }
            rows.append(&r);
        }
        page.append(&rows);
        page.append(&under);
        // True only where each of them lists its sites. A Chrome that its tafs' Cards limit has no line yet.
        if c.keeps_to_sites {
            page.append(&text(
                &l("connect.v2.chrome_card_line"),
                14,
                400,
                &["tafs-soft"],
            ));
        }
    }
    let acts = crate::widgets::wrap_row(10);
    let end = button(&l("connect.v2.unpair_chrome"), true);
    end.set_widget_name("connect.chrome.unpair");
    end.connect_clicked(unpair);
    crate::widgets::in_row(&acts, &end);
    let another = button(&l("connect.v2.pair_another_chrome"), false);
    another.set_widget_name("connect.chrome.pair-another");
    another.connect_clicked(move |_| pair());
    crate::widgets::in_row(&acts, &another);
    page.append(&acts);
    page
}

#[cfg(test)]
mod tests {
    /// Attack: a press unpairs with no question, or a taf's access ends by its name alone.
    #[test]
    fn nothing_ends_without_its_question() {
        let this = include_str!("paired_chrome.rs");
        let this = &this[..this.find("mod tests").unwrap()];
        assert!(this.contains("grant.filter(|_| ctx.manages())"));
        assert_eq!(this.matches("crate::connections::remove(").count(), 1);
        assert!(!this.contains("Safe::"));
        let line = this.find("connect.v2.chrome_card_line").unwrap();
        assert!(this[..line].trim_end().ends_with(
            "if c.keeps_to_sites {\n            page.append(&text(\n                &l(\""
        ));
        let chrome = include_str!("chrome.rs");
        let asks = chrome.find("pub(crate) fn ask_unpair(").unwrap();
        let ends = chrome.find("unpair(&source, &id)).await").unwrap();
        assert!(
            asks < ends,
            "planque is told only from the question's own answer"
        );
        assert_eq!(chrome.matches("unpair(&source, &id)").count(), 1);
    }
}
