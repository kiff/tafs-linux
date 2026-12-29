//! An app's own page in Connect apps as it's drawn (`design/connect-apps-mockup`, `desktop-1`, 28 December): the taf heads each connection
//! and its account stands under it, those that need their person first, each with its own Sign in again and Remove access; what nobody
//! finished at the end; who keeps the sign-ins, once. What it says and its order are tafs cloud's ([`tafs_core::connect_page`]), and
//! each press goes the way it always went (`connections.rs`).

use std::rc::Rc;

use adw::prelude::*;
use tafs_core::connect::App;
use tafs_core::connect_page::{Connection, Other, Unfinished};
use tafs_core::connections::Grant;

use crate::connect::{group, section_header, separator, Ctx};
use crate::widgets::{one_line, outline, text};

/// A row's button: as wide as its words, at the row's end.
fn button(words: &str, class: Option<&str>) -> gtk::Button {
    let b = outline(words);
    b.set_hexpand(false);
    b.set_valign(gtk::Align::Center);
    if let Some(class) = class {
        b.add_css_class(class);
    }
    b
}

/// "Working · since 2 Dec", in planque's words and the app's own date; "Signed out" alone where planque gave none and its person is needed.
pub(crate) fn stands(w: &tafs_core::words::WordBook, c: &Connection) -> String {
    let health = c.health.clone().or_else(|| {
        c.needs_you
            .then(|| w.line("connect.v2.signed_out").ok())
            .flatten()
    });
    // How long it has worked says nothing of one that's signed out: its words have their own day.
    stood(w, health, c.since.filter(|_| !c.needs_you))
}

/// Where it stands, and since when, in one line.
fn stood(
    w: &tafs_core::words::WordBook,
    health: Option<String>,
    since: Option<chrono::NaiveDate>,
) -> String {
    let since = since.and_then(|d| {
        let date = tafs_core::locale::short_date(w.language(), d);
        w.get("connect.v2.since", &[("date", &date)]).ok()
    });
    [health, since]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

fn row(first: &str, second: &str, tone: &str, buttons: &[gtk::Button]) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    r.set_margin_top(12);
    r.set_margin_bottom(12);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    if !first.is_empty() {
        v.append(&text(first, 15, 400, &["tafs-ink"]));
    }
    if !second.is_empty() {
        v.append(&text(second, 13, 400, &[tone]));
    }
    r.append(&v);
    for b in buttons {
        r.append(b);
    }
    r
}

/// A connection under its taf. Its buttons stand only for whoever manages the account's Cards, on a request that this computer read itself:
/// what's signed is what planque holds, and never a name in a list.
fn connection(ctx: &Rc<Ctx>, c: &Connection, slot: &gtk::Box) -> gtk::Box {
    let w = &ctx.w;
    let l = |k: &str| w.line(k).unwrap_or_default();
    let grant: Option<Grant> = ctx
        .grants
        .borrow()
        .iter()
        .find(|g| g.id == c.grant)
        .cloned();
    let mut buttons = vec![];
    if let Some(g) = grant.filter(|_| ctx.manages()) {
        if c.needs_you {
            let b = button(&l("connect.sign_in_again"), Some("tafs-ink-fill"));
            b.set_widget_name("connect.sign-in-again");
            let (ctx, g, slot) = (ctx.clone(), g.clone(), slot.clone());
            b.connect_clicked(move |b| crate::connections::sign_in_again(&ctx, &g, b, &slot));
            buttons.push(b);
        }
        // Leaving an app never needs a sign-in: it stands beside Sign in again too.
        let b = button(&l("connect.disconnect_button"), Some("tafs-no"));
        b.set_widget_name("connect.remove-access");
        let (ctx, slot) = (ctx.clone(), slot.clone());
        b.connect_clicked(move |b| crate::connections::remove(&ctx, &g, b, &slot));
        buttons.push(b);
    }
    let tone = if c.needs_you { "tafs-no" } else { "tafs-soft" };
    row(
        c.account.as_deref().unwrap_or_default(),
        &stands(w, c),
        tone,
        &buttons,
    )
}

/// What nobody finished: the taf it was for, where it stands, Go on and Remove.
fn unfinished(ctx: &Rc<Ctx>, u: &Unfinished, slot: &gtk::Box) -> gtk::Box {
    let w = &ctx.w;
    let l = |k: &str| w.line(k).unwrap_or_default();
    let grant: Option<Grant> = ctx
        .grants
        .borrow()
        .iter()
        .find(|g| g.id == u.grant)
        .cloned();
    let mut buttons = vec![];
    if let Some(g) = grant.filter(|_| ctx.manages()) {
        let on = button(&l("connect.v2.go_on"), None);
        on.set_widget_name("connect.go-on");
        {
            let (ctx, g, slot) = (ctx.clone(), g.clone(), slot.clone());
            on.connect_clicked(move |b| crate::connections::go_on(&ctx, &g, b, &slot));
        }
        let remove = button(&l("connect.v2.remove"), Some("tafs-no"));
        remove.set_widget_name("connect.remove-unfinished");
        let (ctx, slot) = (ctx.clone(), slot.clone());
        remove.connect_clicked(move |b| crate::connections::remove(&ctx, &g, b, &slot));
        buttons = vec![on, remove];
    }
    row(
        &w.get("connect.v2.unfinished_for", &[("taf", &u.taf.name)])
            .unwrap_or_default(),
        u.words.as_deref().unwrap_or_default(),
        "tafs-soft",
        &buttons,
    )
}

/// A connection that no taf keeps: who asked for it where that's known, where it stands, and Remove access.
fn other(ctx: &Rc<Ctx>, o: &Other, slot: &gtk::Box) -> gtk::Box {
    let w = &ctx.w;
    let grant = ctx
        .grants
        .borrow()
        .iter()
        .find(|g| g.id == o.grant)
        .cloned();
    let mut buttons = vec![];
    if let Some(g) = grant.filter(|_| ctx.manages()) {
        let words = w.line("connect.disconnect_button").unwrap_or_default();
        let b = button(&words, Some("tafs-no"));
        b.set_widget_name("connect.remove-other");
        let (ctx, slot) = (ctx.clone(), slot.clone());
        b.connect_clicked(move |b| crate::connections::remove(&ctx, &g, b, &slot));
        buttons.push(b);
    }
    row(
        o.used_by.as_deref().unwrap_or_default(),
        &stood(w, o.health.clone(), o.since),
        "tafs-soft",
        &buttons,
    )
}

/// The app's logo and name, and under it what its row says too: who needs its person, or who uses it.
fn title(ctx: &Rc<Ctx>, app: &App) -> gtk::Box {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    h.append(&crate::cloud_sites::app_mark(app, 48));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    v.append(&text(app.display_name(), 26, 700, &["tafs-ink"]));
    if let Ok(said) = tafs_core::connect::Row::new(&ctx.w, app, &[]) {
        let (line, needs) = said.under_name(app);
        let tone = if needs { "tafs-no" } else { "tafs-soft" };
        v.append(&text(&line, 14, 400, &[tone]));
    }
    h.append(&v);
    h
}

/// The page under its head; none where tafs cloud sent no connections, and then the app's page is this computer's own read, as before.
/// `another` starts one for another taf. What a press can't do here is said in `slot`, under the rows.
pub(crate) fn sections(
    ctx: &Rc<Ctx>,
    app: &App,
    slot: &gtk::Box,
    another: impl Fn(&gtk::Button) + 'static,
) -> Option<gtk::Box> {
    let w = &ctx.w;
    app.page.connections.as_ref()?;
    let held = app.page.without(&|g| ctx.is_over(g));
    let page = gtk::Box::new(gtk::Orientation::Vertical, 10);
    page.append(&title(ctx, app));
    for (taf, its) in held.by_taf() {
        let who = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        who.set_margin_top(8);
        let (initial, color) = ctx.face_of(&taf.id, &taf.name);
        who.append(&crate::widgets::taf_avatar(&initial, color, 26, None));
        who.append(&one_line(&taf.name, 16, 600, &["tafs-ink"]));
        page.append(&who);
        let rows = group();
        for (i, c) in its.iter().enumerate() {
            if i > 0 {
                rows.append(&separator());
            }
            rows.append(&connection(ctx, c, slot));
        }
        page.append(&rows);
    }
    if !held.unfinished.is_empty() {
        page.append(&section_header(
            &w.line("connect.v2.not_finished").unwrap_or_default(),
        ));
        let rows = group();
        for (i, u) in held.unfinished.iter().enumerate() {
            if i > 0 {
                rows.append(&separator());
            }
            rows.append(&unfinished(ctx, u, slot));
        }
        page.append(&rows);
    }
    for who in held.holders() {
        page.append(&text(who, 13, 400, &["tafs-soft"]));
    }
    if ctx.manages() {
        let b = button(
            &w.get(
                "connect.v2.connect_for_another",
                &[("app", app.display_name())],
            )
            .unwrap_or_default(),
            None,
        );
        b.set_halign(gtk::Align::Start);
        b.set_widget_name("connect.another-taf");
        b.connect_clicked(another);
        page.append(&b);
    }
    if !held.others.is_empty() {
        page.append(&section_header(
            &w.line("connect.other_connections").unwrap_or_default(),
        ));
        let rows = group();
        for (i, o) in held.others.iter().enumerate() {
            if i > 0 {
                rows.append(&separator());
            }
            rows.append(&other(ctx, o, slot));
        }
        page.append(&rows);
    }
    Some(page)
}

#[cfg(test)]
mod tests {
    use super::stands;
    use serde_json::json;
    use tafs_core::connect_page::AppPage;
    use tafs_core::words::WordBook;

    /// Attack: "Signed out on 27 Dec · since 2 Dec", as if it had been out since then; or a row that says nothing where planque was silent.
    #[test]
    fn a_connection_says_where_it_stands_once() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let line = |more: serde_json::Value| {
            let mut c =
                json!({"grant": "g", "taf": {"id": "t", "name": "Inbox"}, "since": "2026-12-02"});
            c.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            let p = AppPage::read(&json!({"connections": [c]}));
            stands(&w, &p.connections.unwrap()[0])
        };
        assert_eq!(
            line(json!({"health": {"words": "Working"}})),
            "Working · since Dec 2"
        );
        assert_eq!(
            line(json!({"needs_you": true, "health": {"words": "Signed out on 27 Dec"}})),
            "Signed out on 27 Dec"
        );
        assert_eq!(line(json!({"needs_you": true})), "Signed out");
        assert_eq!(line(json!({"since": null})), "");
    }

    /// Attack: somebody who may not manage the account is offered Remove access, or a row's name alone is enough to end a connection.
    #[test]
    fn a_button_stands_only_on_a_request_this_computer_read() {
        let this = include_str!("app_by_taf.rs");
        let this = &this[..this.find("mod tests").unwrap()];
        assert_eq!(this.matches("grant.filter(|_| ctx.manages())").count(), 3);
        assert_eq!(this.matches("crate::connections::remove(").count(), 3);
        assert!(!this.contains("Act::"));
    }
}
