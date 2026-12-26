//! What waits for the owner at a taf's doors, on its Activity (`TafKnocksPanel`,
//! `TafPresentationViews.swift`): strangers' knocks (Do it, Pair them, Ignore), then a paired
//! sender's message kept from its knock, apart and calmly. Each knock is `KnockCard`
//! (`DoorsView.swift`), on the Activity and on the doors' own screen (`doors.rs`), and Do it opens
//! `DoItSheet`. The doors are read as the session when the Activity opens (`GET /v1/tafs/{id}/doors`),
//! tried again quietly after 1 s and 3 s (`DoorsModel`, `doors.rs`); an answer is
//! `POST /v1/tafs/{id}/doors/knocks/{knock}`, unsigned. The lines are `tafs-core/src/doors.rs`.
//! Above the knocks, a door's mail threads, one case each (`tafs-core/src/door_cases.rs`), and one
//! thread open in the panel's place.

use std::rc::Rc;

use adw::prelude::*;
use tafs_core::door_cases::{self, CaseRow, CaseView};
use tafs_core::doors::{self, Knock};
use tafs_core::words::WordBook;

pub use crate::doors::DoorsSource;
use crate::doors::{CaseComing, DoorsModel};
use crate::widgets::{eyebrow, outline, panel, primary, text, written};

/// `KnockCard`: who wrote, what, and the owner's three answers; or the door's line about its
/// day's messages, with OK. `taf` names it in Do it; `compact` keeps a message to three lines
/// (eight otherwise).
pub(crate) fn knock_card(
    model: &DoorsModel,
    taf: Option<&str>,
    knock: &Knock,
    busy: bool,
    compact: bool,
    parent: &impl IsA<gtk::Widget>,
) -> gtk::Box {
    let w = &model.w;
    let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
    card.add_css_class("tafs-knock");
    if knock.paired {
        card.add_css_class("paired");
    }
    let Ok(lines) = doors::knock_lines(w, knock) else {
        return card;
    };
    let parent: gtk::Widget = parent.clone().upcast();
    card.append(&text(
        &lines.head,
        10,
        600,
        &[
            "tafs-mono",
            if knock.paired {
                "tafs-soft"
            } else {
                "tafs-amber-text"
            },
        ],
    ));
    if let Some(line) = &lines.paired_line {
        card.append(&text(line, 12, 400, &["tafs-dim"]));
    }
    if let Ok(Some(rest)) = doors::rest_line(w, knock) {
        card.append(&text(&rest, 14, 400, &["tafs-ink"]));
        let ok = outline(&w.line("common.ok").unwrap_or_default());
        ok.set_sensitive(!busy);
        let (m, knock) = (model.clone(), knock.clone());
        ok.connect_clicked(move |_| m.answer(&knock, "ignore", None, Rc::new(|| {})));
        card.append(&ok);
        return card;
    }
    card.append(&text(&lines.wrote, 14, 600, &["tafs-ink"]));
    let body = written(&lines.text, 14, 400, &["tafs-soft"]);
    body.set_selectable(true);
    body.set_lines(if compact { 3 } else { 8 });
    body.set_ellipsize(gtk::pango::EllipsizeMode::End);
    card.append(&body);
    if let Some(a) = &lines.attachments {
        card.append(&text(a, 12, 400, &["tafs-dim"]));
    }
    if let Some(note) = &lines.proof_note {
        card.append(&text(note, 12, 400, &["tafs-dim"]));
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    if let Some(label) = &lines.do_it {
        let b = gtk::Button::with_label(label);
        b.add_css_class("tafs-knock-do");
        b.set_sensitive(!busy);
        let (m, taf, knock, parent) = (
            model.clone(),
            taf.map(str::to_string),
            knock.clone(),
            parent.clone(),
        );
        b.connect_clicked(move |_| {
            let Ok(lines) = doors::do_it_lines(&m.w, &knock, taf.as_deref()) else {
                return;
            };
            let (model, knock) = (m.clone(), knock.clone());
            let send: Send = Rc::new(move |say, done| model.answer(&knock, "do", Some(say), done));
            do_it_sheet(&m, lines, send, &parent);
        });
        row.append(&b);
    }
    if let Some(label) = &lines.pair {
        let b = gtk::Button::with_label(label);
        b.add_css_class("tafs-knock-pair");
        b.set_sensitive(!busy);
        let (m, knock) = (model.clone(), knock.clone());
        b.connect_clicked(move |_| m.answer(&knock, "pair", None, Rc::new(|| {})));
        row.append(&b);
    }
    let ignore = gtk::Button::with_label(&lines.ignore);
    ignore.add_css_class("tafs-knock-ignore");
    ignore.set_sensitive(!busy);
    {
        let (m, knock) = (model.clone(), knock.clone());
        ignore.connect_clicked(move |_| m.answer(&knock, "ignore", None, Rc::new(|| {})));
    }
    row.append(&ignore);
    card.append(&row);
    card
}

/// What Do it's sheet sends: the owner's words, and what to do once tafs cloud has answered.
type Send = Rc<dyn Fn(String, Rc<dyn Fn()>)>;

/// `DoItSheet`: what the owner tells the taf to do about a message (a knock, or a mail thread's);
/// their words are the instruction.
fn do_it_sheet(k: &DoorsModel, lines: doors::DoItLines, send_words: Send, parent: &gtk::Widget) {
    // `onAppear`: no error from before.
    k.state.borrow_mut().error = None;
    k.changed();
    let column = gtk::Box::new(gtk::Orientation::Vertical, 14);
    column.set_margin_start(20);
    column.set_margin_end(20);
    column.set_margin_top(8);
    column.set_margin_bottom(20);
    column.append(&text(&lines.title, 22, 700, &["tafs-ink"]));
    column.append(&text(&lines.intro, 14, 400, &["tafs-soft"]));
    let say = gtk::TextView::new();
    say.set_wrap_mode(gtk::WrapMode::WordChar);
    say.buffer().set_text(&lines.default_say);
    say.add_css_class("tafs-do-it-field");
    say.set_size_request(-1, 110);
    say.update_property(&[gtk::accessible::Property::Label(&lines.placeholder)]);
    column.append(&say);
    let why = text("", 14, 400, &["tafs-no"]);
    why.set_visible(false);
    column.append(&why);
    let send = primary(&lines.send);
    column.append(&send);
    let cancel = gtk::Button::with_label(&lines.cancel);
    cancel.add_css_class("flat");
    column.append(&cancel);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&column));
    crate::widgets::ground(&toolbar);
    let dialog = adw::Dialog::new();
    dialog.set_child(Some(&toolbar));
    dialog.set_content_width(480);

    // Send is there while the words aren't empty and nothing is on its way.
    let words_of = |say: &gtk::TextView| {
        let b = say.buffer();
        b.text(&b.start_iter(), &b.end_iter(), false)
            .trim()
            .to_string()
    };
    let refresh: Rc<dyn Fn()> = {
        let (send, say, state, lines) = (send.clone(), say.clone(), k.state.clone(), lines.clone());
        Rc::new(move || {
            let busy = state.borrow().busy;
            send.set_label(if busy { &lines.sending } else { &lines.send });
            send.set_sensitive(!busy && !words_of(&say).is_empty());
        })
    };
    refresh();
    {
        let refresh = refresh.clone();
        say.buffer().connect_changed(move |_| refresh());
    }
    {
        let (k, send_words, say, dialog, why, refresh) = (
            k.clone(),
            send_words.clone(),
            say.clone(),
            dialog.clone(),
            why.clone(),
            refresh.clone(),
        );
        send.connect_clicked(move |_| {
            let (state, dialog, why, again) = (
                k.state.clone(),
                dialog.clone(),
                why.clone(),
                refresh.clone(),
            );
            // Why it wasn't sent, here where the owner is, not on the panel behind the sheet.
            let done: Rc<dyn Fn()> = Rc::new(move || {
                again();
                match state.borrow().error.clone() {
                    None => {
                        dialog.close();
                    }
                    Some(e) => {
                        why.set_label(&e);
                        why.set_visible(true);
                    }
                }
            });
            send_words(words_of(&say), done);
            refresh();
        });
    }
    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| {
            dialog.close();
        });
    }
    dialog.present(Some(parent));
}

/// One of the taf's mail threads on Activity (`CaseRowCard`): who wrote and the subject, as tafs
/// cloud sends them; one waiting on the owner has the amber edge every "needs you" has. A click
/// opens the thread.
fn case_row(model: &DoorsModel, row: &CaseRow, busy: bool) -> gtk::Button {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
    card.add_css_class("tafs-knock");
    if !row.waits_on_you() {
        card.add_css_class("paired");
    }
    let who = written(&row.who(), 14, 600, &["tafs-ink"]);
    who.set_lines(1);
    who.set_ellipsize(gtk::pango::EllipsizeMode::End);
    card.append(&who);
    if let Some(subject) = row.subject.as_deref().filter(|s| !s.trim().is_empty()) {
        let l = written(subject, 13, 400, &["tafs-soft"]);
        l.set_lines(1);
        l.set_ellipsize(gtk::pango::EllipsizeMode::End);
        card.append(&l);
    }
    let b = gtk::Button::builder()
        .child(&card)
        .css_classes(["flat", "tafs-case-row"])
        .build();
    b.set_sensitive(!busy);
    let (m, id) = (model.clone(), row.id.clone());
    b.connect_clicked(move |_| m.open_case(&id));
    b
}

/// One case's thread (`CaseThread`), as tafs cloud serves it: each message as mail, then the taf's
/// proposal (its reason, labelled as the taf's, and the draft that would go), then the buttons
/// tafs cloud offers now that this computer can take, and no others. Send and Reply myself need a
/// signature, which this computer can't make: in their place the thread says they're done on
/// another device.
/// Above a thread's messages while earlier ones remain: a quiet "Loading…" line while they're
/// read, else an edge that reads them once the person scrolls the page so it shows. Only a scroll
/// reads them, never the thread being drawn, so a thread opens on its newest 20.
fn earlier_edge(model: &DoorsModel, reading: bool) -> gtk::Widget {
    if reading {
        let l = text(
            &model.w.line("common.loading").unwrap_or_default(),
            13,
            400,
            &["tafs-dim"],
        );
        l.set_widget_name("case.earlier.loading");
        return l.upcast();
    }
    let edge = gtk::Box::new(gtk::Orientation::Vertical, 0);
    edge.set_widget_name("case.earlier.edge");
    edge.set_size_request(-1, 1);
    let m = model.clone();
    edge.connect_map(move |edge| {
        let Some(scroller) = edge
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|s| s.downcast::<gtk::ScrolledWindow>().ok())
        else {
            return;
        };
        let (m, seen) = (m.clone(), edge.downgrade());
        let watching = scroller.vadjustment().connect_value_changed(move |_| {
            let Some(edge) = seen.upgrade() else { return };
            let Some(scroller) = edge
                .ancestor(gtk::ScrolledWindow::static_type())
                .and_then(|s| s.downcast::<gtk::ScrolledWindow>().ok())
            else {
                return;
            };
            let top = gtk::graphene::Point::new(0.0, 0.0);
            if let Some(p) = edge.compute_point(&scroller, &top) {
                if p.y() >= 0.0 && (p.y() as f64) < scroller.height() as f64 {
                    m.earlier();
                }
            }
        });
        let adjustment = scroller.vadjustment();
        let once = std::cell::Cell::new(Some(watching));
        edge.connect_unmap(move |_| {
            if let Some(w) = once.take() {
                adjustment.disconnect(w);
            }
        });
    });
    edge.upcast()
}

/// Back from a case to the list.
fn case_back(model: &DoorsModel) -> gtk::Button {
    let back = gtk::Button::with_label(&model.w.line("common.back").unwrap_or_default());
    back.add_css_class("tafs-knock-ignore");
    back.set_halign(gtk::Align::Start);
    let m = model.clone();
    back.connect_clicked(move |_| m.close_case());
    back
}

/// A case that isn't open yet: that it's being read, or why it couldn't be, with Try again.
fn case_coming(model: &DoorsModel, coming: &CaseComing) -> gtk::Box {
    let l = |key: &str| model.w.line(key).unwrap_or_default();
    let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
    column.append(&case_back(model));
    let Some(why) = &coming.why else {
        column.append(&text(&l("common.loading"), 14, 400, &["tafs-dim"]));
        return column;
    };
    let not_read = l("door.not_read");
    let why = if why.trim().is_empty() {
        &not_read
    } else {
        why
    };
    column.append(&text(why, 13, 400, &["tafs-no"]));
    let again = outline(&l("common.try_again"));
    again.set_halign(gtk::Align::Start);
    let (m, case) = (model.clone(), coming.case.clone());
    again.connect_clicked(move |_| m.open_case(&case));
    column.append(&again);
    column
}

/// The Activity's two places, `list` or the case that's open: "only it, with Back to the list", as on the iPad. Each has its own
/// scroll, so a case opens at its top and Back finds the list where it was. Whatever the list still reads stays behind the case.
pub fn case_place(
    w: Rc<WordBook>,
    id: String,
    taf: Option<String>,
    source: DoorsSource,
    open_connect: Option<Rc<dyn Fn()>>,
    list: &impl IsA<gtk::Widget>,
) -> gtk::Stack {
    let places = gtk::Stack::new();
    places.set_vexpand(true);
    places.add_named(list, Some("list"));
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    let one = gtk::Box::new(gtk::Orientation::Vertical, 0);
    one.set_margin_top(4);
    one.set_margin_bottom(12);
    scroller.set_child(Some(&one));
    places.add_named(&scroller, Some("case"));
    let model = crate::doors::shared(w, id, source);
    let draw: Rc<dyn Fn()> = {
        let (m, places, one) = (model.clone(), places.downgrade(), one.downgrade());
        Rc::new(move || {
            let (Some(places), Some(one)) = (places.upgrade(), one.upgrade()) else {
                return;
            };
            while let Some(c) = one.first_child() {
                one.remove(&c);
            }
            let s = m.state.borrow();
            if let Some(open) = &s.open_case {
                let p = panel(open.status == "waiting_on_you");
                p.append(&case_thread(
                    &m,
                    taf.as_deref(),
                    open,
                    s.busy,
                    s.error.as_deref(),
                    &one,
                    open_connect.clone(),
                ));
                one.append(&p);
            } else {
                // The next thread opens at its top. Never moved under an open one: a scroll there reads its earlier messages.
                scroller.vadjustment().set_value(0.0);
                if let Some(coming) = &s.case_coming {
                    let p = panel(false);
                    p.append(&case_coming(&m, coming));
                    one.append(&p);
                }
            }
            places.set_visible_child_name(if one.first_child().is_some() {
                "case"
            } else {
                "list"
            });
        })
    };
    draw();
    let listening = model.listen(draw);
    places.connect_destroy(move |_| model.unlisten(listening));
    places
}

fn case_thread(
    model: &DoorsModel,
    taf: Option<&str>,
    view: &CaseView,
    busy: bool,
    error: Option<&str>,
    parent: &impl IsA<gtk::Widget>,
    open_connect: Option<Rc<dyn Fn()>>,
) -> gtk::Box {
    let w = &model.w;
    let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
    column.add_css_class("tafs-case-thread");
    column.append(&case_back(model));
    // Its handle ("Case 12"), tafs cloud's, above who wrote.
    if let Some(handle) = view.handle.as_deref().filter(|h| !h.trim().is_empty()) {
        column.append(&text(handle, 12, 600, &["tafs-dim"]));
    }
    column.append(&written(&view.who(), 16, 700, &["tafs-ink"]));
    if let Some(subject) = view.subject.as_deref().filter(|s| !s.trim().is_empty()) {
        column.append(&written(subject, 14, 400, &["tafs-soft"]));
    }
    // A long thread: its newest 20; the 20 before are read as the person scrolls up to its top,
    // with one quiet "Loading…" line, and so on until it's whole.
    if view.older.is_some() {
        let reading = model.state.borrow().earlier_reading;
        column.append(&earlier_edge(model, reading));
    }
    for m in &view.messages {
        let card = panel(false);
        card.add_css_class(if m.incoming() {
            "tafs-case-in"
        } else {
            "tafs-case-out"
        });
        let who = written(
            &m.who(),
            13,
            600,
            &[if m.incoming() {
                "tafs-ink"
            } else {
                "tafs-soft"
            }],
        );
        who.set_lines(1);
        who.set_ellipsize(gtk::pango::EllipsizeMode::End);
        card.append(&who);
        // Plain text, as kept: nothing in it is a link.
        if let Some(body) = m.text.as_deref().filter(|t| !t.trim().is_empty()) {
            let l = written(body, 14, 400, &["tafs-ink"]);
            l.set_selectable(true);
            card.append(&l);
        }
        for name in &m.attachment_names {
            let l = written(name, 12, 400, &["tafs-dim"]);
            l.set_lines(1);
            l.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            card.append(&l);
        }
        // How many it had, never opened, as a knock says it.
        if m.attachments > 0 {
            if let Ok(line) = w.count("door.knock.attachments", m.attachments, &[]) {
                card.append(&text(&line, 12, 400, &["tafs-dim"]));
            }
        }
        column.append(&card);
    }
    // The taf's own one-line reason: its words, under its label, never the app's voice.
    if let Some(reason) = door_cases::reason_shown(view.proposal.as_ref()) {
        let card = panel(false);
        card.add_css_class("tafs-case-reason");
        card.append(&text(&reason.label, 12, 600, &["tafs-soft"]));
        card.append(&text(&reason.text, 14, 400, &["tafs-ink"]));
        column.append(&card);
    }
    // Why tafs cloud held the reply, in its words, before the text and Send: one click would send
    // what they name.
    for concern in door_cases::concerns_shown(w, view.proposal.as_ref()) {
        let l = text(&concern, 13, 600, &["tafs-amber-text"]);
        l.add_css_class("tafs-case-concern");
        column.append(&l);
    }
    if let Some(draft) = view.proposal.as_ref().and_then(|p| p.draft.as_ref()) {
        let card = panel(true);
        card.add_css_class("tafs-case-draft");
        if !draft.subject.trim().is_empty() {
            card.append(&written(&draft.subject, 13, 500, &["tafs-soft"]));
        }
        let l = written(&draft.text, 14, 400, &["tafs-ink"]);
        l.set_selectable(true);
        card.append(&l);
        column.append(&card);
    }
    if let Some(e) = error {
        column.append(&text(e, 13, 400, &["tafs-no"]));
    }
    let drawn = door_cases::drawn(
        &view.actions,
        tafs_core::approval::THIS_COMPUTER.is_ready(),
        open_connect.is_some(),
    );
    if drawn.signs_elsewhere {
        column.append(&text(
            &w.line("approval.device_can_not_approve_approve")
                .unwrap_or_default(),
            13,
            400,
            &["tafs-dim"],
        ));
    }
    let parent: gtk::Widget = parent.clone().upcast();
    for action in drawn.buttons {
        let b = outline(&action.label);
        b.add_css_class(&format!("tafs-case-{}", action.id));
        b.set_sensitive(!busy);
        let (m, case, who, taf, parent, open_connect) = (
            model.clone(),
            view.id.clone(),
            view.who(),
            taf.map(str::to_string),
            parent.clone(),
            open_connect.clone(),
        );
        b.connect_clicked(move |_| {
            if action.id == "connect_app" {
                // Opens Connect apps; never posted.
                if let Some(open) = &open_connect {
                    open();
                }
            } else if action.id == "do_it" {
                let Ok(lines) = doors::do_it_lines_for(&m.w, &who, taf.as_deref()) else {
                    return;
                };
                let (model, case, action) = (m.clone(), case.clone(), action.clone());
                let send: Send =
                    Rc::new(move |say, done| model.act_on_case(&case, &action, Some(say), done));
                do_it_sheet(&m, lines, send, &parent);
            } else {
                m.act_on_case(&case, &action, None, Rc::new(|| {}));
            }
        });
        column.append(&b);
    }
    column
}

/// The panel for the taf `id` (tafs cloud's), `taf` its name for Do it; nothing until its doors
/// are read, and nothing when no message waits.
pub fn panel_for(
    w: Rc<WordBook>,
    id: String,
    taf: Option<String>,
    source: DoorsSource,
) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 14);
    if matches!(source, DoorsSource::None) {
        return root;
    }
    let model = crate::doors::shared(w, id, source);
    let draw: Rc<dyn Fn()> = {
        let (m, root) = (model.clone(), root.downgrade());
        Rc::new(move || {
            let Some(root) = root.upgrade() else { return };
            while let Some(c) = root.first_child() {
                root.remove(&c);
            }
            let s = m.state.borrow();
            let Some(d) = &s.doors else {
                return;
            };
            // Activity's record sections list the cases and the unknown senders: nothing twice.
            if s.record_served {
                root.set_visible(false);
                return;
            }
            // The door's mail threads first, as tafs cloud lists them (waiting on the owner first).
            // tafs cloud marks a knock a case covers with that case, and one on a thread drawn
            // here is left out of the knocks below, so nothing shows twice.
            if !s.cases.is_empty() {
                let p = panel(s.cases.iter().any(|c| c.waits_on_you()));
                for row in &s.cases {
                    p.append(&case_row(&m, row, s.busy));
                }
                root.append(&p);
            }
            // The cases couldn't be read: the last list stays, and it says so, even with none
            // before, since a knock its threads cover is left out of the knocks.
            let not_read = m.w.line("door.not_read").unwrap_or_default();
            if s.cases_not_read && s.error.as_deref() != Some(not_read.as_str()) {
                root.append(&text(&not_read, 13, 400, &["tafs-no"]));
            }
            let (waiting, paired) = doors::panel(&d.beside(s.cases.iter().map(|c| c.id.as_str())));
            if !waiting.is_empty() {
                let p = panel(false);
                p.add_css_class("knocks-edge");
                p.append(&eyebrow(
                    &m.w.line("door.knocks_waiting").unwrap_or_default(),
                    true,
                ));
                for knock in &waiting {
                    p.append(&knock_card(&m, taf.as_deref(), knock, s.busy, true, &root));
                }
                root.append(&p);
            }
            if !paired.is_empty() {
                let p = panel(false);
                p.append(&eyebrow(
                    &m.w.line("door.paired").unwrap_or_default(),
                    false,
                ));
                for knock in &paired {
                    p.append(&knock_card(&m, taf.as_deref(), knock, s.busy, true, &root));
                }
                root.append(&p);
            }
            if !waiting.is_empty() || !paired.is_empty() || !s.cases.is_empty() {
                if let Some(e) = &s.error {
                    root.append(&text(e, 13, 400, &["tafs-no"]));
                }
            }
            root.set_visible(root.first_child().is_some());
        })
    };
    let listening = model.listen(draw);
    {
        let model = model.clone();
        root.connect_destroy(move |_| model.unlisten(listening));
    }
    root.set_visible(false);
    model.load();
    root
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: a case opened under a long list, where a press seems to do nothing; or a list that shows again beside it when a late
    /// read ends.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn an_opened_case_takes_the_lists_place() {
        let w = Rc::new(WordBook::load(&WordBook::default_root(), "en").unwrap());
        let source = DoorsSource::File("no-such-file".into());
        let list = gtk::ScrolledWindow::new();
        let places = case_place(
            w.clone(),
            "taf_places".into(),
            None,
            source.clone(),
            None,
            &list,
        );
        let model = crate::doors::shared(w.clone(), "taf_places".into(), source);
        let shown = |name: &str| assert_eq!(places.visible_child_name().as_deref(), Some(name));
        let says = |words: &str| {
            fn find(at: &gtk::Widget, words: &str) -> bool {
                let own = at.downcast_ref::<gtk::Label>().map(|l| l.text());
                let mut c = at.first_child();
                while let Some(w) = c {
                    if find(&w, words) {
                        return true;
                    }
                    c = w.next_sibling();
                }
                own.is_some_and(|t| t == words)
            }
            find(&places.visible_child().unwrap(), words)
        };
        shown("list");
        let coming = |why: Option<&str>| {
            model.state.borrow_mut().case_coming = Some(CaseComing {
                case: "c1".into(),
                why: why.map(str::to_string),
            });
            model.changed();
        };
        // From the press on.
        coming(None);
        shown("case");
        assert!(says(&w.line("common.loading").unwrap()));
        coming(Some(""));
        shown("case");
        assert!(says(&w.line("door.not_read").unwrap()));
        assert!(says(&w.line("common.try_again").unwrap()));
        assert!(!says(&w.line("common.loading").unwrap()));
        {
            let mut s = model.state.borrow_mut();
            s.case_coming = None;
            s.open_case = door_cases::read_case(
                br#"{"id":"c1","door":"d1","from":"ana@example.com","status":"waiting_on_you","subject":"Two chairs","messages":[]}"#,
            );
            assert!(s.open_case.is_some());
        }
        model.changed();
        shown("case");
        assert!(says("Two chairs") && says(&w.line("common.back").unwrap()));
        // What the list reads late leaves the case where it is.
        model.state.borrow_mut().record_served = true;
        model.changed();
        shown("case");
        model.close_case();
        shown("list");
    }
}
