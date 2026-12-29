//! The cloud browser's page in Connect apps as it's drawn (`design/connect-apps-mockup`, `ipad-7`, 28 December): each site once, with the
//! tafs behind it, those that need their person first. A sign-in is a taf's own at a site, so Sign in again stands under that taf alone.

use std::rc::Rc;

use gtk::prelude::*;
use tafs_core::connect_page::CloudSite;
use tafs_core::words::WordBook;

use crate::connect::{group, section_header, separator};
use crate::widgets::{outline, text};

/// Two letters on a tile, for a site that has no logo of its own.
pub(crate) fn tile(letters: &str, size: i32) -> gtk::Label {
    let t = text(letters, 13, 700, &["tafs-soft"]);
    t.add_css_class("tafs-initials");
    t.set_size_request(size, size);
    t.set_valign(gtk::Align::Center);
    t.set_xalign(0.5);
    t.set_accessible_role(gtk::AccessibleRole::Presentation);
    t
}

/// An app's logo; its first letter on a tile while none has come, so a row never begins with nothing.
pub(crate) fn app_mark(app: &tafs_core::connect::App, size: i32) -> gtk::Widget {
    let over = gtk::Overlay::new();
    over.set_valign(gtk::Align::Center);
    let letter = tile(&tafs_core::sidebar::initial(app.display_name()), size);
    over.set_child(Some(&letter));
    if let Some(url) = tafs_core::recipes::logo_url(app.logo.as_deref()) {
        let logo = crate::recipes::logo(url, size);
        // The letter goes as the logo comes, and holds its place meanwhile.
        logo.bind_property("visible", &letter, "opacity")
            .transform_to(|_, seen: bool| Some(if seen { 0.0f64 } else { 1.0 }))
            .sync_create()
            .build();
        over.add_overlay(&logo);
    }
    over.upcast()
}

fn lines(first: &str, second: &str, tone: &str) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    v.append(&text(first, 15, 400, &["tafs-ink"]));
    if !second.is_empty() {
        v.append(&text(second, 13, 400, &[tone]));
    }
    v
}

fn padded() -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    r.set_margin_top(12);
    r.set_margin_bottom(12);
    r
}

/// The page under its head.
pub(crate) fn page(w: &Rc<WordBook>, sites: &[CloudSite]) -> gtk::Box {
    let l = |k: &str| w.line(k).unwrap_or_default();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    page.append(&text(
        &l("connect.v2.cloud_browser"),
        26,
        700,
        &["tafs-ink"],
    ));
    page.append(&text(
        &l("connect.v2.cloud_browser_body"),
        14,
        400,
        &["tafs-soft"],
    ));
    if sites.is_empty() {
        return page;
    }
    page.append(&section_header(&l("connect.v2.sites")));
    let rows = group();
    // What Sign in again can't do here, and where on the phone it's done, under the sites.
    let refused = gtk::Box::new(gtk::Orientation::Vertical, 8);
    refused.set_visible(false);
    for (i, s) in sites.iter().enumerate() {
        if i > 0 {
            rows.append(&separator());
        }
        let r = padded();
        r.set_widget_name("connect.site");
        r.append(&tile(&tafs_core::browser_ways::initials(&s.site), 32));
        let used = s
            .tafs_words
            .as_ref()
            .and_then(|t| w.get("connect.apps.used_by", &[("tafs", t)]).ok());
        r.append(&lines(&s.site, &used.unwrap_or_default(), "tafs-soft"));
        rows.append(&r);
        for t in s.signed_out() {
            rows.append(&separator());
            let r = padded();
            r.set_margin_start(44);
            let said = t.health.as_ref();
            let v = lines(&t.taf.name, said.map_or("", |h| h.line.as_str()), "tafs-no");
            v.set_tooltip_text(said.and_then(|h| h.why.as_deref()));
            r.append(&v);
            let b = outline(&l("connect.sign_in_again"));
            b.set_hexpand(false);
            b.set_valign(gtk::Align::Center);
            b.set_widget_name("connect.site.sign-in");
            let (w, refused) = (w.clone(), refused.clone());
            b.connect_clicked(move |_| {
                crate::approval::cant_here(&w, &refused, "connect.apps.title")
            });
            r.append(&b);
            rows.append(&r);
        }
    }
    page.append(&rows);
    page.append(&refused);
    page
}
