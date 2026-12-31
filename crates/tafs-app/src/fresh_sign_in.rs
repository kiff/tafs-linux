//! Sign in again on a connection planque marks fresh (`reconnect: "fresh"`), handed to the phone, as the Mac's
//! `FreshSignInArea`: the grant read alone (`planque::Safe::Grant`), the other connections the new sign-in brings back by
//! their taf's name, then the phone asked, or Not now. Nothing is read before the press, nothing is asked before the person
//! has the list in front of them, and the grant is read again inside the ask (`ask_phone::fresh_box`): a list that changed
//! is shown again and nothing is asked. The phone reads the grant itself and signs over its own read; this computer never
//! sends the sign-in.

use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gio, glib};
use tafs_core::connections::Grant;
use tafs_core::fresh_moves::{self, Ready};
use tafs_core::session::KeptSession;

use crate::connect::{ConnectSource, Ctx};
use crate::widgets::text;

/// Empties the place under the row, the keyboard let go of first so the page stays where it is.
fn clear(under: &gtk::Box) {
    let _ = crate::widgets::let_go(under);
    while let Some(c) = under.first_child() {
        under.remove(&c);
    }
}

/// Whether Sign in again on `g` is a new sign-in handed to the phone here: planque marks it fresh, it's no key, and this
/// computer reads planque, signed in with KIFF, with a session that may ask its phone.
pub(crate) fn applies(ctx: &Ctx, g: &Grant) -> bool {
    g.reconnects_fresh()
        && !g.takes_key()
        && matches!(&ctx.source, ConnectSource::Cloud { kept, .. } if crate::ask_phone::offers(Some(&**kept)))
}

/// The grant read alone, signed by this device as the list's read is; none where it can't be read, or isn't that grant.
fn read_alone(kept: &KeptSession, languages: &[&'static str], id: &str) -> Option<Grant> {
    let device = crate::coach::this_device(kept, languages)?;
    let a = crate::kiff::planque_safe(
        kept,
        &device,
        languages,
        tafs_core::planque::Safe::Grant(id),
    )
    .ok()?;
    (200..300)
        .contains(&a.status)
        .then(|| Grant::read_one(&a.body, id))
        .flatten()
}

/// What may be asked for `id` as it reads now, on the session's own account.
fn ready_now(kept: &KeptSession, languages: &[&'static str], id: &str) -> Option<Ready> {
    let tenant = kept.tenant.as_deref().unwrap_or("");
    fresh_moves::ready(read_alone(kept, languages, id).as_ref(), tenant)
}

/// Sign in again pressed on `g`: read it alone, then draw what it brings back under the row.
pub(crate) fn start(ctx: &Rc<Ctx>, g: &Grant, under: &gtk::Box) {
    let ConnectSource::Cloud {
        kept, languages, ..
    } = &ctx.source
    else {
        return;
    };
    clear(under);
    under.append(
        &gtk::Spinner::builder()
            .spinning(true)
            .halign(gtk::Align::Start)
            .build(),
    );
    let (kept, languages, id) = ((**kept).clone(), languages.clone(), g.id.clone());
    let (ctx, under, grant) = (ctx.clone(), under.clone(), g.clone());
    glib::spawn_future_local(async move {
        let read = {
            let (kept, languages, id) = (kept.clone(), languages.clone(), id.clone());
            gio::spawn_blocking(move || ready_now(&kept, &languages, &id))
                .await
                .ok()
                .flatten()
        };
        draw(&ctx, &grant, read, &kept, &languages, &under);
    });
}

/// The list read for `g`, or that it couldn't be read, and the ask.
fn draw(
    ctx: &Rc<Ctx>,
    g: &Grant,
    ready: Option<Ready>,
    kept: &KeptSession,
    languages: &[&'static str],
    under: &gtk::Box,
) {
    let w = &ctx.w;
    let l = |k: &str| w.line(k).unwrap_or_default();
    clear(under);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    column.set_widget_name("connect.fresh-list");
    under.append(&column);
    let Some(ready) = ready else {
        // It couldn't be read whole, or isn't one that may be asked: said, nothing asked, and Sign in again reads again.
        let on_our_side = l("error.on_our_side");
        let why = w
            .get("connect.approve_not_read", &[("why", on_our_side.as_str())])
            .unwrap_or_default();
        column.append(&text(&why, 13, 400, &["tafs-no"]));
        let again = gtk::Button::with_label(&l("connect.sign_in_again"));
        again.add_css_class("tafs-link");
        again.set_halign(gtk::Align::Start);
        let (ctx, g, under) = (ctx.clone(), g.clone(), under.clone());
        again.connect_clicked(move |_| start(&ctx, &g, &under));
        column.append(&again);
        return;
    };
    column.append(&text(
        &l("connect.fresh_not_compared"),
        13,
        400,
        &["tafs-dim"],
    ));
    if !ready.others.is_empty() {
        column.append(&text(
            &l("connect.fresh_brings_back"),
            13,
            600,
            &["tafs-ink"],
        ));
        for m in &ready.others {
            let name = if m.taf.is_empty() {
                l("connect.fresh_no_taf")
            } else {
                m.taf.clone()
            };
            column.append(&text(&format!("· {name}"), 13, 400, &["tafs-ink"]));
        }
    }
    let ask = tafs_core::coach_lines::GrantAsk {
        grant: g.id.clone(),
        body: ready.body.clone(),
        fresh: true,
    };
    // Inside the ask: the grant read again, and asked only while it makes the very ask shown.
    let check: crate::ask_phone::FreshCheck = {
        let (kept, languages, id, body) = (
            kept.clone(),
            languages.to_vec(),
            g.id.clone(),
            ready.body.clone(),
        );
        Arc::new(move || ready_now(&kept, &languages, &id).is_some_and(|now| now.body == body))
    };
    let changed: Rc<dyn Fn()> = {
        let (ctx, g, under) = (ctx.clone(), g.clone(), under.clone());
        Rc::new(move || start(&ctx, &g, &under))
    };
    let decline: crate::ask_phone::Decline = {
        let (under, not_now) = (under.clone(), l("common.not_now"));
        Some(Rc::new(move || {
            let b = gtk::Button::with_label(&not_now);
            b.add_css_class("tafs-link");
            let under = under.clone();
            b.connect_clicked(move |_| clear(&under));
            b
        }))
    };
    column.append(&crate::ask_phone::fresh_box(
        w,
        ask,
        check,
        changed,
        decline,
        ctx.again(),
        languages.iter().map(|l| l.to_string()).collect(),
    ));
}

#[cfg(test)]
mod tests {
    /// Attack: Sign in again on a connection planque marks fresh sends the old approve beside the new sign-in, or the
    /// sign-in from this computer itself, or asks with no read inside the ask.
    #[test]
    fn a_fresh_connection_takes_the_fresh_ask_alone_read_again_inside_it() {
        let code = include_str!("fresh_sign_in.rs");
        let own = &code[..code.find("#[cfg(test)]").unwrap()];
        assert!(own.contains("fresh: true"));
        assert!(own.contains("Arc::new(move || ready_now(&kept, &languages, &id).is_some_and(|now| now.body == body))"));
        assert!(!own.contains("Act::SignInAgain"));
        assert!(!own.contains("grant_approve_path"));
        let connections = include_str!("connections.rs");
        // Each Sign in again goes to the fresh sign-in first, where it applies.
        assert_eq!(
            connections
                .matches("if crate::fresh_sign_in::applies(")
                .count(),
            2
        );
        let ask = include_str!("ask_phone.rs");
        let send = &ask[ask.find("(None, None, Some(grant)) => {").unwrap()..];
        let send = &send[..send.find("asks::ask_grant(").unwrap()];
        assert!(send.contains("if !check.as_ref().is_some_and(|c| c()) {"));
        assert!(send.contains("return Sent::NotAsked;"));
        assert!(send.contains("asks::grant_fresh_path(tenant, &grant.grant)"));
    }
}
