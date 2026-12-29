//! Needs you beside the sidebar (`NeedsYouView`): the tafs' steps, Coach's waits, "Did this
//! happen?" (`DidThisHappenCard`), and each held call's card (`HeldCallCard`), or "Nothing is
//! waiting." with its hint.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::{AdwDialogExt, AlertDialogExt};
use gtk::prelude::*;
use gtk::{gio, glib};
use tafs_core::held::remaining;
use tafs_core::needs_you::{Answers, CardLines, NeedsYouLines};
use tafs_core::session::KeptSession;
use tafs_core::sidebar::Mode;
use tafs_core::signin::is_kiff_link;
use tafs_core::words::WordBook;

use crate::widgets::{avatar, outline, panel, primary, text, written};

/// Where an answer that went goes back to: the chat that asked, by its taf.
pub(crate) type Back = Rc<dyn Fn(tafs_core::sidebar::Selection)>;

pub fn page(
    w: Rc<WordBook>,
    n: &NeedsYouLines,
    open: Rc<dyn Fn(tafs_core::sidebar::Selection)>,
    aside: Option<Rc<SetAsideSource>>,
    alerts: &crate::alerts::AlertsSource,
) -> gtk::Widget {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 14);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    // Back to the chat that asked only while Needs you is still what's shown: someone who moved on
    // during the round trip stays where they went.
    let back: Back = {
        let (shown, open) = (column.downgrade(), open.clone());
        Rc::new(move |to| {
            if shown.upgrade().is_some_and(|c| c.is_mapped()) {
                open(to)
            }
        })
    };
    let title = text(&n.title, 34, 700, &["tafs-ink"]);
    title.set_width_chars(16);
    column.append(&title);
    column.append(&said_lately());
    // While alerts are off here, for someone who answers the account's holds, the offer first,
    // as the iPad's `AlertsCard`.
    if alerts.offers() {
        if let Ok(o) = tafs_core::alerts::offer(&w) {
            column.append(&alerts_card(&o));
        }
    }
    // Each part with its name in tafs cloud's order, by kind: the steps the tafs handed the person, then Coach's chats waiting
    // on them, as the iPad has them where no order came.
    let mut parts: Vec<(&str, String, gtk::Widget)> = Vec::new();
    for step in &n.steps {
        let card = step_card(&w, step, false);
        parts.push(("your_steps", step.handoff.clone(), card.upcast()));
    }
    // "Set all aside" above them, then each chat: what's set aside goes once tafs cloud says so.
    let rows: Rc<RefCell<Vec<(String, gtk::Box)>>> = Rc::default();
    let clear = n.set_all_aside.as_ref().map(|clear| {
        let b = outline(&clear.button);
        b.add_css_class("tafs-amber-text");
        b.set_widget_name("needs-you.coach-waiting.set-all-aside");
        let (w, clear, aside, rows) = (w.clone(), clear.clone(), aside.clone(), rows.clone());
        b.connect_clicked(move |b| ask_set_all_aside(&w, &clear, aside.clone(), rows.clone(), b));
        tap_for_screenshot("set-all-aside", &b);
        b
    });
    for waiting in &n.coach {
        let card = coach_card(&w, waiting, n.opens_coach, aside.clone());
        rows.borrow_mut()
            .push((waiting.session.clone(), card.clone()));
        parts.push(("coach_waiting", waiting.session.clone(), card.upcast()));
    }
    // A saved sign-in a taf needs the person for, after Coach's chats.
    for need in &n.sign_ins {
        let card = sign_in_card(&w, need, aside.clone());
        parts.push((
            "sign_ins",
            need.place.clone().unwrap_or_default(),
            card.upcast(),
        ));
    }
    // An app that signed a taf out: its button opens that very connection.
    for out in &n.reconnects {
        let card = sign_in_again_card(out, open.clone());
        parts.push(("reconnects", out.id.clone(), card.upcast()));
    }
    // What a taf handed the person in planque's hosted browser: held sends, then "Your turn" steps.
    let hands = Rc::new((n.your_turns.clone(), n.held_sends.clone()));
    for send in &n.held_sends {
        let card = held_send_card(&w, send, &hands, aside.clone());
        parts.push(("held_sends", send.hand.clone(), card.upcast()));
    }
    for turn in &n.your_turns {
        let card = your_turn_card(&w, turn, &hands, aside.clone());
        parts.push(("your_turns", turn.hand.clone(), card.upcast()));
    }
    // A fill and click refused because it's closed on its Card, after the sign-ins, as the phones'.
    for refusal in &n.refusals {
        let card = refusal_card(&n.title, refusal);
        parts.push(("refusals", refusal.id.clone(), card.upcast()));
    }
    // A run waiting on its taf's question, after the refusals, as Android's `ReplyWaitingPanel`.
    for question in &n.questions {
        let card = question_card(&n.title, question, open.clone());
        parts.push(("replies_waiting", question.run.clone(), card.upcast()));
    }
    // Money calls KIFF can't prove: the person says on the phone whether they happened.
    for happened in &n.happened {
        let card = happened_card(happened);
        parts.push((tafs_core::needs_you::HAPPENED, String::new(), card.upcast()));
    }
    // A hold opened from its notification is brought into view (`requestedHold`): its card, or
    // its Card unit request.
    let mut by_id: Vec<(String, gtk::Widget)> = Vec::new();
    for ask in &n.card_units {
        let panel = card_unit_panel(&w, ask);
        by_id.push((ask.id.clone(), panel.clone().upcast()));
        parts.push(("card_unit_exceptions", ask.id.clone(), panel.upcast()));
    }
    if n.reading {
        column.append(&crate::widgets::reading());
    }
    if let Some((nothing, hint)) = &n.empty {
        // Board 6, nothing waiting (`Illustration.nothingWaiting`), above its words.
        column.append(&crate::illustrations::nothing_waiting());
        let p = panel(false);
        p.append(&text(nothing, 15, 600, &["tafs-ink"]));
        p.append(&text(hint, 14, 400, &["tafs-soft"]));
        column.append(&p);
    }
    // KIFF's held calls this app couldn't read: how many, above those it could, never silent.
    let mut unread = n.held_unread.as_ref().map(|unread| {
        let p = panel(true);
        p.set_widget_name("needs-you.held-unread");
        p.append(&text(unread, 14, 600, &["tafs-ink"]));
        p
    });
    if n.cards.is_empty() {
        if let Some(p) = unread.take() {
            parts.push(("", String::new(), p.upcast()));
        }
    }
    for card in &n.cards {
        let c = held_card(&w, card, Some(back.clone()));
        by_id.push((card.id.clone(), c.clone().upcast()));
        parts.push(("kiff_held", card.id.clone(), c.upcast()));
    }
    // A reply its taf wrote that waits for its person to send it.
    for reply in &n.replies {
        let row = reply_row(&w, reply, open.clone(), aside.clone());
        parts.push((
            "doors",
            reply.reply.run.clone().unwrap_or_default(),
            row.upcast(),
        ));
    }
    // As tafs cloud orders them, newest first (`placed`). What stands over a kind stands over its first.
    let mut over = [
        ("coach_waiting", clear.map(|b| b.upcast())),
        ("kiff_held", unread.map(|p| p.upcast::<gtk::Widget>())),
    ];
    let names: Vec<(&str, &str)> = parts.iter().map(|(l, id, _)| (*l, id.as_str())).collect();
    for i in tafs_core::needs_you::placed(&names, &n.order) {
        let (list, _, card) = &parts[i];
        if let Some(first) = over
            .iter_mut()
            .find(|(l, _)| l == list)
            .and_then(|(_, o)| o.take())
        {
            column.append(&first);
        }
        column.append(card);
    }
    // The reading column (`PageColumn::Reading`): at most 720, centred, 16 from each edge.
    column.set_valign(gtk::Align::Start);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_child(Some(&crate::widgets::page_column(
        &column,
        crate::widgets::PageColumn::Reading,
    )));
    scroller.set_vexpand(true);
    crate::widgets::ground(&scroller);
    if let Some(card) = REQUESTED
        .with(|r| r.borrow().clone())
        .and_then(|id| by_id.into_iter().find(|(i, _)| *i == id))
        .map(|(_, c)| c)
    {
        scroll_to(&scroller, &column, card);
    }
    scroller.upcast()
}

thread_local! {
    /// What ran out, as the last Home read had it, for a taf's chat, which shows its own where it was asked.
    static RAN_OUT: RefCell<(Vec<tafs_core::ran_out::RanOutLines>, Option<Rc<SetAsideSource>>)> = RefCell::default();
}

/// Home was read: what ran out now.
/// None where that part couldn't be read: what stood stands.
pub fn set_ran_out(
    rows: Option<Vec<tafs_core::ran_out::RanOutLines>>,
    source: Option<Rc<SetAsideSource>>,
) {
    RAN_OUT.with(|r| {
        let mut r = r.borrow_mut();
        if let Some(rows) = rows {
            r.0 = rows;
        }
        r.1 = source;
    });
}

/// One's card in its taf's chat, or none once it's over.
pub(crate) fn ran_out_in_chat(
    w: &Rc<WordBook>,
    id: &str,
    ended: Rc<dyn Fn(tafs_core::ran_out::Press)>,
) -> Option<gtk::Box> {
    let (row, source) = RAN_OUT.with(|r| {
        let r = r.borrow();
        let row = r.0.iter().find(|l| l.from.id == id).cloned()?;
        Some((row, r.1.clone()))
    })?;
    Some(ran_out_card(w, &row, ended, source))
}

/// One taf's, by its id at tafs cloud.
pub fn ran_out_of(taf: &str) -> Vec<tafs_core::ran_out::RanOutLines> {
    RAN_OUT.with(|r| {
        r.borrow()
            .0
            .iter()
            .filter(|l| l.from.taf == taf)
            .cloned()
            .collect()
    })
}

thread_local! {
    /// What was said after an answer, and when: its card may be gone by the time it's said.
    static SAID: RefCell<Vec<(std::time::Instant, String)>> = RefCell::default();
    /// The held calls whose answer KIFF took from this computer, and when (`tafs_core::held::still_held`).
    static ANSWERED: RefCell<std::collections::HashMap<String, std::time::Instant>> = RefCell::default();
    /// Where the page there is now says it.
    static SAID_AT: RefCell<glib::WeakRef<gtk::Box>> = RefCell::default();
    /// `--page needs-you-alerts`: drawn as a computer holding the session's device key, with
    /// alerts off here, for the screenshot. Nothing is kept: the switch itself isn't touched.
    pub static ALERTS_SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The offer of alerts (`AlertsCard`): "Know the moment a taf needs you", Account › Alerts' line,
/// and Turn on alerts, which turns on Account › Alerts' own switch here. Linux asks no one first
/// (a desktop's notifications need no permission), so the card goes at once.
fn alerts_card(o: &tafs_core::alerts::Offer) -> gtk::Box {
    let p = panel(false);
    p.set_widget_name("needs-you.alerts");
    p.append(&text(&o.title, 15, 600, &["tafs-ink"]));
    p.append(&text(&o.line, 14, 400, &["tafs-soft"]));
    let b = primary(&o.button);
    b.set_widget_name("needs-you.alerts.turn-on");
    let card = p.downgrade();
    b.connect_clicked(move |_| {
        if ALERTS_SHOWN.with(|s| s.get()) {
            // The screenshot's card: nothing is kept.
            return;
        }
        crate::store::set_alerts_on(true);
        if let Some(card) = card.upgrade() {
            if let Some(parent) = card.parent().and_downcast::<gtk::Box>() {
                parent.remove(&card);
            }
        }
    });
    p.append(&crate::ask_phone::answers(Some(b), None));
    p
}

thread_local! {
    /// `--page needs-you-key`: held calls drawn as a computer paired with a security key sees them,
    /// for the screenshot. Pressing still needs that session: nothing is signed without it.
    pub static KEY_SHOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

thread_local! {
    /// The hold whose notification was clicked (`requestedHold`), until a Needs you that lists it
    /// is on screen: its id as KIFF keeps it.
    static REQUESTED: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// A hold's notification clicked: Needs you brings it into view once it lists it.
pub fn request_hold(id: &str) {
    REQUESTED.with(|r| *r.borrow_mut() = Some(id.to_string()));
}

/// `card` at the top of `scroller`, once it's on screen; the request is then done. A page
/// replaced before then leaves it for the next.
fn scroll_to(scroller: &gtk::ScrolledWindow, column: &gtk::Box, card: gtk::Widget) {
    let (scroller, column) = (scroller.clone(), column.clone());
    glib::timeout_add_local(std::time::Duration::from_millis(100), move || {
        if !card.is_mapped() || scroller.vadjustment().upper() <= 0.0 {
            // Not drawn yet, or no longer: a replaced page is never mapped again.
            return if scroller.parent().is_some() {
                glib::ControlFlow::Continue
            } else {
                glib::ControlFlow::Break
            };
        }
        if let Some(bounds) = card.compute_bounds(&column) {
            scroller.vadjustment().set_value(f64::from(bounds.y()));
        }
        REQUESTED.with(|r| *r.borrow_mut() = None);
        glib::ControlFlow::Break
    });
}

/// `YourStepCard`: tafs cloud's title, the taf, what and why, the vendor's page when tafs cloud
/// vouched for its link (it opens in the browser, with where it really goes under it), and Done or
/// Skip it: the answer is signed by the device key, so their tap says this computer can't approve,
/// under them, and sends nothing.
/// `on_taf`: on the taf's own page, the card doesn't name it.
pub(crate) fn step_card(
    w: &Rc<WordBook>,
    step: &tafs_core::waits::YourStep,
    on_taf: bool,
) -> gtk::Box {
    let p = panel(true);
    p.set_spacing(10);
    if !step.title.is_empty() {
        p.append(&crate::widgets::eyebrow(&step.title, false));
    }
    if let Some((_, name)) = step.taf.as_ref().filter(|(_, n)| !on_taf && !n.is_empty()) {
        p.append(&text(name, 14, 600, &["tafs-ink"]));
    }
    p.append(&text(&step.what, 16, 600, &["tafs-ink"]));
    if !step.why.is_empty() {
        p.append(&text(&step.why, 14, 400, &["tafs-soft"]));
    }
    if let Some((url, host, words)) = step.open_link() {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
        let open = outline(&words);
        open.connect_clicked(move |b| {
            let launcher = gtk::UriLauncher::new(&url);
            let window = b.root().and_downcast::<gtk::Window>();
            launcher.launch(window.as_ref(), gtk::gio::Cancellable::NONE, |_| {});
        });
        v.append(&open);
        // Where it really goes: wrapped, never cut (its end is the part someone registered), and
        // one left-to-right run, so in Arabic the punycode in brackets stays after its letters.
        v.append(&text(
            &format!("\u{2066}{host}\u{2069}"),
            12,
            400,
            &["tafs-mono", "tafs-dim"],
        ));
        p.append(&v);
    }
    let slot = crate::approval::refusal_slot();
    let done = crate::widgets::primary(&step.done);
    let skip = outline(&step.skip);
    for b in [&done, &skip] {
        let (w, slot, handoff) = (w.clone(), slot.clone(), step.handoff.clone());
        b.connect_clicked(move |_| {
            crate::approval::refuse(
                &w,
                tafs_core::sidebar::Mode::Kiff,
                &tafs_core::signed::Act::AnswerStep {
                    handoff: handoff.clone(),
                },
                &slot,
                crate::approval::home(),
            )
        });
    }
    p.append(&crate::ask_phone::answers(Some(done), Some(skip)));
    p.append(&slot);
    p
}

/// Where Coach's waiting chats are set aside, signed in with KIFF: the session, and Home read
/// again once tafs cloud took it.
pub struct SetAsideSource {
    pub kept: KeptSession,
    pub languages: Vec<&'static str>,
    pub refresh: Rc<dyn Fn()>,
    /// tafs cloud ended the session: signed out, as every read does.
    pub signed_out: Rc<dyn Fn()>,
}

/// `setAsideCoach`: one waiting chat, or every one with none, set aside at tafs cloud. Nothing is
/// signed; this device's signed read of its connections goes with it when it has one. `done` has
/// the chats tafs cloud ended, or why not in its words; Home is read again once it took it.
fn set_aside(
    w: &Rc<WordBook>,
    source: &Rc<SetAsideSource>,
    session: Option<String>,
    done: impl FnOnce(Result<Vec<String>, String>) + 'static,
) {
    let (words, source) = ((**w).clone(), source.clone());
    let (kept, languages) = (source.kept.clone(), source.languages.clone());
    glib::spawn_future_local(async move {
        let sent = gio::spawn_blocking(move || -> Result<Vec<String>, Option<String>> {
            let proof = crate::coach::this_device(&kept, &languages)
                .and_then(|d| crate::coach::proof(&kept, &d));
            let path = tafs_core::waits::set_aside_path(session.as_deref());
            let a = crate::kiff::set_aside(&kept.token, &languages, &path, proof.as_deref())
                .map_err(|e| Some(e.words(&words).unwrap_or_default()))?;
            match a.status {
                401 => Err(None),
                200..=299 => tafs_core::waits::read_set_aside(&a.body)
                    .ok_or_else(|| tafs_core::signin::plain_words(&words, 200).ok()),
                _ => Err(Some(
                    tafs_core::signin::refusal(&a, Some(&words))
                        .words(&words)
                        .unwrap_or_default(),
                )),
            }
        })
        .await
        .unwrap_or(Err(Some(String::new())));
        match sent {
            Err(None) => (source.signed_out)(),
            Err(Some(why)) => done(Err(why)),
            Ok(ended) => {
                done(Ok(ended));
                (source.refresh)();
            }
        }
    });
}

/// "Set all aside"'s one ask (`SetAllAsideButton`): tafs cloud's title, its words, and its yes
/// (destructive) and no, else Cancel. Yes sets every listed chat aside.
fn ask_set_all_aside(
    w: &Rc<WordBook>,
    clear: &tafs_core::waits::CoachWaitingClear,
    aside: Option<Rc<SetAsideSource>>,
    rows: Rc<RefCell<Vec<(String, gtk::Box)>>>,
    button: &gtk::Button,
) {
    let ask = adw::AlertDialog::new(Some(&clear.title), None);
    if !clear.text.is_empty() {
        ask.set_body(&clear.text);
    }
    let no = if clear.no.is_empty() {
        w.line("common.cancel").unwrap_or_default()
    } else {
        clear.no.clone()
    };
    ask.add_response("no", &no);
    ask.add_response("yes", &clear.yes);
    ask.set_response_appearance("yes", adw::ResponseAppearance::Destructive);
    ask.set_default_response(Some("no"));
    ask.set_close_response("no");
    let (w, b) = (w.clone(), button.clone());
    ask.connect_response(None, move |_, answer| {
        // A screenshot's chats: nothing is sent.
        let (true, Some(source)) = (answer == "yes", aside.clone()) else {
            return;
        };
        b.set_sensitive(false);
        for (_, row) in rows.borrow().iter() {
            row.set_sensitive(false);
        }
        let (b, rows) = (b.clone(), rows.clone());
        set_aside(&w, &source, None, move |r| {
            b.set_sensitive(true);
            for (session, row) in rows.borrow().iter() {
                row.set_sensitive(true);
                if r.as_ref().is_ok_and(|ended| ended.contains(session)) {
                    row.set_visible(false);
                }
            }
            match r {
                Ok(_) => b.set_visible(false),
                Err(why) => b.set_tooltip_text(Some(&why)),
            }
        });
    });
    ask.present(Some(button));
}

/// `CoachWaitingCard`: tafs cloud's line with Coach's mark, then Open Coach, which opens Coach on
/// that chat, for someone who may use Coach; and Set aside, when tafs cloud sent its words, which
/// sets the chat aside at tafs cloud: the row goes once tafs cloud says so, or says why it stays.
fn coach_card(
    w: &Rc<WordBook>,
    waiting: &tafs_core::waits::CoachWaiting,
    opens_coach: bool,
    aside: Option<Rc<SetAsideSource>>,
) -> gtk::Box {
    let p = panel(true);
    p.set_widget_name(&format!("needs-you.coach-waiting.{}", waiting.session));
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let mark = crate::widgets::symbol("tafs-sparkle-symbolic", 15);
    mark.add_css_class("tafs-amber-text");
    line.append(&mark);
    let words = text(&waiting.line, 14, 600, &["tafs-ink"]);
    words.set_hexpand(true);
    line.append(&words);
    p.append(&line);
    // Its way in only for someone who may use Coach: else the line alone.
    if opens_coach {
        let open = crate::widgets::primary(&waiting.open);
        let session = waiting.session.clone();
        open.connect_clicked(move |_| crate::coach_start::finish(&session));
        p.append(&crate::ask_phone::answers(Some(open), None));
    }
    if !waiting.set_aside.is_empty() && !waiting.session.is_empty() {
        let why = text("", 13, 400, &["tafs-no"]);
        why.set_visible(false);
        let b = outline(&waiting.set_aside);
        b.add_css_class("tafs-soft");
        let (w, session, card, why2) = (w.clone(), waiting.session.clone(), p.clone(), why.clone());
        b.connect_clicked(move |b| {
            // A screenshot's chat: nothing is sent.
            let Some(source) = aside.clone() else {
                return;
            };
            b.set_sensitive(false);
            let (b, card, why, session2) = (b.clone(), card.clone(), why2.clone(), session.clone());
            set_aside(&w, &source, Some(session.clone()), move |r| {
                b.set_sensitive(true);
                match r {
                    Ok(ended) if ended.contains(&session2) => card.set_visible(false),
                    Ok(_) => {}
                    Err(words) => {
                        why.set_label(&words);
                        why.set_visible(!words.is_empty());
                    }
                }
            });
        });
        p.append(&crate::ask_phone::answers(Some(b), None));
        p.append(&why);
    }
    p
}

/// `RefusalPanel`: a taf's fill and click refused because it's closed on its Card, every word but
/// the eyebrow tafs cloud's, on the panel with an amber edge: Needs you in amber, the title (15
/// semibold), the line (14), and Add it to its Card, which opens Coach about the taf with tafs
/// cloud's message in its box, for the owner to read and send. Nothing is sent from the card: Coach
/// drafts the Card's change, and the owner signs it.
fn refusal_card(needs_you: &str, refusal: &tafs_core::refusals::Refusal) -> gtk::Box {
    let p = panel(false);
    p.add_css_class("amber-edge");
    p.set_widget_name(&format!("needs-you.refusal.{}", refusal.id));
    p.append(&crate::widgets::eyebrow(needs_you, true));
    p.append(&text(&refusal.words.title, 15, 600, &["tafs-ink"]));
    p.append(&text(&refusal.words.body, 14, 400, &["tafs-ink"]));
    let add = primary(&refusal.words.add);
    add.set_widget_name("needs-you.refusal.add");
    let (taf, name, say) = (
        refusal.ask_taf.clone(),
        refusal.taf_name.clone(),
        refusal.ask_message.clone(),
    );
    add.connect_clicked(move |_| match &name {
        Some(name) => crate::coach_start::improve(&taf, name, Some(&say)),
        // No name to give the conversation: a new one, with the message in its box.
        None => crate::coach_start::hand(&say),
    });
    p.append(&crate::ask_phone::answers(Some(add), None));
    p
}

/// `ReplyWaitingPanel`: a run of the person's own waiting on its taf's question, every word but the
/// eyebrow tafs cloud's, on the panel with an amber edge: Needs you in amber, tafs cloud's line (15
/// semibold), and its Open, which opens the taf on Chat, where the question is and a reply goes to
/// it. Nothing is sent from the card.
fn question_card(
    needs_you: &str,
    q: &tafs_core::replies_waiting::ReplyWaiting,
    open: Rc<dyn Fn(tafs_core::sidebar::Selection)>,
) -> gtk::Box {
    let p = panel(false);
    p.add_css_class("amber-edge");
    p.set_widget_name(&format!("needs-you.question.{}", q.run));
    p.append(&crate::widgets::eyebrow(needs_you, true));
    p.append(&text(&q.words.line, 15, 600, &["tafs-ink"]));
    let b = primary(&q.words.open);
    b.set_widget_name("needs-you.question.open");
    match q.key.clone() {
        Some(key) => {
            b.connect_clicked(move |_| open(tafs_core::sidebar::Selection::Taf(key.clone())));
        }
        None => b.set_sensitive(false),
    }
    p.append(&crate::ask_phone::answers(Some(b), None));
    p
}

/// A question that ran out: "Not answered in time", what it was with how much, the taf and its words for it, that nothing was done,
/// when it was asked and when it ran out, on a panel with no amber edge, since nothing waits. "Do it now" starts its taf again
/// and opens its chat; "Leave it" takes it away. Neither is an approval, and nothing is signed.
///
/// It stands in its taf's own chat, which doesn't name it. `ended`: it's over, by the press named.
fn ran_out_card(
    w: &Rc<WordBook>,
    r: &tafs_core::ran_out::RanOutLines,
    ended: Rc<dyn Fn(tafs_core::ran_out::Press)>,
    aside: Option<Rc<SetAsideSource>>,
) -> gtk::Box {
    use tafs_core::ran_out::Press;
    let p = panel(false);
    p.set_widget_name(&format!("needs-you.ran-out.{}", r.from.id));
    let label = crate::widgets::eyebrow(&r.label, false);
    label.add_css_class("tafs-amber-text");
    p.append(&label);
    p.append(&text(&r.title, 16, 600, &["tafs-ink"]));
    if let Some(about) = &r.about {
        p.append(&text(about, 14, 400, &["tafs-soft"]));
    }
    let nothing = gtk::Box::new(gtk::Orientation::Vertical, 0);
    nothing.add_css_class("tafs-outcome");
    nothing.append(&text(&r.nothing, 14, 400, &["tafs-ink"]));
    p.append(&nothing);
    p.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    p.append(&text(
        &format!("{} · {}", r.asked, r.ran_out),
        13,
        400,
        &["tafs-dim"],
    ));
    let row = crate::widgets::wrap_row(8);
    let now = primary(&r.do_it_now);
    now.set_widget_name("needs-you.ran-out.now");
    let leave = outline(&r.leave_it);
    leave.set_widget_name("needs-you.ran-out.leave");
    for b in [&now, &leave] {
        b.set_hexpand(false);
        crate::widgets::in_row(&row, b);
    }
    p.append(&row);
    let why = text("", 13, 400, &["tafs-no"]);
    why.set_visible(false);
    p.append(&why);
    for (b, press) in [(&now, Press::Now), (&leave, Press::Leave)] {
        let (w, row, why, aside) = (w.clone(), row.clone(), why.clone(), aside.clone());
        let (path, id, ended) = (r.from.path(press), r.from.id.clone(), ended.clone());
        b.connect_clicked(move |_| {
            // A screenshot's card: nothing is sent.
            let Some(source) = aside.clone() else {
                return;
            };
            // Both rest while one is on its way: a question ends once, by one of them.
            row.set_sensitive(false);
            why.set_visible(false);
            let (row, why, id, ended) = (row.clone(), why.clone(), id.clone(), ended.clone());
            put_off(&w, &source, path.clone(), move |r| match r {
                Ok(()) => {
                    RAN_OUT.with(|r| r.borrow_mut().0.retain(|l| l.from.id != id));
                    ended(press);
                }
                Err(words) => {
                    row.set_sensitive(true);
                    why.set_label(&words);
                    why.set_visible(!words.is_empty());
                }
            });
        });
    }
    p
}

/// The hands Home listed for this account, Not now and OK decline only one of these.
type Hands = Rc<(
    Vec<tafs_core::hands::YourTurn>,
    Vec<tafs_core::hands::HeldSend>,
)>;

/// A held send, or a send that couldn't be shown, as the held-send design draws it in Needs you,
/// every word tafs cloud's: the taf, the title, the line and until when it waits. Open shows
/// planque's view on the phone and the Mac: this computer has no web view to hold it, so it says
/// this computer can't, and where on the phone it's done, as Sign in again does. Not now, and
/// OK on a notice, are planque's decline of this one hand, signed by this computer (`decline`).
fn held_send_card(
    w: &Rc<WordBook>,
    send: &tafs_core::hands::HeldSend,
    hands: &Hands,
    aside: Option<Rc<SetAsideSource>>,
) -> gtk::Box {
    let words = &send.words;
    let id = if send.can_send() {
        "needs-you.held-send"
    } else {
        "needs-you.held-send-not-shown"
    };
    let buttons: Vec<(&str, &str)> = if send.can_send() {
        let not_now = words.not_now.as_deref().unwrap_or_default();
        let open = words.open.as_deref().unwrap_or_default();
        vec![(not_now, "not-now"), (open, "open")]
    } else {
        vec![(words.ok.as_deref().unwrap_or_default(), "ok")]
    };
    hand_card(
        w,
        id,
        (&send.grant, &send.hand, hands, aside),
        &send.taf_name,
        &words.title,
        &words.line,
        words.until.as_deref().unwrap_or_default(),
        &buttons,
    )
}

/// A "Your turn" step in planque's hosted browser: the taf, the title, the taf's ask quoted and
/// until when it waits, with Not now, declined from here, and Open, which this computer can't do
/// (`held_send_card`).
fn your_turn_card(
    w: &Rc<WordBook>,
    turn: &tafs_core::hands::YourTurn,
    hands: &Hands,
    aside: Option<Rc<SetAsideSource>>,
) -> gtk::Box {
    let words = &turn.words;
    hand_card(
        w,
        "needs-you.your-turn",
        (&turn.grant, &turn.hand, hands, aside),
        &turn.taf_name,
        &words.title,
        &words.ask,
        &words.until,
        &[(&words.not_now, "not-now"), (&words.open, "open")],
    )
}

#[allow(clippy::too_many_arguments)]
fn hand_card(
    w: &Rc<WordBook>,
    id: &str,
    (grant, hand, hands, aside): (&str, &str, &Hands, Option<Rc<SetAsideSource>>),
    taf: &str,
    title: &str,
    line: &str,
    until: &str,
    buttons: &[(&str, &str)],
) -> gtk::Box {
    let p = panel(false);
    p.add_css_class("amber-edge");
    p.set_widget_name(id);
    if !taf.is_empty() {
        p.append(&crate::widgets::eyebrow(taf, false));
    }
    p.append(&text(title, 15, 600, &["tafs-ink"]));
    if !line.is_empty() {
        p.append(&text(line, 14, 400, &["tafs-soft"]));
    }
    if !until.is_empty() {
        p.append(&text(until, 13, 400, &["tafs-dim"]));
    }
    let refused = gtk::Box::new(gtk::Orientation::Vertical, 8);
    refused.set_visible(false);
    let row = crate::widgets::wrap_row(10);
    for (label, name) in buttons {
        let b = if *name == "open" {
            crate::widgets::primary(label)
        } else {
            outline(label)
        };
        b.set_widget_name(&format!("{id}.{name}"));
        b.set_hexpand(false);
        let (w, refused) = (w.clone(), refused.clone());
        // Open needs a web view this computer hasn't got; Not now and OK end this hand alone.
        let decline = (*name != "open")
            .then(|| aside.clone())
            .flatten()
            .map(|source| (source, hands.clone(), grant.to_string(), hand.to_string()));
        let (card, row_) = (p.clone(), row.clone());
        b.connect_clicked(move |_| match &decline {
            None => crate::approval::cant_here(&w, &refused, "needs_you.title"),
            Some((source, hands, grant, hand)) => {
                row_.set_sensitive(false);
                let (w2, refused, card, row_) =
                    (w.clone(), refused.clone(), card.clone(), row_.clone());
                decline_hand(&w, source, hands, grant, hand, move |d| {
                    row_.set_sensitive(true);
                    match d {
                        tafs_core::hands::Declined::Ended => card.set_visible(false),
                        tafs_core::hands::Declined::OnPhone => {
                            crate::approval::cant_here(&w2, &refused, "needs_you.title")
                        }
                        tafs_core::hands::Declined::Refused(why) => said(&refused, &why),
                    }
                });
            }
        });
        crate::widgets::in_row(&row, &b);
    }
    p.append(&row);
    p.append(&refused);
    p
}

/// Why a hand's card stays, in place of what was said before.
fn said(refused: &gtk::Box, why: &str) {
    while let Some(c) = refused.first_child() {
        refused.remove(&c);
    }
    refused.append(&text(why, 14, 400, &["tafs-soft"]));
    refused.set_visible(true);
}

/// Not now, or OK on a notice: planque's decline of this one hand (`hands::decline`), signed by this
/// computer's device key and sent to planque alone, never with the session. Only a hand Home listed
/// for this account is declined; anything else is said as what the phone does, as is a
/// computer without its key or its id in KIFF. `done` has what planque's answer means; Home is read
/// again once the hand ended.
fn decline_hand(
    w: &Rc<WordBook>,
    source: &Rc<SetAsideSource>,
    hands: &Hands,
    grant: &str,
    hand: &str,
    done: impl FnOnce(tafs_core::hands::Declined) + 'static,
) {
    use tafs_core::hands::Declined;
    let (words, source) = ((**w).clone(), source.clone());
    let (kept, languages) = (source.kept.clone(), source.languages.clone());
    let (grant, hand) = (grant.to_string(), hand.to_string());
    let lists = (hands.0.clone(), hands.1.clone());
    glib::spawn_future_local(async move {
        let answer = gio::spawn_blocking(move || -> Declined {
            let Some(route) = tafs_core::hands::decline(&lists.0, &lists.1, &grant, &hand) else {
                return Declined::OnPhone;
            };
            let Some(device) = crate::coach::this_device(&kept, &languages) else {
                return Declined::OnPhone;
            };
            match crate::kiff::planque_safe(&kept, &device, &languages, route) {
                Ok(a) => tafs_core::hands::read_decline(&words, a.status, &a.body),
                Err(e) => Declined::Refused(e.words(&words).unwrap_or_default()),
            }
        })
        .await
        .unwrap_or(Declined::Refused(String::new()));
        let ended = answer == Declined::Ended;
        done(answer);
        if ended {
            (source.refresh)();
        }
    });
}

/// An app that signed a taf out, every word tafs cloud's: its title and line, and its button, which opens the app's connections in Connect
/// apps, where that taf's own is signed in again.
fn sign_in_again_card(
    out: &tafs_core::sign_in_again::SignInAgain,
    open: Rc<dyn Fn(tafs_core::sidebar::Selection)>,
) -> gtk::Box {
    let p = panel(false);
    p.add_css_class("amber-edge");
    p.set_widget_name(&format!("needs-you.sign-in-again.{}", out.id));
    p.append(&text(&out.title, 15, 600, &["tafs-ink"]));
    p.append(&text(&out.line, 14, 400, &["tafs-soft"]));
    let b = crate::widgets::primary(&out.sign_in);
    b.set_widget_name(&format!("needs-you.sign-in-again.open.{}", out.id));
    let place = out.place.clone();
    b.connect_clicked(move |_| {
        crate::connect::open_at(place.clone());
        open(tafs_core::sidebar::Selection::ConnectApps);
    });
    p.append(&crate::ask_phone::answers(Some(b), None));
    p
}

/// `SignInNeedCard`: a saved sign-in a taf needs the person for, every word tafs cloud's, on a panel
/// with a red edge when it stopped and amber when it's soon; the eyebrow, the title and the line;
/// Sign in again; Later (soon) or Skip this run (stopped); Why? when tafs cloud titles its answer
/// (with no title, the answer shows as it is). Sign in again opens planque's live view on the phone
/// and the Mac: this computer has no web view to hold it, so it says this computer can't, and
/// where on the phone it's done. Later and Skip this run are tafs cloud's "not now", sent as the
/// session: the card goes once tafs cloud takes it, and Home is read again; else it says why.
fn sign_in_card(
    w: &Rc<WordBook>,
    need: &tafs_core::sign_in_needs::SignInNeed,
    aside: Option<Rc<SetAsideSource>>,
) -> gtk::Box {
    let words = &need.words;
    let p = panel(false);
    p.add_css_class(if need.stopped() {
        "no-edge"
    } else {
        "amber-edge"
    });
    p.set_widget_name(&format!("needs-you.sign-in-need.{}", need.id()));
    if let Some(eyebrow) = &words.eyebrow {
        let e = crate::widgets::eyebrow(eyebrow, false);
        e.add_css_class(if need.stopped() {
            "tafs-no"
        } else {
            "tafs-amber-text"
        });
        p.append(&e);
    }
    p.append(&text(&words.title, 15, 600, &["tafs-ink"]));
    p.append(&text(&words.line, 14, 400, &["tafs-soft"]));
    let refused = gtk::Box::new(gtk::Orientation::Vertical, 8);
    refused.set_visible(false);
    let sign_in = crate::widgets::primary(&words.sign_in);
    sign_in.set_widget_name(&format!("needs-you.sign-in.{}", need.id()));
    {
        let (w, refused) = (w.clone(), refused.clone());
        sign_in.connect_clicked(move |_| {
            crate::approval::cant_here(&w, &refused, "needs_you.title");
        });
    }
    p.append(&crate::ask_phone::answers(Some(sign_in), None));
    p.append(&refused);
    let row = crate::widgets::wrap_row(10);
    let other = outline(&words.other);
    other.set_hexpand(false);
    other.set_widget_name(if need.stopped() {
        "needs-you.sign-in.skip"
    } else {
        "needs-you.sign-in.later"
    });
    crate::widgets::in_row(&row, &other);
    // How it's known, in tafs cloud's words: as it is with no title for it, else behind Why?.
    let why_words = words.why.as_ref().map(|why| {
        let l = text(why, 13, 400, &["tafs-dim"]);
        l.set_widget_name("needs-you.sign-in.why-words");
        l.set_visible(words.why_title.is_none());
        l
    });
    if let (Some(title), Some(label)) = (&words.why_title, &why_words) {
        let b = outline(title);
        b.set_hexpand(false);
        b.set_widget_name("needs-you.sign-in.why");
        let label = label.clone();
        b.connect_clicked(move |_| label.set_visible(!label.is_visible()));
        crate::widgets::in_row(&row, &b);
    }
    p.append(&row);
    if let Some(label) = &why_words {
        p.append(label);
    }
    let why = text("", 13, 400, &["tafs-no"]);
    why.set_visible(false);
    p.append(&why);
    let (w, path, card) = (w.clone(), need.put_off_path(), p.clone());
    other.connect_clicked(move |b| {
        // A screenshot's card, or a path tafs core wouldn't build: nothing is sent.
        let (Some(source), Some(path)) = (aside.clone(), path.clone()) else {
            return;
        };
        b.set_sensitive(false);
        card.set_visible(false);
        why.set_visible(false);
        let (b, card, why) = (b.clone(), card.clone(), why.clone());
        put_off(&w, &source, path, move |r| {
            b.set_sensitive(true);
            if let Err(words) = r {
                card.set_visible(true);
                why.set_label(&words);
                why.set_visible(!words.is_empty());
            }
        });
    });
    p
}

/// Later or Skip this run (`putOff`): `{}` to tafs cloud as the session, nothing signed. `done` has
/// why not in tafs cloud's words when it didn't take it; Home is read again once it did.
fn put_off(
    w: &Rc<WordBook>,
    source: &Rc<SetAsideSource>,
    path: String,
    done: impl FnOnce(Result<(), String>) + 'static,
) {
    let (words, source) = ((**w).clone(), source.clone());
    let (kept, languages) = (source.kept.clone(), source.languages.clone());
    glib::spawn_future_local(async move {
        let sent = gio::spawn_blocking(move || -> Result<(), Option<String>> {
            let a = crate::kiff::set_aside(&kept.token, &languages, &path, None)
                .map_err(|e| Some(e.words(&words).unwrap_or_default()))?;
            match a.status {
                401 => Err(None),
                200..=299 => Ok(()),
                _ => Err(Some(
                    tafs_core::signin::refusal(&a, Some(&words))
                        .words(&words)
                        .unwrap_or_default(),
                )),
            }
        })
        .await
        .unwrap_or(Err(Some(String::new())));
        match sent {
            Err(None) => (source.signed_out)(),
            Err(Some(why)) => done(Err(why)),
            Ok(()) => {
                done(Ok(()));
                (source.refresh)();
            }
        }
    });
}

/// `DidThisHappenCard`: an amber-edged panel with "Did this happen?" in amber, KIFF's words for
/// the call (or its title and amount), why KIFF asks, and where No and Yes would be, that this
/// computer can't approve (`ApprovalGate`, one for both): both answers are signed like an approval.
fn happened_card(h: &tafs_core::unproven::HappenedLines) -> gtk::Box {
    let p = panel(true);
    p.set_widget_name(&format!("happened.{}", h.proposal));
    p.append(&text(&h.title, 13, 600, &["tafs-amber-text"]));
    p.append(&text(&h.headline, 15, 600, &["tafs-ink"]));
    if let Some(amount) = &h.amount {
        p.append(&text(amount, 15, 400, &["tafs-ink"]));
    }
    if let Some(why) = &h.why {
        p.append(&text(why, 13, 400, &["tafs-soft"]));
    }
    p.append(&crate::approval::not_ready(&h.can_not_answer));
    p
}

/// A taf whose reply waits (`HeldReplyRow`): an amber-edged panel with the taf's avatar (32), its name (14 semibold), tafs
/// cloud's line (14, soft) and a chevron, which opens the taf on its Activity, at that reply's case; and under it tafs cloud's
/// "Set aside", which sends nothing, signs nothing and keeps the reply in the taf's doors.
fn reply_row(
    w: &Rc<WordBook>,
    r: &tafs_core::needs_you::ReplyLines,
    open: Rc<dyn Fn(tafs_core::sidebar::Selection)>,
    source: Option<Rc<SetAsideSource>>,
) -> gtk::Box {
    let whole = gtk::Box::new(gtk::Orientation::Vertical, 8);
    whole.set_widget_name(&format!("needs-you.reply.{}", r.key));
    let p = panel(true);
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    line.append(&avatar(&r.initial, r.color, 32));
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    words.set_hexpand(true);
    words.append(&text(&r.name, 14, 600, &["tafs-ink"]));
    words.append(&text(&r.reply.line, 14, 400, &["tafs-soft"]));
    line.append(&words);
    let chevron = crate::widgets::symbol("go-next-symbolic", 13);
    chevron.add_css_class("tafs-dim");
    line.append(&chevron);
    p.append(&line);
    let button = gtk::Button::new();
    button.set_child(Some(&p));
    button.add_css_class("tafs-plain");
    button.set_tooltip_text(Some(&r.hint));
    button.update_property(&[gtk::accessible::Property::Description(&r.hint)]);
    let (key, case) = (r.key.clone(), r.reply.case.clone());
    button.connect_clicked(move |_| {
        crate::taf::open_next_at(&key, case.as_deref());
        open(tafs_core::sidebar::Selection::Taf(key.clone()));
    });
    whole.append(&button);
    let Some((run, label)) = r.reply.aside.clone() else {
        return whole;
    };
    let why = text("", 13, 400, &["tafs-no"]);
    why.set_visible(false);
    let b = outline(&label);
    b.add_css_class("tafs-soft");
    b.set_widget_name(&format!("needs-you.reply-set-aside.{run}"));
    let path = tafs_core::needs_you::reply_path(&r.key, &run);
    let (w, row, why2) = (w.clone(), whole.downgrade(), why.clone());
    b.connect_clicked(move |_| {
        // A screenshot's reply: nothing is sent.
        let Some(source) = source.clone() else { return };
        // Gone at the press: the taf's next reply can read word for word the same.
        if let Some(row) = row.upgrade() {
            row.set_visible(false);
        }
        let (words, path) = ((*w).clone(), path.clone());
        let (row, why) = (row.clone(), why2.clone());
        glib::spawn_future_local(async move {
            let (token, languages) = (source.kept.token.clone(), source.languages.clone());
            let sent = gio::spawn_blocking(move || -> Result<(), Option<String>> {
                let body = tafs_core::needs_you::SET_ASIDE_REPLY;
                let a = crate::kiff::answer_knock(&token, &languages, &path, body)
                    .map_err(|e| Some(e.words(&words).unwrap_or_default()))?;
                match a.status {
                    401 => Err(None),
                    200..=299 => Ok(()),
                    _ => Err(Some(
                        tafs_core::signin::refusal(&a, Some(&words))
                            .words(&words)
                            .unwrap_or_default(),
                    )),
                }
            })
            .await
            .unwrap_or(Err(Some(String::new())));
            match sent {
                Err(None) => (source.signed_out)(),
                Err(Some(said)) => {
                    why.set_label(&said);
                    why.set_visible(!said.is_empty());
                    if let Some(row) = row.upgrade() {
                        row.set_visible(true);
                    }
                }
                Ok(()) => (source.refresh)(),
            }
        });
    });
    whole.append(&b);
    whole.append(&why);
    whole
}

/// `CardUnitExceptionPanel`: tafs cloud's title (16 semibold), words (14, soft) and history (12,
/// dim); its Coach button for someone who may use Coach and manages the taf, which opens Coach in
/// a new conversation with tafs cloud's words in its box, nothing sent; and Dismiss in red, signed
/// like a refusal, so its tap says this computer can't approve, under it, and sends nothing.
pub fn card_unit_panel(w: &Rc<WordBook>, ask: &tafs_core::needs_you::CardUnitLines) -> gtk::Box {
    let p = panel(false);
    p.set_widget_name(&format!("card-unit.{}", ask.id));
    p.append(&text(&ask.title, 16, 600, &["tafs-ink"]));
    p.append(&text(&ask.words, 14, 400, &["tafs-soft"]));
    p.append(&text(&ask.history, 12, 400, &["tafs-dim"]));
    if let (Some(discuss), Some((taf, name))) = (&ask.discuss, &ask.coach) {
        let b = gtk::Button::with_label(discuss);
        b.add_css_class("tafs-link");
        b.set_halign(gtk::Align::Start);
        // `discussCardUnit`: Coach on its taf, its words in the box.
        let (taf, name, say) = (taf.clone(), name.clone(), ask.coach_text.clone());
        b.connect_clicked(move |_| crate::coach_start::improve(&taf, &name, Some(&say)));
        p.append(&b);
    }
    let slot = crate::approval::refusal_slot();
    let dismiss = gtk::Button::with_label(&ask.dismiss);
    dismiss.add_css_class("tafs-link");
    dismiss.add_css_class("tafs-no");
    dismiss.set_halign(gtk::Align::Start);
    dismiss.set_widget_name(&format!("card-unit.dismiss.{}", ask.id));
    {
        let (w, slot, exception) = (w.clone(), slot.clone(), ask.id.clone());
        dismiss.connect_clicked(move |_| {
            crate::approval::refuse(
                &w,
                Mode::Kiff,
                &tafs_core::signed::Act::DismissCardUnit {
                    exception: exception.clone(),
                },
                &slot,
                crate::approval::home(),
            )
        });
    }
    p.append(&dismiss);
    p.append(&slot);
    tap_for_screenshot("dismiss", &dismiss);
    p
}

/// A held mail send as it will leave, as the iPad's `HeldMailView` (kiff/tafs docs/approvals.md,
/// the held mail card): To, and Cc, Bcc and From when sent, the subject, KIFF's flags as lines,
/// the body with its breaks as plain text (HTML shown as written, never rendered), and each file
/// as the taf's own label with the file it actually sends under it. Every line is KIFF's as sent,
/// selectable, never markup or a link. What goes out (each field's value, the body, a file's
/// label) is drawn `written`, in its own direction, so it reads as it will leave; the field names
/// and the flags are the app's words, in the layout's.
fn held_mail(w: &WordBook, mail: &tafs_core::held_mail::HeldMail) -> gtk::Box {
    let line = |words: &str, size: u32, weight: u16, class: &str| {
        let l = text(words, size, weight, &[class]);
        l.set_use_markup(false);
        l.set_selectable(true);
        l
    };
    let sent = |words: &str, size: u32, weight: u16, class: &str| {
        let l = written(words, size, weight, &[class]);
        l.set_use_markup(false);
        l.set_selectable(true);
        l
    };
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_widget_name("held.mail");
    for (label, value, id) in mail.fields(w).unwrap_or_default() {
        let field = gtk::Box::new(gtk::Orientation::Vertical, 1);
        field.set_widget_name(&format!("held.mail.{id}"));
        field.append(&line(&label, 11, 600, "tafs-soft"));
        field.append(&sent(&value, 14, 400, "tafs-ink"));
        b.append(&field);
    }
    for flag in mail.flags(w).unwrap_or_default() {
        b.append(&line(&flag, 12, 400, "tafs-soft"));
    }
    // The body as it goes, the disclosure line included: plain text, never a link or markup.
    let body = sent(&mail.body, 14, 400, "tafs-ink");
    body.set_widget_name("held.mail.body");
    body.add_css_class("tafs-taf-says");
    b.append(&body);
    // Each file: the taf's own label, then the file it sends, whole. Never drawn as a checked file.
    for file in &mail.attachments {
        let Ok((label, sends)) = tafs_core::held_mail::file_lines(w, file) else {
            continue;
        };
        let f = gtk::Box::new(gtk::Orientation::Vertical, 2);
        f.set_widget_name("held.mail.file");
        f.append(&sent(&label, 13, 400, "tafs-ink"));
        f.append(&line(&sends, 12, 400, "tafs-soft"));
        b.append(&f);
    }
    b
}

/// `HeldCallCard`: an amber-edged panel with the taf, its countdown, the amount, what it asks,
/// why it's held, the mail it would send, the taf's own words, its details, and what can be done.
/// `back`: on Needs you, where an answer that went goes back to the chat that asked; None where
/// the card sits in that chat or its taf's page already.
pub fn held_card(w: &Rc<WordBook>, c: &CardLines, back: Option<Back>) -> gtk::Box {
    let p = panel(true);
    p.set_widget_name(&format!("held-call.{}", c.id));
    let face = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    if let Some((initial, color)) = &c.avatar {
        head.append(&avatar(initial, *color, 32));
    }
    let holder = text(&c.holder, 14, 600, &["tafs-ink"]);
    holder.set_hexpand(true);
    head.append(&holder);
    let left = gtk::Label::new(Some(&c.remaining));
    left.add_css_class("tafs-mono");
    crate::widgets::plain_if_ideographic(&left, &c.remaining);
    left.add_css_class("tafs-amber-text");
    left.add_css_class("tafs-countdown");
    head.append(&left);
    // Counted down every second, wherever the card is; it stops once the card is gone.
    {
        let (w, expires, weak) = (w.clone(), c.expires_at, left.downgrade());
        gtk::glib::timeout_add_seconds_local(1, move || {
            let Some(left) = weak.upgrade() else {
                return gtk::glib::ControlFlow::Break;
            };
            if let Ok(words) = remaining(&w, expires, chrono::Local::now()) {
                left.set_label(&words);
            }
            gtk::glib::ControlFlow::Continue
        });
    }
    face.append(&head);
    // A money call's amount is KIFF's own (`CardLines::amount`); when KIFF couldn't read it,
    // that's said in its place, in amber, and no figure is drawn.
    if let Some(amount) = &c.amount {
        face.append(&text(amount, 44, 700, &["tafs-ink"]));
    } else if let Some(unread) = &c.amount_unread {
        face.append(&text(unread, 16, 600, &["tafs-amber-text"]));
    }
    // The whole summary, wrapped as long as it is. With no money it leads, at an action's size, so
    // an identifier never reads as supporting text (the design book's page 3, as the iPad's).
    if c.leads_with_money() {
        face.append(&text(&c.summary, 16, 600, &["tafs-ink"]));
    } else {
        face.append(&text(&c.summary, 22, 700, &["tafs-ink"]));
    }
    if !c.context.is_empty() {
        face.append(&text(&c.context, 14, 400, &["tafs-soft"]));
    }
    // One sentence for a screen reader: the taf, what it asks, when it lapses.
    face.update_property(&[gtk::accessible::Property::Label(&c.sentence)]);
    p.append(&face);
    if let Some(mail) = &c.mail {
        p.append(&held_mail(w, mail));
    }

    // The taf's own words, drawn verbatim under their own heading, never in place of KIFF's.
    if let Some((heading, lines)) = &c.taf_says {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
        b.add_css_class("tafs-taf-says");
        b.append(&text(heading, 12, 600, &["tafs-soft"]));
        for (i, line) in lines.iter().enumerate() {
            let l = gtk::Label::new(Some(line));
            l.set_use_markup(false);
            l.set_xalign(0.0);
            l.set_wrap(true);
            l.add_css_class("tafs-ink");
            l.add_css_class(if i == 0 { "taf-about" } else { "taf-reason" });
            b.append(&l);
        }
        p.append(&b);
    }
    if let Some((heading, lines)) = &c.details {
        let e = crate::widgets::kept_fold(&format!("held.{}", c.id), heading);
        e.add_css_class("tafs-details");
        let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
        b.set_margin_top(4);
        for line in lines {
            let l = gtk::Label::new(Some(line));
            l.set_xalign(0.0);
            l.set_selectable(true);
            l.set_wrap(true);
            l.add_css_class("tafs-mono");
            crate::widgets::plain_if_ideographic(&l, line);
            l.add_css_class("tafs-soft");
            b.append(&l);
        }
        e.set_child(Some(&b));
        p.append(&e);
    }
    // KIFF's ask, every line of it, in its own amber band right above the answers (the design
    // book's page 3), not up with the amount. The card's one sentence already says it, so a screen
    // reader isn't told it twice.
    if c.asks_in_band() {
        let band = gtk::Label::new(Some(&c.reason));
        band.add_css_class("tafs-ask-band");
        band.set_use_markup(false);
        band.set_wrap(true);
        band.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        band.set_xalign(0.0);
        band.set_hexpand(true);
        band.update_state(&[gtk::accessible::State::Hidden(true)]);
        p.append(&band);
    }

    match &c.answers {
        Answers::Expired(line) => p.append(&text(line, 14, 400, &["tafs-soft"])),
        Answers::SomeoneAnswers { nothing_sent, line } => {
            p.append(&text(nothing_sent, 14, 400, &["tafs-soft"]));
            p.append(&text(line, 13, 400, &["tafs-soft"]));
        }
        Answers::InKiff {
            nothing_sent,
            line,
            button,
            page,
        } => {
            p.append(&text(nothing_sent, 14, 400, &["tafs-soft"]));
            // With this computer's security key: Approve once here, signed in the answer's body
            // (`kiff.answer.v1`, as the Mac's tafs-macos#162); KIFF taking it ends the hold, so its
            // card goes. Otherwise it's answered in KIFF, as before.
            let once = tafs_core::signed::Act::ApproveOnce {
                call: c.kiff_id.clone().unwrap_or_else(|| c.id.clone()),
                accounting_version: c.accounting_version,
            };
            let kept = crate::store::load(chrono::Utc::now().timestamp());
            let shown = crate::key_approval::can_approve(kept.as_ref(), &once)
                || (KEY_SHOWN.with(|k| k.get()) && once.answer().is_some());
            // Over a total the Card keeps across calls: Extra room, for someone who manages Cards
            // (`change-card`), signed the same way. The iPad's over-total line says why.
            let extra = tafs_core::signed::Act::ExtraRoom {
                call: c.kiff_id.clone().unwrap_or_else(|| c.id.clone()),
                accounting_version: c.accounting_version,
            };
            // The key's sheet names the call it answers, as the iPad's Face ID reason does
            // (`AppModel.answer`: "Answer {summary}").
            let answering = w
                .get("needs_you.prompt.answer", &[("summary", &c.summary)])
                .ok();
            let extra_shown = c.extra_room
                && (crate::key_approval::can_approve(kept.as_ref(), &extra)
                    || (KEY_SHOWN.with(|k| k.get()) && extra.answer().is_some()));
            if extra_shown {
                p.append(&text(
                    &w.line("needs_you.over_total_manager").unwrap_or_default(),
                    13,
                    400,
                    &["tafs-soft"],
                ));
                let b = primary(&w.line("needs_you.extra_room").unwrap_or_default());
                b.set_widget_name("held.extra-room");
                let slot = crate::approval::refusal_slot();
                let (w2, card, slot2, what) =
                    (w.clone(), p.downgrade(), slot.clone(), answering.clone());
                let (taf, call, w3) = (
                    c.taf.clone(),
                    c.kiff_id.clone().unwrap_or_else(|| c.id.clone()),
                    w.clone(),
                );
                let back = back.clone();
                b.connect_clicked(move |_| {
                    let card = card.clone();
                    let (taf, call, w3, back) =
                        (taf.clone(), call.clone(), w3.clone(), back.clone());
                    crate::approval::refuse_then(
                        &w2,
                        tafs_core::sidebar::Mode::Kiff,
                        &extra,
                        what.clone(),
                        vec![],
                        &slot2,
                        Rc::new(move || {
                            if let Some(card) = card.upgrade() {
                                card.set_visible(false);
                            }
                            go_on(&w3, &taf, &call, say_on_card(card.clone()), back.clone());
                        }),
                    );
                });
                p.append(&crate::ask_phone::answers(Some(b), None));
                p.append(&slot);
            }
            let key_answers = (c.approvable_once && shown) || extra_shown;
            if c.approvable_once && shown {
                let b = primary(&w.line("needs_you.approve_once").unwrap_or_default());
                b.set_widget_name("held.approve-once");
                let slot = crate::approval::refusal_slot();
                let (w2, card, slot2, what) =
                    (w.clone(), p.downgrade(), slot.clone(), answering.clone());
                let (taf, call, w3) = (
                    c.taf.clone(),
                    c.kiff_id.clone().unwrap_or_else(|| c.id.clone()),
                    w.clone(),
                );
                let back = back.clone();
                b.connect_clicked(move |_| {
                    let card = card.clone();
                    let (taf, call, w3, back) =
                        (taf.clone(), call.clone(), w3.clone(), back.clone());
                    crate::approval::refuse_then(
                        &w2,
                        tafs_core::sidebar::Mode::Kiff,
                        &once,
                        what.clone(),
                        vec![],
                        &slot2,
                        Rc::new(move || {
                            if let Some(card) = card.upgrade() {
                                card.set_visible(false);
                            }
                            go_on(&w3, &taf, &call, say_on_card(card.clone()), back.clone());
                        }),
                    );
                });
                p.append(&crate::ask_phone::answers(Some(b), None));
                p.append(&slot);
            }
            // This computer can't approve it, but its session asks the phone that paired it
            // (KIFF's `approved_by`): "Approve once" sends the hold's Approve
            // once there, and the card says who it went to, the time left and how it ended.
            let mut asks_phone = false;
            if let Some(ask) = c.phone_ask().filter(|_| !shown) {
                if crate::ask_phone::offers(kept.as_ref()) {
                    asks_phone = true;
                    p.append(&crate::ask_phone::ask_box(w, ask, app_languages(w)));
                }
            }
            // A third answer, for someone who manages Cards: change the Card so calls like this
            // go on their own (`offersAllow`), approved with this computer's security key. Shown
            // from the held call itself; the sheet asks tafs cloud for its offer on the tap.
            let allow_act = tafs_core::signed::Act::AllowFromNowOn {
                draft: String::new(),
                version: String::new(),
                hold: None,
            };
            if c.allow && crate::key_approval::can_approve(kept.as_ref(), &allow_act) {
                if let (Some(kept), Some(exception)) = (kept.clone(), c.kiff_id.clone()) {
                    let b = crate::widgets::outline(
                        &w.line("needs_you.allow_from_now_on").unwrap_or_default(),
                    );
                    b.set_widget_name("held.allow");
                    let target = crate::allow_sheet::Target {
                        taf: c.taf.clone(),
                        exception: exception.clone(),
                        agent: c.agent.clone(),
                        action: c.action.clone(),
                        accounting_version: c.accounting_version,
                    };
                    let (w2, card, taf, back) =
                        (w.clone(), p.downgrade(), c.taf.clone(), back.clone());
                    b.connect_clicked(move |b| {
                        let (w3, card, taf, exception, back) = (
                            w2.clone(),
                            card.clone(),
                            taf.clone(),
                            exception.clone(),
                            back.clone(),
                        );
                        // With "Let this one go out too" on, the call went with the Card: its card
                        // goes, and the run that paused on it goes on, as after Approve once.
                        let done: crate::allow_sheet::Done = Rc::new(move |sent| {
                            if !sent {
                                return;
                            }
                            if let Some(card) = card.upgrade() {
                                card.set_visible(false);
                            }
                            go_on(
                                &w3,
                                &taf,
                                &exception,
                                say_on_card(card.clone()),
                                back.clone(),
                            );
                        });
                        crate::allow_sheet::open(
                            w2.clone(),
                            b,
                            kept.token.clone(),
                            tafs_core::language::screen_languages(
                                &tafs_core::language::preferred_from_env(),
                            ),
                            target.clone(),
                            done,
                        );
                    });
                    p.append(&crate::ask_phone::answers(Some(b), None));
                }
            }
            // Read only in part: it says so, and Refuse (in KIFF) is its only answer.
            if c.partly_read {
                p.append(&text(
                    &w.line("needs_you.held_unreadable").unwrap_or_default(),
                    13,
                    400,
                    &["tafs-soft"],
                ));
            }
            // A fill in the person's Chrome: the phone answers it, with its release.
            if c.needs_release {
                p.append(&text(
                    &w.line("approval.security_key.on_phone").unwrap_or_default(),
                    13,
                    400,
                    &["tafs-soft"],
                ));
            }
            // Coach's install of a version: approving it is installing it, from its card.
            if c.install {
                p.append(&text(
                    &w.line("needs_you.install_from_card").unwrap_or_default(),
                    13,
                    400,
                    &["tafs-soft"],
                ));
            }
            // Beside Approve once, given here or asked of the phone, answering in KIFF is the other way, not the first; and the
            // line that a phone can't answer yet stands only where neither can, as on the iPad.
            let b = if key_answers || asks_phone {
                crate::widgets::outline(button)
            } else {
                p.append(&text(line, 13, 400, &["tafs-soft"]));
                primary(button)
            };
            let page = page.clone();
            b.connect_clicked(move |b| {
                if is_kiff_link(&page) {
                    let window = b.root().and_then(|r| r.downcast::<gtk::Window>().ok());
                    gtk::UriLauncher::new(&page).launch(
                        window.as_ref(),
                        gtk::gio::Cancellable::NONE,
                        |_| {},
                    );
                }
            });
            p.append(&crate::ask_phone::answers(Some(b), None));
        }
        Answers::Here {
            nothing_sent,
            approve,
            over_total,
            next_steps,
            refuse,
        } => {
            p.append(&text(nothing_sent, 14, 400, &["tafs-soft"]));
            // The sample's answers come with the sample's Card checks: until then they're there, dimmed.
            if let Some(approve) = approve {
                let b = primary(approve);
                b.set_sensitive(false);
                p.append(&crate::ask_phone::answers(Some(b), None));
            }
            if let Some(line) = over_total {
                p.append(&text(line, 13, 400, &["tafs-soft"]));
            }
            let row = crate::widgets::wrap_row(8);
            for step in next_steps {
                let b = outline(step);
                b.set_hexpand(false);
                crate::widgets::in_row(&row, &b);
            }
            let r = outline(refuse);
            r.set_hexpand(false);
            r.add_css_class("refuse");
            crate::widgets::in_row(&row, &r);
            row.set_sensitive(false);
            p.append(&row);
        }
    }
    p
}

thread_local! {
    /// What a screenshot taps once Needs you is drawn: "Set all aside" (`set-all-aside`), or the
    /// first Card unit request's Dismiss (`dismiss`).
    pub static OPEN: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// The key's answer went (`continueHeld`, kiff/tafs#206): the run that paused on the call goes
/// on now at tafs cloud, as the session, not at kiff/agents' next sweep. A 409 (`not_paused`) is
/// the run already gone on, as KIFF's alert often makes it first: nothing is said. When no run
/// waits on the call any more (kiff/tafs#1812), tafs cloud's words that nothing ran are said
/// (`say`), and the taf's chat ends with them and Retry (`runEndedAfterApproval`). Unreached, or
/// refused otherwise, why is said, in tafs cloud's words or the app's: never swallowed.
pub(crate) fn go_on(
    w: &Rc<WordBook>,
    taf: &str,
    call: &str,
    say: Rc<dyn Fn(&str)>,
    back: Option<Back>,
) {
    use tafs_core::held::GoneOn;
    ANSWERED.with_borrow_mut(|a| a.insert(call.to_string(), std::time::Instant::now()));
    let Some(path) = tafs_core::held::continue_path(taf, call) else {
        return;
    };
    // No session kept any more: signed out, said as such, not dropped.
    let Some(kept) = crate::store::load(chrono::Utc::now().timestamp()) else {
        say(&why(w, &tafs_core::signin::KiffError::Unauthorized));
        return;
    };
    // The app's language first (`--lang`, then Account › Language, then this computer's), as
    // every other read asks, so tafs cloud's words come in the language the screen is in.
    let languages = app_languages(w);
    let (taf, words, after) = (taf.to_string(), (**w).clone(), w.clone());
    let own = taf.clone();
    glib::spawn_future_local(async move {
        let said = gio::spawn_blocking(move || {
            let languages: Vec<&str> = languages.iter().map(String::as_str).collect();
            match crate::kiff::cloud_send(&kept.token, &languages, "POST", &path, None) {
                Err(e) => (Some((false, why(&words, &e))), None),
                Ok(a) => match tafs_core::held::read_gone_on(a.status, &a.body) {
                    // Gone on: back to the chat that asked, when tafs cloud names it on this taf.
                    GoneOn::Goes(_) | GoneOn::WentOn => {
                        (None, tafs_core::held::back_to(a.status, &a.body, &own))
                    }
                    GoneOn::RunEnded(said) => (Some((true, said)), None),
                    GoneOn::Refused => (
                        Some((
                            false,
                            why(&words, &tafs_core::signin::refusal(&a, Some(&words))),
                        )),
                        None,
                    ),
                },
            }
        })
        .await
        // The call's thread itself failed: said as the app's own fault, never dropped.
        .unwrap_or_else(|_| {
            (
                Some((
                    false,
                    why(&after, &tafs_core::signin::KiffError::Unreadable),
                )),
                None,
            )
        });
        let (said, chat) = said;
        if let (Some(back), Some(chat)) = (back, chat) {
            back(tafs_core::sidebar::Selection::Taf(chat));
        }
        let Some((ended, said)) = said else {
            return;
        };
        if ended {
            crate::taf_chat::run_ended_after_approval(&taf, &said);
        }
        say(&said);
    });
}

/// The languages a read asks tafs cloud for: the words' own first (KIFF's code, "pt-BR" is
/// "pt"), then this computer's others, as `main.rs` builds them for every other read.
fn app_languages(w: &WordBook) -> Vec<String> {
    let first = tafs_core::language::kiff_code(w.language()).to_string();
    let mut out = vec![first.clone()];
    out.extend(
        tafs_core::language::screen_languages(&tafs_core::language::preferred_from_env())
            .into_iter()
            .filter(|l| *l != first)
            .map(str::to_string),
    );
    out
}

/// Why `go_on` didn't go, in the app's words, never blank: the error's own line, else the
/// app's own-fault line (`error.ours`). Both are in every word book (the strings tests), so the
/// last fallback is only there so that nothing is ever dropped.
fn why(w: &WordBook, e: &tafs_core::signin::KiffError) -> String {
    [e.words(w), w.line("error.ours")]
        .into_iter()
        .filter_map(Result::ok)
        .find(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "Something went wrong on our side.".to_string())
}

/// Signed out: nothing said to the last account stays.
pub fn forget() {
    SAID.with_borrow_mut(Vec::clear);
    ANSWERED.with_borrow_mut(|a| a.clear());
}

/// A read of the held calls that was asked for at `asked`, without those answered here since.
pub fn still_held(held: &mut Vec<tafs_core::held::CardException>, asked: std::time::Instant) {
    ANSWERED.with_borrow(|a| tafs_core::held::still_held(held, a, asked));
}

fn said_line(said: &str) -> gtk::Box {
    let p = panel(true);
    p.append(&text(said, 14, 400, &["tafs-no"]));
    p
}

/// What was said after an answer in the last minutes, at the page's top.
fn said_lately() -> gtk::Box {
    let top = gtk::Box::new(gtk::Orientation::Vertical, 14);
    SAID.with_borrow_mut(|s| {
        s.retain(|(at, _)| at.elapsed() < std::time::Duration::from_secs(120));
        for (_, said) in s.iter() {
            top.append(&said_line(said));
        }
    });
    // Empty, it takes no room.
    top.set_visible(top.first_child().is_some());
    SAID_AT.with_borrow_mut(|t| *t = top.downgrade());
    top
}

/// What `go_on` says on Needs you's card, which went once the key's answer went: drawn again in
/// its place, with only that.
///
/// The answer changes what waits, so the page can be drawn again meanwhile and the card gone: the
/// line is kept, and the page there is now says it at its top.
fn say_on_card(card: glib::WeakRef<gtk::Box>) -> Rc<dyn Fn(&str)> {
    Rc::new(move |said| {
        SAID.with_borrow_mut(|s| s.push((std::time::Instant::now(), said.to_string())));
        let there = card.upgrade().filter(|c| c.root().is_some());
        if there.is_none() {
            if let Some(top) = SAID_AT.with_borrow(|t| t.upgrade()) {
                top.append(&said_line(said));
                top.set_visible(true);
            }
        }
        if let Some(card) = there {
            while let Some(child) = card.first_child() {
                card.remove(&child);
            }
            card.append(&text(said, 14, 400, &["tafs-no"]));
            card.set_visible(true);
        }
    })
}

/// Taps `b` once it's drawn, when a screenshot asked for `which`: the one on screen, since the
/// page can be drawn again before then.
fn tap_for_screenshot(which: &'static str, b: &gtk::Button) {
    if OPEN.with(|o| o.get()) == Some(which) {
        let b = b.clone();
        // Brought into view first, as the person would scroll to it.
        glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
            if OPEN.with(|o| o.get()) != Some(which) || b.root().is_none() {
                return glib::ControlFlow::Break;
            }
            if !b.is_mapped() {
                return glib::ControlFlow::Continue;
            }
            OPEN.with(|o| o.set(None));
            b.grab_focus();
            b.emit_clicked();
            // What the tap drew under it, in view too: the card's foot at the screen's foot.
            let b = b.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(450), move || {
                let (Some(card), Some(sw)) =
                    (b.parent(), b.ancestor(gtk::ScrolledWindow::static_type()))
                else {
                    return;
                };
                let sw = sw
                    .downcast::<gtk::ScrolledWindow>()
                    .expect("a scrolled window");
                // Measured on what scrolls (the column in the viewport), not on the viewport.
                let content = sw.child().and_then(|v| v.first_child());
                let Some(bounds) = content.and_then(|c| card.compute_bounds(&c)) else {
                    return;
                };
                let adj = sw.vadjustment();
                let foot = f64::from(bounds.y() + bounds.height()) + 16.0;
                adj.set_value((foot - adj.page_size()).max(adj.value()));
            });
            glib::ControlFlow::Break
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: the row says that a reply waits, and opens the taf on its chat, where nothing of it stands; or "Set aside" sends it.
    /// Attack: a card offers "Approve once" on the phone, and says under it that a phone can't answer yet.
    /// Attack: a request on a wide window, its buttons drawn over the whole card, or one at each end of it. On a computer they're as wide
    /// as their words, at the start.
    #[test]
    fn a_requests_buttons_are_as_wide_as_their_words() {
        let this = include_str!("needs_you.rs");
        let this = &this[..this.find("\nmod tests").unwrap()];
        for card in [
            "alerts_card",
            "step_card",
            "coach_card",
            "refusal_card",
            "question_card",
            "sign_in_again_card",
            "sign_in_card",
            "held_card",
        ] {
            let f = &this[this.find(&format!("fn {card}(")).expect(card)..];
            let f = &f[..f.find("\n}\n").unwrap()];
            assert!(f.contains("crate::ask_phone::answers("), "{card}");
        }
        assert!(!this.contains("set_homogeneous(true)"));
        // A button put into a card by itself takes the card's width: only the link and the text box do.
        assert_eq!(this.matches("    p.append(&b);").count(), 2);
    }

    #[test]
    fn a_card_that_can_be_answered_doesnt_say_it_cant() {
        let this = include_str!("needs_you.rs");
        let kiff = &this[this.find("        Answers::InKiff {").unwrap()..];
        let kiff = &kiff[..kiff.find("        Answers::Here {").unwrap()];
        let line = "p.append(&text(line, 13, 400, &[\"tafs-soft\"]));";
        assert_eq!(kiff.matches(line).count(), 1);
        let or = &kiff[kiff.find("if key_answers || asks_phone {").unwrap()..];
        let other = or.find("} else {").unwrap();
        assert!(other < or.find(line).unwrap() && or.find(line) < or.find("primary(button)"));
    }

    #[test]
    fn a_reply_that_waits_opens_where_its_read() {
        let row = include_str!("needs_you.rs");
        let row = &row[row.find("fn reply_row(").unwrap()..];
        let row = &row[..row.find("\n}\n").unwrap()];
        let at = |what: &str| row.find(what).unwrap_or_else(|| panic!("no {what}"));
        assert!(
            at("crate::taf::open_next_at(&key, case.as_deref());")
                < at("open(tafs_core::sidebar::Selection::Taf(key.clone()));")
        );
        assert!(row.contains("SET_ASIDE_REPLY") && !row.contains("\"send\""));
        // Attack: a press that seems to do nothing, so somebody presses again and sets aside the next reply, which reads the same.
        assert!(at("row.set_visible(false);") < at("glib::spawn_future_local("));
        assert_eq!(row.matches("row.set_visible(true);").count(), 1);
        assert!(at("Err(Some(said)) =>") < at("row.set_visible(true);"));
        assert_eq!(
            tafs_core::needs_you::SET_ASIDE_REPLY,
            br#"{"action":"set_aside"}"#
        );
        let page = include_str!("taf.rs");
        assert!(page.contains("else if has_chat && !t.opens_on_activity && next_at.is_none() {"));
        let taken = page
            .find("o.borrow_mut().take_if(|(key, _)| *key == t.key)")
            .unwrap();
        assert!(taken < page.find("Some(case) => doors.open_case(case),").unwrap());
    }
    use tafs_core::signin::KiffError;

    /// Not now and OK decline the one hand their card is on, through `hands::decline`, which signs
    /// only for a hand Home listed for this account; Open never declines, and nothing here builds
    /// planque's decline itself or signs a hand's view or its send.
    #[test]
    fn not_now_and_ok_decline_only_their_own_hand_and_open_never_does() {
        let this = include_str!("needs_you.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        assert!(!this.contains("Safe::Decline("));
        assert!(!this.contains("view_path(") && !this.contains("send_path("));
        assert_eq!(this.matches("planque_safe(").count(), 1);
        assert_eq!(this.matches("tafs_core::hands::decline(").count(), 1);
        let send = &this[this.find("fn decline_hand(").unwrap()..];
        let send = &send[..send.find("\n}\n").unwrap()];
        let guard = send.find("tafs_core::hands::decline(").unwrap();
        assert!(
            guard < send.find("planque_safe(").unwrap(),
            "the guard before the send"
        );
        let card = &this[this.find("fn hand_card(").unwrap()..];
        let card = &card[..card.find("\n}\n").unwrap()];
        assert!(card.contains(r#"let decline = (*name != "open")"#));
        assert!(
            card.contains("None => crate::approval::cant_here(&w, &refused, \"needs_you.title\")")
        );
        // Each card passes its own hand, as Home listed it.
        assert!(this.contains("(&send.grant, &send.hand, hands, aside)"));
        assert!(this.contains("(&turn.grant, &turn.hand, hands, aside)"));
    }

    /// The design book's page 3 on a held call's card: with no money the summary leads at an
    /// action's size; KIFF's ask is no chip up in the face but its own band after the details,
    /// right above "nothing is sent" and the answers, hidden from a screen reader (the face's one
    /// sentence says it); nothing on the face is cut short.
    #[test]
    fn a_held_card_lets_the_action_lead_and_its_ask_sits_above_the_answers() {
        let this = include_str!("needs_you.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        let card = &this[this.find("pub fn held_card(").unwrap()..];
        let card = &card[..card.find("\n}\n").unwrap()];
        assert!(card.contains("if c.leads_with_money() {"));
        assert!(
            card.contains("text(&c.summary, 22, 700,"),
            "the action's size"
        );
        assert!(!card.contains("tafs-chip"), "no chip in the face");
        let details = card
            .find("if let Some((heading, lines)) = &c.details")
            .unwrap();
        let band = card.find("if c.asks_in_band() {").expect("the band");
        let answers = card.find("match &c.answers {").unwrap();
        assert!(
            details < band && band < answers,
            "after the details, right above the answers"
        );
        let drawn = &card[band..answers];
        assert!(drawn.contains("tafs-ask-band") && drawn.contains("State::Hidden(true)"));
        assert!(
            !card.contains("ellipsize") && !card.contains("set_lines"),
            "never cut"
        );
    }

    /// A step's host line is one left-to-right isolated run, wrapped and never cut: in Arabic,
    /// Hebrew and Urdu the isolate keeps the punycode in brackets after its letters, and its end,
    /// the part someone registered, is always on screen.
    #[test]
    fn a_step_s_host_line_is_one_isolated_run_that_wraps() {
        let this = include_str!("needs_you.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        let card = &this[this.find("step.open_link()").unwrap()..];
        let card = &card[..card.find("p.append(&v);").unwrap()];
        let line = card.find("v.append(&text(").expect("the host line");
        assert!(
            card[line..].contains(r#"&format!("\u{2066}{host}\u{2069}")"#),
            "the host in one left-to-right isolate"
        );
        assert!(
            !card.contains("ellipsize") && !card.contains("set_lines"),
            "never cut"
        );
        let widgets = include_str!("widgets.rs");
        let written = &widgets[widgets.find("pub fn written(").unwrap()..];
        let written = &written[..written.find("\n}\n").unwrap()];
        assert!(written.contains("l.set_wrap(true);") && !written.contains("ellipsize"));
    }

    /// The phone is asked only with a hold's [`PhoneAsk`], which only `CardLines::phone_ask` makes
    /// for a hold `asks_phone` takes: the card draws "Approve once" from it, and the ask module
    /// takes nothing else, so no other hold (a purchase, a fill, an install) can be sent.
    #[test]
    fn the_phone_is_asked_only_with_a_phone_ask_from_the_card() {
        let this = include_str!("needs_you.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        assert_eq!(this.matches("ask_phone::ask_box(").count(), 1);
        let at = this.find("ask_phone::ask_box(").unwrap();
        let before = &this[..at];
        let gate = before
            .rfind("if let Some(ask) = c.phone_ask()")
            .expect("the card's gate");
        assert!(
            !before[gate..].contains('}'),
            "the box is drawn inside the gate"
        );
        assert!(this[at..].starts_with("ask_phone::ask_box(w, ask, "));
        let asking = include_str!("ask_phone.rs");
        assert!(asking.contains("pub fn ask_box(w: &Rc<WordBook>, act: PhoneAsk, "));
        // What's asked is a held call's PhoneAsk, Coach's tools batch, a connection's approve, or a Card's confirm that
        // tafs cloud let be signed (`ask_card`, from Coach's Card step alone), nothing else.
        assert!(asking.contains("fn send(b: glib::WeakRef<gtk::Box>, w: Rc<WordBook>, act: What, "));
        assert!(asking.contains("    Held(PhoneAsk),\n    Tools {\n        batch: String,"));
        assert_eq!(asking.matches("asks::ask(").count(), 2);
        assert!(asking.contains("asks::ask(&words, &kept, &card, on.as_ref(), &mut calls)"));
        assert_eq!(asking.matches("act: Some(act),").count(), 1);
        let coach = include_str!("coach.rs");
        assert_eq!(coach.matches("ask_phone::ask_card(").count(), 1);
        let card = coach.find("ask_phone::ask_card(").unwrap();
        let act = coach[..card].rfind("let Some(act) = ").unwrap();
        assert!(coach[act..].starts_with("let Some(act) = tafs_core::signed::Act::confirm_draft("));
        assert!(asking.contains("asks::ask(&words, &kept, act2.act(), on.as_ref(), &mut calls)"));
    }

    /// The phone is asked only when this computer can't approve the hold itself: the gate takes
    /// the ask only while `shown` is false, and `shown` is this computer's own Approve once for
    /// that hold (`can_approve` with the hold's `ApproveOnce`), so a computer that can sign never
    /// sends its hold to the phone as well.
    #[test]
    fn the_phone_is_asked_only_when_this_computer_cannot_approve() {
        let this = include_str!("needs_you.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        assert_eq!(this.matches("c.phone_ask()").count(), 1);
        let gate = this.find("c.phone_ask()").unwrap();
        assert!(this[gate..].starts_with("c.phone_ask().filter(|_| !shown)"));
        let before = &this[..gate];
        let set = before
            .rfind("let shown = ")
            .expect("shown, before the gate");
        assert_eq!(before[set..].matches("let shown").count(), 1, "one shown");
        assert!(before[set..]
            .starts_with("let shown = crate::key_approval::can_approve(kept.as_ref(), &once)"));
        let once = before[..set].rfind("let once = ").expect("the hold's act");
        assert!(before[once..].starts_with("let once = tafs_core::signed::Act::ApproveOnce {"));
        assert_eq!(before[once..].matches("let once").count(), 1);
    }

    #[test]
    fn a_continue_asks_in_the_apps_language_first() {
        // Someone who picked French in Account › Language gets tafs cloud's words in French,
        // whatever this computer's own language is.
        let fr = WordBook::load(&WordBook::default_root(), "fr").expect("the words at the pin");
        let langs = app_languages(&fr);
        assert_eq!(langs.first().map(String::as_str), Some("fr"));
        assert_eq!(langs.iter().filter(|l| *l == "fr").count(), 1);
    }

    #[test]
    fn a_continue_that_didnt_go_always_says_why() {
        let w = WordBook::load(&WordBook::default_root(), "en").expect("the words at the pin");
        // Signed out, unreached, unreadable, and refusals by status (an older tafs cloud's bare
        // 404, 403, 5xx, 429): each has a line, never blank, so nothing is swallowed.
        let errors = [
            KiffError::Unauthorized,
            KiffError::Offline,
            KiffError::Unreadable,
            KiffError::Server {
                status: 404,
                message: "not_found".into(),
                words: None,
            },
            KiffError::Server {
                status: 403,
                message: "forbidden".into(),
                words: None,
            },
            KiffError::Server {
                status: 502,
                message: "KIFF answered 502".into(),
                words: None,
            },
            KiffError::Server {
                status: 429,
                message: "busy".into(),
                words: None,
            },
        ];
        for e in &errors {
            let said = why(&w, e);
            assert!(!said.trim().is_empty(), "{e:?} said nothing");
            // A refusal's machine-readable error is never shown as it is.
            if let KiffError::Server { message, .. } = e {
                assert_ne!(&said, message);
            }
        }
        assert_eq!(
            why(&w, &KiffError::Unauthorized),
            w.line("error.signed_out").unwrap()
        );
        assert_eq!(
            why(&w, &KiffError::Offline),
            w.line("error.offline").unwrap()
        );
    }
}
