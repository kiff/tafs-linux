//! A held call's Approve once asked of the phone, while this computer can't approve
//! (design/2026-12-15-computer-asks-phone.md, the computer's screen): the ask names the hold with
//! no body, signed by the device key with nothing asked of the person, since it grants nothing. The
//! phone reads the hold itself and signs its own answer. The card shows who it went to and the time
//! left, with Cancel; once it ends, how (`asks::shown`), with Ask again after a decline, no answer
//! or a change while it waited (`asks::offers_again`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use tafs_core::asks::{self, Checked, HeldAsk, Sent, Status};
use tafs_core::first_pages::Signer;
use tafs_core::needs_you::PhoneAsk;
use tafs_core::session::KeptSession;
use tafs_core::signed::Act;
use tafs_core::signin::Answer;
use tafs_core::words::WordBook;

/// An ask's box, with what draws it.
type Place = (glib::WeakRef<gtk::Box>, What, Vec<String>);

/// The card's own Decline, made anew each time its place is drawn.
pub type Decline = Option<Rc<dyn Fn() -> gtk::Button>>;

thread_local! {
    /// Each held call's ask, by its KIFF id, kept across Needs you's redraws.
    static ASKS: RefCell<HashMap<String, HeldAsk>> = RefCell::default();
    /// Where each ask is drawn now. A page draws its cards again while an ask waits, and the ask's own box is then
    /// another: what becomes of the ask is drawn in the one that's there.
    static DRAWN: RefCell<HashMap<String, Place>> = RefCell::default();
    /// What each ask was sent for. A Card's place is drawn anew without its act, and going on to another phone is that very act.
    static SENT: RefCell<HashMap<String, What>> = RefCell::default();
}

/// The last account's asks, and why KIFF refused one, aren't the next one's: a computer paired since can ask.
pub fn forget() {
    ASKS.with(|a| a.borrow_mut().clear());
    DRAWN.with(|d| d.borrow_mut().clear());
    SENT.with(|s| s.borrow_mut().clear());
}

/// How often an open ask is read again: the phone's answer shows within this.
const READ_EVERY: Duration = Duration::from_secs(3);

/// Whether this session asks its phone (KIFF's `approved_by`) when it can't approve.
pub fn offers(kept: Option<&KeptSession>) -> bool {
    kept.is_some_and(asks::may_ask)
}

/// The ask's place on a held call's card: "Approve once", and, once asked, the
/// lines `asks::shown` gives, drawn again with each change. It takes a [`PhoneAsk`], which only a
/// hold the phone is asked for makes (`CardLines::phone_ask`), so nothing here can send another.
pub fn ask_box(w: &Rc<WordBook>, act: PhoneAsk, languages: Vec<String>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_widget_name("held.ask-phone");
    draw(&b, w, &What::Held(act), &languages);
    b
}

/// An act pressed on its own screen, asked of the phone there and then: the press was the asking, so no second button stands
/// before it. None where this computer has no request of its own to put to KIFF, or this session may not ask.
pub fn act_box(
    w: &Rc<WordBook>,
    act: &Act,
    more: bool,
    done: Rc<dyn Fn()>,
    languages: Vec<String>,
) -> Option<gtk::Box> {
    if !offers(kept().as_ref()) || asks::Ask::of_act(act).is_none() {
        return None;
    }
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_widget_name(ACT_BOX);
    // It has more to do beside what's signed (a removed taf's Cards go first), which the phone wouldn't: it's done there whole.
    if more {
        let line = asks::on_the_phone(w, act)?;
        b.append(&crate::widgets::text(&line, 14, 400, &[]));
        return Some(b);
    }
    let what = What::Act {
        act: act.clone(),
        done,
    };
    draw(&b, w, &what, &languages);
    // One that's under way goes on, and isn't asked twice. One that ended or was refused is asked anew: a pause may be over
    // since, or a phone added.
    if !now_of(&call_of(&what)).is_some_and(|a| a.under_way(chrono::Utc::now())) {
        send(b.downgrade(), w.clone(), what, languages);
    }
    Some(b)
}

/// The button that asked goes once what it asked stands in `slot`: that box has its own Cancel, Ask again and Approve, and
/// beside "Approved on {device}." a second Approve reads as one that's still wanted.
pub fn in_place_of(b: &gtk::Button, slot: &gtk::Box) {
    let asked = slot
        .first_child()
        .is_some_and(|c| c.widget_name() == ACT_BOX);
    b.set_visible(!asked);
}

/// The name of an act's box (`act_box`).
const ACT_BOX: &str = "approval.ask-phone";

/// An act the phone was asked for already and hasn't answered, as it stands: nothing is sent. None where nothing is under way.
pub fn act_under_way(w: &Rc<WordBook>, act: &Act, done: Rc<dyn Fn()>) -> Option<gtk::Box> {
    let what = What::Act {
        act: act.clone(),
        done: done.clone(),
    };
    now_of(&call_of(&what))
        .filter(|a| a.under_way(chrono::Utc::now()))
        .and_then(|_| {
            let languages =
                tafs_core::language::screen_languages(&tafs_core::language::preferred_from_env())
                    .iter()
                    .map(|l| l.to_string())
                    .collect();
            act_box(w, act, false, done, languages)
        })
}

/// An act that's no longer wanted, taken back from the phone while it waits there: as its own Cancel does.
pub fn take_back(w: &Rc<WordBook>, act: &Act) {
    let languages =
        tafs_core::language::screen_languages(&tafs_core::language::preferred_from_env())
            .iter()
            .map(|l| l.to_string())
            .collect();
    let act = What::Act {
        act: act.clone(),
        done: Rc::new(|| {}),
    };
    cancel(glib::WeakRef::new(), w.clone(), act, languages);
}

/// Coach's tools step asked of the phone while they're another device's to give: its Give sends
/// KIFF the batch exactly as tafs cloud served it, signed by the device key with nothing asked of
/// the person, then shows who it went to and the time left, with Cancel, then how it ended.
/// Approved, `done` runs (the step closes, and Coach's setup is read again).
pub fn tools_box(
    w: &Rc<WordBook>,
    batch: String,
    give: String,
    done: Rc<dyn Fn()>,
    languages: Vec<String>,
) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_widget_name("coach-tools.ask-phone");
    draw(&b, w, &What::Tools { batch, give, done }, &languages);
    b
}

/// A connection's Coach card asked of the phone (3.1, the Mac's and Windows' grant ask): where
/// this computer doesn't approve, its Approve sends KIFF planque's approve of the card's grant
/// (`GrantAsk`, from `coach_lines`), signed by the device key with nothing asked of the person,
/// since the ask grants nothing. The phone reads the grant itself and signs only the same bytes.
/// Approved, or its request changed, `done` runs: the connections and Coach's thread are read again, so what the card says
/// is theirs.
pub fn grant_box(
    w: &Rc<WordBook>,
    ask: tafs_core::coach_lines::GrantAsk,
    decline: Decline,
    done: Rc<dyn Fn()>,
    languages: Vec<String>,
) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_widget_name("approval.phone-ask");
    let what = What::Grant {
        ask,
        decline,
        done,
        fresh: None,
    };
    draw(&b, w, &what, &languages);
    b
}

/// Reads the grant alone again, off the main thread, and says whether it still makes the very ask the person was shown.
pub type FreshCheck = std::sync::Arc<dyn Fn() -> bool + Send + Sync>;

/// A fresh sign-in of a connection that signed out (`tafs_core::fresh_moves::ready`), asked of the phone as a grant's
/// approve is ([`grant_box`]), but read again first: asked only while the grant still makes the ask shown (`check`), and
/// otherwise nothing is asked and `changed` shows the list as it is now.
pub fn fresh_box(
    w: &Rc<WordBook>,
    ask: tafs_core::coach_lines::GrantAsk,
    check: FreshCheck,
    changed: Rc<dyn Fn()>,
    decline: Decline,
    done: Rc<dyn Fn()>,
    languages: Vec<String>,
) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_widget_name("approval.phone-ask");
    let what = What::Grant {
        ask,
        decline,
        done,
        fresh: Some((check, changed)),
    };
    draw(&b, w, &what, &languages);
    b
}

/// A taf's own Card signed on the phone (`Act::ConfirmDraft`): its Approve is `tap`, which tells
/// tafs cloud first and comes back to [`ask_card`] with what the phone signs.
#[derive(Clone)]
pub struct CardAsk {
    pub draft: String,
    pub version: String,
    pub decline: Decline,
    pub tap: Rc<dyn Fn()>,
}

/// The Card's place in Approve's: the button, then who was asked and the time left, then how it
/// ended.
pub fn card_box(w: &Rc<WordBook>, card: CardAsk, languages: Vec<String>) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_widget_name("approval.card-phone-ask");
    let what = What::Card {
        card,
        act: None,
        done: Rc::new(|| {}),
    };
    draw(&b, w, &what, &languages);
    b
}

/// The Card's ask sent, once tafs cloud said this step is the Card's to sign: KIFF's confirm of the
/// draft at the version shown, which the phone reads for itself. `done` runs once the phone signed.
pub fn ask_card(
    w: &Rc<WordBook>,
    card: CardAsk,
    act: Act,
    languages: Vec<String>,
    done: Rc<dyn Fn()>,
) {
    let what = What::Card {
        card,
        act: Some(act),
        done,
    };
    ask(glib::WeakRef::new(), w.clone(), what, languages, None);
}

/// What this computer asks its phone for: a held call's Approve once, Coach's tools batch
/// (`CoachTools::phone_batch`), with the step's Give and what's done once the phone approved it,
/// or a connection's approve.
#[derive(Clone)]
pub enum What {
    Held(PhoneAsk),
    Tools {
        batch: String,
        give: String,
        done: Rc<dyn Fn()>,
    },
    Grant {
        ask: tafs_core::coach_lines::GrantAsk,
        decline: Decline,
        done: Rc<dyn Fn()>,
        /// A fresh sign-in's: what reads the grant again before it's asked, and what shows a list that changed.
        fresh: Option<(FreshCheck, Rc<dyn Fn()>)>,
    },
    /// A taf's own Card; `act` once tafs cloud let it be asked.
    Card {
        card: CardAsk,
        act: Option<Act>,
        done: Rc<dyn Fn()>,
    },
    /// Any other act this computer can't sign, pressed on its own screen: KIFF says whether the phone is asked for it, and
    /// what was pressed is read again once the phone did it.
    Act {
        act: Act,
        done: Rc<dyn Fn()>,
    },
}

impl What {
    /// The words of the button that asks.
    fn asks_words(&self, w: &WordBook) -> String {
        match self {
            What::Held(_) => w.line("needs_you.approve_once").unwrap_or_default(),
            What::Tools { give, .. } => give.clone(),
            What::Grant { .. } | What::Card { .. } | What::Act { .. } => {
                w.line("approval.approve").unwrap_or_default()
            }
        }
    }

    /// The card's own Decline, beside the button that asks: a held call's and the tools step's stand elsewhere.
    fn decline(&self) -> Option<gtk::Button> {
        let made = match self {
            What::Held(_) | What::Tools { .. } | What::Act { .. } => &None,
            What::Grant { decline, .. } => decline,
            What::Card { card, .. } => &card.decline,
        };
        made.as_ref().map(|make| make())
    }

    /// A widget's name: the held call's, the tools step's, or, for a connection's card, the
    /// held call's with `approval.phone-` for `held.` (`held.ask-line` → `approval.phone-ask-line`).
    fn name(&self, held: &'static str, tools: &'static str) -> String {
        match self {
            What::Held(_) => held.to_string(),
            What::Tools { .. } => tools.to_string(),
            What::Grant { .. } | What::Card { .. } | What::Act { .. } => {
                match held.strip_prefix("held.") {
                    Some(rest) => format!("approval.phone-{rest}"),
                    None => format!("approval.phone-{}", held.replace('.', "-")),
                }
            }
        }
    }
}

fn call_of(act: &What) -> String {
    match act {
        What::Held(held) => match held.act() {
            Act::ApproveOnce { call, .. } => call.clone(),
            _ => String::new(),
        },
        What::Tools { batch, .. } => tools_key(kept().as_ref(), batch),
        What::Grant { ask, .. } => grant_key(kept().as_ref(), ask),
        What::Card { card, .. } => card_key(kept().as_ref(), card),
        What::Act { act, .. } => act_key(kept().as_ref(), act),
    }
}

/// Where any other act's ask is kept while it's open: for the signed-in account and the very request it asked, so pressed
/// again on another screen it's the same one, and another act starts with nothing asked.
fn act_key(kept: Option<&KeptSession>, act: &Act) -> String {
    let who = kept
        .map(|k| {
            format!(
                "{}/{}",
                k.tenant.as_deref().unwrap_or(""),
                k.subject.as_deref().unwrap_or("")
            )
        })
        .unwrap_or_default();
    let request = asks::Ask::of_act(act).map(|a| tafs_core::attach::sha256(a.body()));
    format!("act:{who}:{}", request.unwrap_or_default())
}

/// Where a connection's ask is kept while it's open: for the signed-in account, the grant and the
/// body it asked, so it never outlives a sign-out or shows for another account, and a grant whose
/// digest changed starts with nothing asked.
fn grant_key(kept: Option<&KeptSession>, ask: &tafs_core::coach_lines::GrantAsk) -> String {
    let who = kept
        .map(|k| {
            format!(
                "{}/{}",
                k.tenant.as_deref().unwrap_or(""),
                k.subject.as_deref().unwrap_or("")
            )
        })
        .unwrap_or_default();
    format!(
        "grant:{who}:{}:{}",
        ask.grant,
        tafs_core::attach::sha256(&ask.body)
    )
}

/// Where a Card's ask is kept while it's open: for the signed-in account, the draft and the version
/// it asked, so a Card changed since starts with nothing asked.
fn card_key(kept: Option<&KeptSession>, card: &CardAsk) -> String {
    card_key_of(kept, &card.draft, &card.version)
}

fn card_key_of(kept: Option<&KeptSession>, draft: &str, version: &str) -> String {
    let who = kept
        .map(|k| {
            format!(
                "{}/{}",
                k.tenant.as_deref().unwrap_or(""),
                k.subject.as_deref().unwrap_or("")
            )
        })
        .unwrap_or_default();
    format!("card:{who}:{draft}:{version}")
}

/// Where the tools step's ask is kept while it's open: for the signed-in account and the batch it
/// asked, so an ask never outlives a sign-out, never shows for another account on this computer,
/// and a step whose batch changed starts with nothing asked.
fn tools_key(kept: Option<&KeptSession>, batch: &str) -> String {
    let who = kept
        .map(|k| {
            format!(
                "{}/{}",
                k.tenant.as_deref().unwrap_or(""),
                k.subject.as_deref().unwrap_or("")
            )
        })
        .unwrap_or_default();
    format!(
        "coach-tools:{who}:{}",
        tafs_core::attach::sha256(batch.as_bytes())
    )
}

fn now_of(call: &str) -> Option<HeldAsk> {
    ASKS.with(|a| a.borrow().get(call).cloned())
}

fn set(call: &str, ask: Option<HeldAsk>) {
    ASKS.with(|a| {
        let mut a = a.borrow_mut();
        match ask {
            Some(ask) => a.insert(call.to_string(), ask),
            None => a.remove(call),
        };
    });
}

fn draw(b: &gtk::Box, w: &Rc<WordBook>, act: &What, languages: &[String]) {
    let held = crate::widgets::let_go(b).is_some();
    fill(b, w, act, languages);
    // The keyboard stays on the box, where Enter presses nothing and Tab goes on to what stands there now. On its first button a
    // second Enter took back what the first one asked, or asked it again.
    if held {
        b.set_focusable(true);
        b.grab_focus();
    }
    let here = (b.downgrade(), act.clone(), languages.to_vec());
    DRAWN.with(|d| d.borrow_mut().insert(call_of(act), here));
}

/// The card's place for its answers. Before, and after an ask that didn't go: Approve, and the card's Decline beside it at
/// the same height. Once the phone is asked, one panel in their place, so nothing on the card moves: where to go and the
/// time left, with Cancel; then how it ended, with Ask again where another ask can be answered.
fn fill(b: &gtk::Box, w: &Rc<WordBook>, act: &What, languages: &[String]) {
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
    let call = call_of(act);
    let ask = now_of(&call);
    let shown = match act {
        What::Held(_) => asks::shown(w, ask.as_ref(), chrono::Utc::now()),
        What::Tools { give, .. } => {
            asks::shown_for(w, ask.as_ref(), chrono::Utc::now(), Some(give))
        }
        What::Act { act, .. } => asks::shown_act(w, ask.as_ref(), chrono::Utc::now(), act),
        What::Grant { .. } | What::Card { .. } => {
            let approve = w.line("approval.approve").ok();
            asks::shown_card(w, ask.as_ref(), chrono::Utc::now(), approve.as_deref())
        }
    };
    let line = shown.line.as_ref().map(|line| {
        let l = crate::widgets::text(line, 14, if shown.in_place { 600 } else { 400 }, &[]);
        l.set_widget_name(&act.name("held.ask-line", "coach-tools.ask-line"));
        l
    });
    if !shown.in_place {
        if let Some(line) = &line {
            b.append(line);
        }
        let approve = shown.asks.then(|| {
            let a = crate::widgets::primary(&act.asks_words(w));
            a.set_widget_name(&act.name("approval.on-phone", "coach-tools.give"));
            crate::internet::only_with(&a, !shown.busy);
            pressed(&a, b, w, act, languages, send);
            a
        });
        let asks = approve.is_some();
        b.append(&answers(approve, act.decline()));
        if asks {
            b.append(&crate::internet::approve_line(w));
        }
        return;
    }
    let panel = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    panel.add_css_class("tafs-ask-panel");
    let icon = if shown.approved {
        panel.add_css_class("approved");
        Some("tafs-check-circle-fill-symbolic")
    } else if shown.cancel {
        Some("tafs-phone-symbolic")
    } else {
        panel.add_css_class("ended");
        None
    };
    if let Some(icon) = icon {
        panel.append(&crate::widgets::symbol(icon, 26));
    }
    let said = gtk::Box::new(gtk::Orientation::Vertical, 2);
    said.set_hexpand(true);
    said.set_valign(gtk::Align::Center);
    if let Some(line) = &line {
        said.append(line);
    }
    if let Some(how) = &shown.how {
        let l = crate::widgets::text(how, 13, 400, &["tafs-soft"]);
        l.set_widget_name(&act.name("held.ask-how", "coach-tools.ask-how"));
        said.append(&l);
    }
    if let (Some(wait), Some(HeldAsk::Asked(asked))) = (&shown.wait, &ask) {
        let l = crate::widgets::text(wait, 13, 400, &["tafs-soft"]);
        l.set_widget_name(&act.name("held.ask-wait-left", "coach-tools.ask-wait-left"));
        said.append(&l);
        // Each second, while the card is shown: the time left from the ask's end.
        let (weak, w2, asked) = (l.downgrade(), w.clone(), asked.clone());
        glib::timeout_add_seconds_local(1, move || {
            let Some(l) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            let held = HeldAsk::Asked(asked.clone());
            match asks::shown(&w2, Some(&held), chrono::Utc::now()).wait {
                Some(now) => {
                    l.set_label(&now);
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            }
        });
    }
    panel.append(&said);
    // Its one action, as a link at the panel's end.
    type Does = fn(glib::WeakRef<gtk::Box>, Rc<WordBook>, What, Vec<String>);
    let action: Option<(&str, String, Does)> = if shown.cancel {
        Some((
            "common.cancel",
            act.name("held.ask-cancel", "coach-tools.ask-cancel"),
            cancel,
        ))
    } else if shown.check_again {
        Some((
            "approval.check_again",
            act.name("held.ask-check", "coach-tools.ask-check"),
            check_again,
        ))
    } else if shown.ask_again {
        Some((
            "approval.ask_again",
            act.name("held.ask-again", "coach-tools.ask-again"),
            send,
        ))
    } else {
        None
    };
    if let Some((key, name, does)) = action {
        let a = gtk::Button::with_label(&w.line(key).unwrap_or_default());
        a.add_css_class("tafs-coach-link");
        a.set_valign(gtk::Align::Center);
        a.set_widget_name(&name);
        pressed(&a, b, w, act, languages, does);
        panel.append(&a);
    }
    b.append(&panel);
    if let Some(HeldAsk::Asked(asked)) = &ask {
        if !shown.others.is_empty() {
            b.append(&others(b, w, act, languages, &asked.id, &shown.others));
        }
    }
    // Ended and not done: a person who doesn't want it can still say so, under the panel.
    if let Some(decline) = act.decline().filter(|_| shown.decline) {
        b.append(&answers(None, Some(decline)));
    }
}

/// "Ask another phone", under a request that ran out: the tap lists the person's own phones, each with the day it was added and a
/// new one marked, and only the tap on one sends. In KIFF's order, and none is said to be likely.
fn others(
    b: &gtk::Box,
    w: &Rc<WordBook>,
    act: &What,
    languages: &[String],
    ran_out: &str,
    phones: &[asks::OtherPhone],
) -> gtk::Box {
    let l = |k: &str| w.line(k).unwrap_or_default();
    let all = gtk::Box::new(gtk::Orientation::Vertical, 8);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 6);
    list.set_visible(false);
    let open = gtk::Button::with_label(&l("approval.ask_another_phone"));
    open.add_css_class("tafs-coach-link");
    open.set_halign(gtk::Align::Start);
    open.set_widget_name(&act.name("held.ask-another", "coach-tools.ask-another"));
    {
        let list = list.clone();
        open.connect_clicked(move |_| list.set_visible(!list.is_visible()));
    }
    for p in phones {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        h.append(&crate::widgets::symbol("tafs-phone-symbolic", 20));
        let v = gtk::Box::new(gtk::Orientation::Vertical, 0);
        v.set_hexpand(true);
        let name = if p.name.is_empty() {
            l("settings.devices.unnamed")
        } else {
            p.name.clone()
        };
        v.append(&crate::widgets::text(&name, 15, 500, &["tafs-ink"]));
        let added = p.added_at.and_then(|at| {
            let day = at.with_timezone(&chrono::Local).date_naive();
            let date = tafs_core::locale::short_date(w.language(), day);
            w.get("approval.phone_added", &[("date", &date)]).ok()
        });
        if let Some(added) = added {
            v.append(&crate::widgets::text(&added, 13, 400, &["tafs-soft"]));
        }
        h.append(&v);
        if p.new {
            let mark = crate::widgets::text(&l("knob.mark_new"), 13, 600, &["tafs-no"]);
            mark.set_valign(gtk::Align::Center);
            h.append(&mark);
        }
        let row = crate::widgets::outline("");
        row.set_child(Some(&h));
        row.set_widget_name(&act.name("held.ask-other-phone", "coach-tools.ask-other-phone"));
        let (weak, w, act, languages) = (b.downgrade(), w.clone(), act.clone(), languages.to_vec());
        let on = asks::OnTo {
            ask: ran_out.to_string(),
            phone: p.id.clone(),
        };
        row.connect_clicked(move |_| {
            // The very request that ran out, and none made anew.
            let sent = SENT.with(|s| s.borrow().get(&call_of(&act)).cloned());
            if let Some(sent) = sent {
                ask(
                    weak.clone(),
                    w.clone(),
                    sent,
                    languages.clone(),
                    Some(on.clone()),
                );
            }
        });
        list.append(&row);
    }
    all.append(&open);
    all.append(&list);
    all
}

/// `button` does `does` for this ask, in the box it's drawn in. Cancel and Check again are pressed once.
fn pressed(
    button: &gtk::Button,
    b: &gtk::Box,
    w: &Rc<WordBook>,
    act: &What,
    languages: &[String],
    does: fn(glib::WeakRef<gtk::Box>, Rc<WordBook>, What, Vec<String>),
) {
    let once =
        button.has_css_class("tafs-coach-link") && !button.widget_name().ends_with("ask-again");
    let (weak, w, act, langs) = (b.downgrade(), w.clone(), act.clone(), languages.to_vec());
    button.connect_clicked(move |c| {
        c.set_sensitive(!once);
        does(weak.clone(), w.clone(), act.clone(), langs.clone());
    });
}

/// A card's own width in Coach's panel at its least (390 px), its margins and edges taken off.
const NARROWEST: i32 = 322;

/// Approve, and Decline beside it, at one height, from the card's start. Where the two don't fit the narrowest chat with their
/// words whole, they stand one under the other, each the row's width: an app's name can be long, and a letter's width is the
/// font's. Only what doesn't fit alone is broken inside a word: a server's address, or a language written without spaces.
pub fn answers(approve: Option<gtk::Button>, decline: Option<gtk::Button>) -> gtk::Box {
    const APART: i32 = 10;
    let row = gtk::Box::new(gtk::Orientation::Horizontal, APART);
    row.add_css_class("tafs-answers");
    row.set_halign(gtk::Align::Start);
    let buttons: Vec<gtk::Button> = [approve, decline].into_iter().flatten().collect();
    let words = |b: &gtk::Button| b.child().and_downcast::<gtk::Label>();
    for l in buttons.iter().filter_map(words) {
        l.set_wrap(true);
        // It wraps where the row is too narrow, and not by itself: a label that may wrap asks for a narrow, tall shape.
        l.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
        l.set_justify(gtk::Justification::Center);
    }
    // Measured on a copy, in a row of its own so that it has the same edges: GTK keeps the first width it was asked for.
    let least: Vec<i32> = buttons
        .iter()
        .map(|b| {
            let copy = gtk::Button::with_label(&words(b).map(|l| l.label()).unwrap_or_default());
            copy.set_css_classes(
                &b.css_classes()
                    .iter()
                    .map(|c| c.as_str())
                    .collect::<Vec<_>>(),
            );
            if let Some(l) = words(&copy) {
                l.set_wrap(true);
            }
            let alone = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            alone.add_css_class("tafs-answers");
            alone.append(&copy);
            alone.measure(gtk::Orientation::Horizontal, -1).0
        })
        .collect();
    if buttons.len() > 1 && least.iter().sum::<i32>() + APART > NARROWEST {
        row.set_orientation(gtk::Orientation::Vertical);
        row.set_homogeneous(true);
        row.set_halign(gtk::Align::Fill);
    }
    for (b, least) in buttons.iter().zip(least) {
        b.set_hexpand(false);
        b.set_halign(gtk::Align::Fill);
        if let Some(l) = words(b).filter(|_| least > NARROWEST) {
            l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        }
        row.append(b);
    }
    row
}

type Why = Rc<dyn Fn() -> Option<String>>;

/// How long a card says it's reading before it says that it couldn't, as the phones' (`cardNotReadAfter`).
const NOT_READ_AFTER: Duration = Duration::from_secs(60);

/// In Approve's place while what there is to approve isn't read ([`tafs_core::coach_lines::ApprovalLines::unread`]), shown
/// `since`: that it's being read, and after a minute, or once its read `failed`, that it couldn't be, with Try again. Never that this computer can't
/// approve, and never a wait with no end. It draws itself: a read that brings the same answer draws the page no anew. `why`
/// is asked as it says that it couldn't: the reason of a read that failed, else that it's on our side.
pub fn reading_box(
    w: &Rc<WordBook>,
    since: std::time::Instant,
    failed: bool,
    why: Why,
    again: Rc<dyn Fn()>,
) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_widget_name("approval.reading");
    let left = NOT_READ_AFTER.saturating_sub(since.elapsed());
    reading(
        &b,
        w,
        if failed { Duration::ZERO } else { left },
        &why,
        &again,
    );
    b
}

/// The box while it reads, for as long as is `left`, and then as one that couldn't be read.
fn reading(b: &gtk::Box, w: &Rc<WordBook>, left: Duration, why: &Why, again: &Rc<dyn Fn()>) {
    empty(b);
    if left.is_zero() {
        return not_read(b, w, why, again);
    }
    b.append(&crate::widgets::text(
        &w.line("connect.reading_request").unwrap_or_default(),
        14,
        400,
        &["tafs-dim"],
    ));
    let (weak, w, why, again) = (b.downgrade(), w.clone(), why.clone(), again.clone());
    glib::timeout_add_local_once(left, move || {
        if let Some(b) = weak.upgrade() {
            not_read(&b, &w, &why, &again);
        }
    });
}

fn not_read(b: &gtk::Box, w: &Rc<WordBook>, why: &Why, again: &Rc<dyn Fn()>) {
    empty(b);
    let ours = || w.line("error.on_our_side").unwrap_or_default();
    let line = w
        .get(
            "connect.approve_not_read",
            &[("why", &why().unwrap_or_else(ours))],
        )
        .unwrap_or_default();
    b.append(&crate::widgets::text(&line, 14, 400, &["tafs-no"]));
    let a = gtk::Button::with_label(&w.line("common.try_again").unwrap_or_default());
    a.add_css_class("tafs-coach-link");
    a.set_halign(gtk::Align::Start);
    a.set_widget_name("approval.read-again");
    let (weak, w, why, again) = (b.downgrade(), w.clone(), why.clone(), again.clone());
    a.connect_clicked(move |_| {
        // Reading again at once, with a minute of its own, whatever the read brings.
        if let Some(b) = weak.upgrade() {
            reading(&b, &w, NOT_READ_AFTER, &why, &again);
        }
        again();
    });
    b.append(&a);
}

fn empty(b: &gtk::Box) {
    crate::widgets::let_go(b);
    while let Some(child) = b.first_child() {
        b.remove(&child);
    }
}

/// KIFF's API for an ask, as the session: the signed ask, a read, and a signed Cancel.
struct KiffCalls<'a> {
    token: &'a str,
    languages: &'a [&'a str],
    w: &'a WordBook,
}

impl asks::Calls for KiffCalls<'_> {
    fn send(&mut self, signed: &asks::SignedAsk) -> Result<Answer, String> {
        crate::kiff::send_ask(self.token, self.languages, signed)
            .map_err(|e| e.words(self.w).unwrap_or_default())
    }

    fn read(&mut self, path: &str) -> Result<Answer, String> {
        crate::kiff::kiff_get(self.token, self.languages, path)
            .map_err(|e| e.words(self.w).unwrap_or_default())
    }

    fn cancel(&mut self, path: &str, header: &str) -> Result<Answer, String> {
        crate::kiff::cancel_ask(self.token, self.languages, path, header)
            .map_err(|e| e.words(self.w).unwrap_or_default())
    }

    fn sign_here(&mut self, signed: &asks::SignedHere) -> Result<Answer, String> {
        crate::kiff::send_signed_here(self.token, self.languages, signed)
            .map_err(|e| e.words(self.w).unwrap_or_default())
    }

    fn signed_at(&mut self) -> String {
        crate::key_approval::signed_at()
    }
}

pub(crate) fn kept() -> Option<KeptSession> {
    crate::store::load(chrono::Utc::now().timestamp())
}

/// "Approve once", or Ask again. Before the first yes this person gives, the page that says what it
/// is, in the phone's words: the phone signs it. A Card's button tells tafs cloud first, and its
/// own pages come with it.
fn send(b: glib::WeakRef<gtk::Box>, w: Rc<WordBook>, act: What, languages: Vec<String>) {
    if let What::Card { card, .. } = &act {
        return (card.tap)();
    }
    // Its request changed while it waited: asked once more as it was, the phone would say the same again. The card is read
    // anew, and Approve stands under what's to be approved now.
    if let What::Grant { done, .. } = &act {
        let call = call_of(&act);
        if matches!(now_of(&call), Some(HeldAsk::Asked(a)) if a.status == Status::Stale) {
            set(&call, None);
            redraw(&b, &w, &act, &languages);
            return done();
        }
    }
    let (Some(kept), Some(over)) = (kept().filter(asks::may_ask), b.upgrade()) else {
        return;
    };
    let langs = shipped(&languages);
    crate::first_yes::before(
        &w.clone(),
        &over,
        &kept.token,
        &langs,
        Signer::Phone,
        || {},
        move || ask(b, w, act, languages, None),
    );
}

fn shipped(languages: &[String]) -> Vec<&'static str> {
    tafs_core::words::SHIPPED
        .into_iter()
        .filter(|l| languages.iter().any(|x| x == l))
        .collect()
}

/// No phone to ask: the guide that adds one, over the window. Approve stands again on the card meanwhile, so Later leaves it as
/// it was, and the next press opens the guide again. False where nothing of the card is on screen any more.
fn add_a_phone(
    b: &glib::WeakRef<gtk::Box>,
    w: &Rc<WordBook>,
    act: &What,
    languages: &[String],
) -> bool {
    let call = call_of(act);
    let Some(over) = b
        .upgrade()
        .or_else(|| place_of(&call).and_then(|(at, ..)| at.upgrade()))
        .filter(|over| over.root().is_some())
    else {
        return false;
    };
    let now = {
        let (w, call) = (w.clone(), call.clone());
        Rc::new(move |told: crate::guide::Told| {
            glib::spawn_future_local(goes_on(w.clone(), call.clone(), told));
        })
    };
    let last = Rc::new(move || {
        // A taf's Card goes by its own button, which tells tafs cloud first.
        if let Some((_, What::Card { card, .. }, _)) = place_of(&call) {
            (card.tap)();
        }
    });
    crate::guide::open(
        w,
        &over,
        shipped(languages),
        crate::first_yes::just_read(),
        now,
        last,
    );
    true
}

/// Where `call` is drawn now, while it's on screen.
fn place_of(call: &str) -> Option<Place> {
    DRAWN
        .with(|d| d.borrow().get(call).cloned())
        .filter(|(at, ..)| at.upgrade().is_some())
}

/// The phone is there: what wanted a yes is asked of it, from its card as the account drew it anew. The one from before isn't
/// used, since what it reads afterwards it reads with a session that has ended. `told` hears where it went, once KIFF took it.
async fn goes_on(w: Rc<WordBook>, call: String, told: crate::guide::Told) {
    const LOOK: Duration = Duration::from_millis(250);
    let mut place = None;
    for _ in 0..80 {
        place = place_of(&call);
        if place.is_some() {
            break;
        }
        glib::timeout_future(LOOK).await;
    }
    let Some((at, act, languages)) = place else {
        return;
    };
    if matches!(act, What::Card { .. } | What::Act { .. }) {
        return;
    }
    ask(at, w.clone(), act, languages, None);
    for _ in 0..80 {
        match now_of(&call) {
            Some(HeldAsk::Sending) => glib::timeout_future(LOOK).await,
            Some(HeldAsk::Asked(asked)) => {
                let said = asks::shown(&w, Some(&HeldAsk::Asked(asked)), chrono::Utc::now());
                if let Some(line) = said.line {
                    told(line);
                }
                return;
            }
            _ => return,
        }
    }
}

/// The act sent to KIFF as an ask, then waited on. `on`: another phone of the person's, by their tap, for the one that ran out.
fn ask(
    b: glib::WeakRef<gtk::Box>,
    w: Rc<WordBook>,
    act: What,
    languages: Vec<String>,
    on: Option<asks::OnTo>,
) {
    let call = call_of(&act);
    if matches!(now_of(&call), Some(HeldAsk::Sending)) {
        return;
    }
    let Some(kept) = kept().filter(asks::may_ask) else {
        return;
    };
    set(&call, Some(HeldAsk::Sending));
    SENT.with(|s| s.borrow_mut().insert(call.clone(), act.clone()));
    redraw(&b, &w, &act, &languages);
    let (words, langs) = ((*w).clone(), languages.clone());
    // The ask's request, owned for the blocking call: a held call's act, the tools batch, or a
    // grant's approve on the session's own account.
    let (act2, batch, grant) = match &act {
        What::Held(held) => (Some(held.clone()), None, None),
        What::Tools { batch, .. } => (None, Some(batch.clone()), None),
        What::Grant { ask, .. } => (None, None, Some(ask.clone())),
        What::Card { .. } | What::Act { .. } => (None, None, None),
    };
    // A fresh sign-in's own read again, made inside the ask: nothing is asked over a list the person didn't read.
    let check = match &act {
        What::Grant {
            fresh: Some((check, _)),
            ..
        } => Some(check.clone()),
        _ => None,
    };
    let card = match &act {
        What::Card { act, .. } => act.clone(),
        What::Act { act, .. } => Some(act.clone()),
        _ => None,
    };
    // Pressed on its own screen: the press is the act, so where KIFF says that this computer's key signs it, it does.
    let pressed = match &act {
        What::Act { act, .. } => Some(act.clone()),
        _ => None,
    };
    glib::spawn_future_local(async move {
        let sent = gio::spawn_blocking(move || {
            let languages: Vec<&str> = langs.iter().map(String::as_str).collect();
            let mut calls = KiffCalls {
                token: &kept.token,
                languages: &languages,
                w: &words,
            };
            if let Some(act) = pressed {
                return asks::press(&words, &kept, &act, on.as_ref(), &mut calls);
            }
            if let Some(card) = card {
                return asks::ask(&words, &kept, &card, on.as_ref(), &mut calls);
            }
            match (act2, batch, grant) {
                (Some(act2), _, _) => asks::ask(&words, &kept, act2.act(), on.as_ref(), &mut calls),
                (None, Some(batch), _) => {
                    asks::ask_batch(&words, &kept, batch.as_bytes(), on.as_ref(), &mut calls)
                }
                (None, None, Some(grant)) => {
                    let tenant = kept.tenant.as_deref().unwrap_or("");
                    use tafs_core::coach_lines::GrantAskRoute;
                    let path = match grant.route {
                        GrantAskRoute::Approve => asks::grant_approve_path(tenant, &grant.grant),
                        // Read again first: asked only while it's what was shown, and never with no check.
                        GrantAskRoute::Fresh | GrantAskRoute::Landed
                            if !check.as_ref().is_some_and(|c| c()) =>
                        {
                            return Sent::NotAsked;
                        }
                        GrantAskRoute::Fresh => asks::grant_fresh_path(tenant, &grant.grant),
                        GrantAskRoute::Landed => asks::grant_landed_path(tenant, &grant.grant),
                    };
                    asks::ask_grant(&words, &kept, &path, &grant.body, on.as_ref(), &mut calls)
                }
                (None, None, None) => Sent::NotAsked,
            }
        })
        .await
        .unwrap_or(Sent::NotAsked);
        match sent {
            Sent::Asked(asked) => {
                // Its id alone, so that KIFF's record of it can be found: nothing of what it asks.
                eprintln!("tafs: asked the phone, {}", asked.id);
                set(&call, Some(HeldAsk::Asked(asked.clone())));
                redraw(&b, &w, &act, &languages);
                wait(b, w, act, languages, asked).await;
            }
            // Signed here and taken: as after the phone's yes, the screen reads what changed.
            Sent::DoneHere => {
                set(&call, None);
                // It's done: no "Approve" stands there any more, as if something were still to come.
                if let Some(b) = b.upgrade() {
                    crate::widgets::let_go(&b);
                    b.set_visible(false);
                }
                if let What::Act { done, .. } = &act {
                    done();
                }
            }
            // No phone yet: the guide adds one, and this goes on after it.
            Sent::Refused(asks::Refused::NoPhone, _) if add_a_phone(&b, &w, &act, &languages) => {
                set(&call, None);
                redraw(&b, &w, &act, &languages);
            }
            Sent::Refused(refused, phone) => {
                set(&call, Some(HeldAsk::Refused(refused, phone)));
                redraw(&b, &w, &act, &languages);
            }
            Sent::Failed(why) => {
                set(&call, Some(HeldAsk::Failed(why)));
                redraw(&b, &w, &act, &languages);
            }
            // Signed out meanwhile, or nothing to ask: the card as it was; the sign-in shows on the
            // next read.
            Sent::SignedOut | Sent::NotAsked => {
                set(&call, None);
                redraw(&b, &w, &act, &languages);
                // A fresh sign-in whose list changed, or that couldn't be read again: shown as it is now.
                if let What::Grant {
                    fresh: Some((_, changed)),
                    ..
                } = &act
                {
                    changed();
                }
            }
        }
    });
}

/// What reads the page behind `act` again, where it has one.
fn done_of(act: &What) -> Option<&Rc<dyn Fn()>> {
    match act {
        What::Tools { done, .. }
        | What::Grant { done, .. }
        | What::Card { done, .. }
        | What::Act { done, .. } => Some(done),
        _ => None,
    }
}

/// Reads the open ask again every few seconds until it ends (or a little past its end), drawing
/// each change. Another ask for this call since stops it.
async fn wait(
    b: glib::WeakRef<gtk::Box>,
    w: Rc<WordBook>,
    act: What,
    languages: Vec<String>,
    mut asked: asks::Asked,
) {
    let call = call_of(&act);
    let mut end = chrono::DateTime::parse_from_rfc3339(&asked.expires_at)
        .map(|e| e.timestamp())
        .unwrap_or_else(|_| chrono::Utc::now().timestamp())
        .min(chrono::Utc::now().timestamp() + 5 * 60)
        + asks::GRACE_SECONDS;
    // Why the last read didn't get through, when it didn't.
    let mut unread = None;
    // Once at least: Check again reads an ask that's past its end.
    let mut first = true;
    while !asked.status.is_over() && (first || chrono::Utc::now().timestamp() < end) {
        if !first || !asks::past_grace(&asked, chrono::Utc::now()) {
            glib::timeout_future(READ_EVERY).await;
        }
        first = false;
        if !same_ask(&call, &asked) {
            return;
        }
        let Some(kept) = kept() else {
            set(&call, None);
            redraw(&b, &w, &act, &languages);
            return;
        };
        let (words, langs, read) = ((*w).clone(), languages.clone(), asked.clone());
        let checked = gio::spawn_blocking(move || {
            let languages: Vec<&str> = langs.iter().map(String::as_str).collect();
            let mut calls = KiffCalls {
                token: &kept.token,
                languages: &languages,
                w: &words,
            };
            asks::check(&words, &read, &mut calls)
        })
        .await
        .unwrap_or(Checked::Failed(String::new()));
        if !same_ask(&call, &asked) {
            return;
        }
        unread = match &checked {
            Checked::Failed(why) => Some(why.clone()),
            _ => None,
        };
        match checked {
            Checked::Now(fresh) if fresh.status != asked.status => {
                asked = with_phone(fresh, &asked);
                if asked.status == Status::Finishing {
                    // The yes came, however late: read on for as long as KIFF may take to say what came of it.
                    end = chrono::Utc::now().timestamp() + asks::FINISHING_SECONDS;
                }
                ended(&call, &asked);
                if said_yes(asked.status) {
                    remember_yes(&act);
                }
                redraw(&b, &w, &act, &languages);
                // The phone approved Coach's tools step, or a connection's approve: it's done here,
                // and what's read again says so (never the ask's word alone).
                if let (true, Some(done)) = (asked.status.may_be_done(), done_of(&act)) {
                    // One nobody knows of keeps its line: only a yes that was carried out is spoken for by the thing itself.
                    if asked.status == Status::Done && !stands_after_a_yes(&act) {
                        set(&call, None);
                    }
                    done();
                    if asked.status == Status::Done && stands_after_a_yes(&act) {
                        glib::timeout_future_seconds(asks::FINISHING_SECONDS as u32).await;
                        if yes_let_go(&call, &asked) {
                            redraw(&b, &w, &act, &languages);
                        }
                    }
                    return;
                }
            }
            Checked::SignedOut => {
                set(&call, None);
                redraw(&b, &w, &act, &languages);
                return;
            }
            _ => {}
        }
    }
    // Still open past its end and the grace: no answer came, by KIFF's own last word. When the last read didn't get
    // through, nobody knows, and the card says that.
    if !asked.status.is_over() && same_ask(&call, &asked) {
        if asked.status == Status::Finishing {
            // The yes came, and what it came to was never said.
            asked.status = Status::Unsure;
            set(&call, Some(HeldAsk::Asked(asked)));
            redraw(&b, &w, &act, &languages);
            // It may have been done: the page behind is read again, as when KIFF says so itself.
            if let Some(done) = done_of(&act) {
                done();
            }
            return;
        } else if let Some(why) = unread {
            set(&call, Some(HeldAsk::Unread(asked, why)));
        }
        redraw(&b, &w, &act, &languages);
    }
}

/// Whether the phone's yes to `act` stays said in the button's place until the page behind has read the thing itself: a card
/// of a chat, whose Approve came back for the seconds in between. The key names the card at its version, so a new one asks
/// anew. An act of a page of its own (a time zone) can be asked for again at once.
fn stands_after_a_yes(act: &What) -> bool {
    matches!(
        act,
        What::Card { .. } | What::Grant { .. } | What::Tools { .. }
    )
}

thread_local! {
    /// The connections whose yes came from the phone, by their grant: what was asked.
    static YESES: RefCell<HashMap<String, tafs_core::coach_lines::GrantAsk>> = RefCell::default();
    /// The Cards whose yes came from the phone, by their draft: the version that was asked. A whole job's one card is one.
    static CARD_YESES: RefCell<HashMap<String, String>> = RefCell::default();
}

/// The phone said yes: carried out, or KIFF is still taking it in.
fn said_yes(status: Status) -> bool {
    matches!(status, Status::Done | Status::Finishing)
}

fn remember_yes(act: &What) {
    match act {
        What::Grant { ask, .. } => {
            YESES.with(|y| y.borrow_mut().insert(ask.grant.clone(), ask.clone()));
        }
        What::Card { card, .. } => {
            CARD_YESES.with(|y| {
                y.borrow_mut()
                    .insert(card.draft.clone(), card.version.clone())
            });
        }
        _ => {}
    }
}

/// The version of a Card's draft that its phone said yes to, while that yes stands. KIFF has the draft as approved before Coach
/// goes on, so its card has nothing left to ask for by then, and would say "Decline" alone.
pub fn yes_on_card(draft: &str) -> Option<String> {
    let version = CARD_YESES.with(|y| y.borrow().get(draft).cloned())?;
    match now_of(&card_key_of(kept().as_ref(), draft, &version)) {
        Some(HeldAsk::Asked(a)) if said_yes(a.status) => Some(version),
        _ => None,
    }
}

/// What a connection's phone said yes to, while that yes stands ([`stands_after_a_yes`]). planque lists the grant as approved
/// before Coach goes on, so its card has nothing left to ask for by then, and would say "Decline" alone.
pub fn yes_on(grant: &str) -> Option<tafs_core::coach_lines::GrantAsk> {
    let ask = YESES.with(|y| y.borrow().get(grant).cloned())?;
    match now_of(&grant_key(kept().as_ref(), &ask)) {
        Some(HeldAsk::Asked(a)) if said_yes(a.status) => Some(ask),
        _ => None,
    }
}

/// The yes that stood, let go of: a card that still waits by then can be answered again. False where another ask has
/// taken its place.
fn yes_let_go(call: &str, asked: &asks::Asked) -> bool {
    let same = same_ask(call, asked);
    if same {
        set(call, None);
    }
    same
}

/// Check again on an ask that couldn't be read: the same one, by its id.
fn check_again(b: glib::WeakRef<gtk::Box>, w: Rc<WordBook>, act: What, languages: Vec<String>) {
    let call = call_of(&act);
    let Some(HeldAsk::Unread(asked, _)) = now_of(&call) else {
        return;
    };
    set(&call, Some(HeldAsk::Asked(asked.clone())));
    glib::spawn_future_local(wait(b, w, act, languages, asked));
}

/// Cancel on an open ask: signed by the device key with no body. Refused (it ended on the phone
/// first), the ask is read again for how.
fn cancel(b: glib::WeakRef<gtk::Box>, w: Rc<WordBook>, act: What, languages: Vec<String>) {
    let call = call_of(&act);
    let Some(HeldAsk::Asked(asked)) = now_of(&call) else {
        return;
    };
    let Some(kept) = kept().filter(asks::may_ask) else {
        return;
    };
    let (words, langs, open) = ((*w).clone(), languages.clone(), asked.clone());
    glib::spawn_future_local(async move {
        let checked = gio::spawn_blocking(move || {
            let languages: Vec<&str> = langs.iter().map(String::as_str).collect();
            let mut calls = KiffCalls {
                token: &kept.token,
                languages: &languages,
                w: &words,
            };
            match asks::cancel(&words, &kept, &open, &mut calls) {
                Checked::Failed(_) => asks::check(&words, &open, &mut calls),
                done => done,
            }
        })
        .await
        .unwrap_or(Checked::Failed(String::new()));
        if !same_ask(&call, &asked) {
            return;
        }
        match checked {
            Checked::Now(fresh) => ended(&call, &with_phone(fresh, &asked)),
            Checked::SignedOut => set(&call, None),
            Checked::Failed(_) => {}
        }
        redraw(&b, &w, &act, &languages);
    });
}

/// The ask as KIFF says it now: this computer's Cancel puts the card back as it was.
fn ended(call: &str, asked: &asks::Asked) {
    if asked.status == Status::Cancelled {
        set(call, None);
    } else {
        set(call, Some(HeldAsk::Asked(asked.clone())));
    }
}

/// KIFF's fresh answer, keeping the phone's name from the ask when the read gave none.
fn with_phone(mut fresh: asks::Asked, asked: &asks::Asked) -> asks::Asked {
    if fresh.phone_name.is_empty() {
        fresh.phone_name = asked.phone_name.clone();
    }
    fresh
}

fn same_ask(call: &str, asked: &asks::Asked) -> bool {
    matches!(now_of(call), Some(HeldAsk::Asked(a)) if a.id == asked.id)
}

fn redraw(b: &glib::WeakRef<gtk::Box>, w: &Rc<WordBook>, act: &What, languages: &[String]) {
    let drawn = DRAWN.with(|d| d.borrow().get(&call_of(act)).cloned());
    let now = drawn.and_then(|(at, act, languages)| Some((at.upgrade()?, act, languages)));
    let first = b.upgrade();
    if let Some(b) = first
        .as_ref()
        .filter(|b| now.as_ref().is_none_or(|n| n.0 != **b))
    {
        draw(b, w, act, languages);
    }
    if let Some((b, act, languages)) = now {
        draw(&b, w, &act, &languages);
        // Its lines and Cancel take more room than its button did, at the chat's foot, under the round arrow.
        crate::chat::bring_clear(&b);
        // On a page of its own, what KIFF answered may stand below the window's edge.
        if matches!(act, What::Act { .. }) {
            crate::widgets::into_view(&b);
        }
    }
}

#[cfg(test)]
mod drawn_tests {
    /// Attack: an ask ends (no answer, declined, approved) and the card goes on saying "0:00 left": its page was drawn again
    /// meanwhile, or draws nothing new when the chat hasn't changed. What becomes of any ask is drawn where it stands now.
    #[test]
    fn what_becomes_of_an_ask_is_drawn_where_it_stands_now() {
        let this = include_str!("ask_phone.rs");
        let body = |start: &str| {
            let f = &this[this.find(start).unwrap()..];
            f[..f.find("\n}\n").unwrap()].to_string()
        };
        assert!(body("\nfn draw(")
            .contains("DRAWN.with(|d| d.borrow_mut().insert(call_of(act), here))"));
        let redraw = body("\nfn redraw(");
        assert!(redraw.contains("DRAWN.with(|d| d.borrow().get(&call_of(act)).cloned())"));
        assert!(redraw.contains("draw(&b, w, &act, &languages)"));
        assert!(
            !redraw.contains("What::Card"),
            "a Card's ask is drawn as any other's"
        );
    }

    /// Attack: Approve is pressed, its button is taken away, and the page follows the keyboard to its top, away from what
    /// it just said. Whoever empties a box with the button in it lets the keyboard go first.
    #[test]
    fn the_keyboard_is_let_go_before_a_pressed_button_is_taken_away() {
        let ask = include_str!("ask_phone.rs");
        let coach = include_str!("coach.rs");
        for (at, let_go, empties) in [
            (ask, "let_go(b)", "fill(b, w, act, languages);"),
            (coach, "let_go(&self.column)", "self.column.remove(&child);"),
        ] {
            assert!(
                at.find(let_go).unwrap() < at.find(empties).unwrap(),
                "{let_go}"
            );
        }
        assert_eq!(coach.matches("self.column.remove(&child);").count(), 1);
    }
}

#[cfg(test)]
mod tools_key_tests {
    use super::*;

    fn session(tenant: &str, subject: &str) -> KeptSession {
        let mut k: KeptSession = serde_json::from_value(serde_json::json!({
            "host": "https://api.kiff.dev", "token": "t", "approval_mode": "phone",
            "expires_at": 0, "device_key": ""
        }))
        .unwrap();
        k.tenant = Some(tenant.into());
        k.subject = Some(subject.into());
        k
    }

    #[test]
    fn a_tools_ask_is_kept_per_account_and_per_batch() {
        let a = session("t1", "alice");
        let batch = r#"{"connections":[]}"#;
        assert_eq!(tools_key(Some(&a), batch), tools_key(Some(&a), batch));
        // Another account on this computer, or none signed in, never sees it.
        assert_ne!(
            tools_key(Some(&a), batch),
            tools_key(Some(&session("t2", "bob")), batch)
        );
        assert_ne!(tools_key(Some(&a), batch), tools_key(None, batch));
        // A step whose batch changed starts with nothing asked.
        assert_ne!(
            tools_key(Some(&a), batch),
            tools_key(Some(&a), r#"{"connections":[{}]}"#)
        );
    }

    #[test]
    fn a_cards_ask_is_kept_per_account_draft_and_version() {
        let card = |draft: &str, version: &str| CardAsk {
            draft: draft.into(),
            version: version.into(),
            decline: None,
            tap: Rc::new(|| {}),
        };
        let a = session("t1", "alice");
        let one = card_key(Some(&a), &card("drf_1", "v1"));
        assert_eq!(one, card_key(Some(&a), &card("drf_1", "v1")));
        assert_ne!(one, card_key(Some(&a), &card("drf_1", "v2")));
        assert_ne!(one, card_key(Some(&a), &card("drf_2", "v1")));
        assert_ne!(
            one,
            card_key(Some(&session("t2", "bob")), &card("drf_1", "v1"))
        );
        assert_ne!(one, card_key(None, &card("drf_1", "v1")));
    }

    /// Attack: a yes asked of the phone with no word of what it does, or a Card's sent before tafs
    /// cloud let it. The button sends only through the page, and a Card's only tells tafs cloud.
    #[test]
    fn the_button_never_asks_by_itself() {
        let this = include_str!("ask_phone.rs");
        let code = &this[..this.find("#[cfg(test)]").unwrap()];
        let at = code.find("\nfn send(").unwrap() + 1;
        let send = &code[at..at + code[at..].find("\n}\n").unwrap()];
        let (tap, page, asks) = (
            send.find("return (card.tap)()").unwrap(),
            send.find("crate::first_yes::before(").unwrap(),
            send.find("move || ask(").unwrap(),
        );
        assert!(tap < page && page < asks);
        assert_eq!(code.matches("ask(b, w, act, languages, None)").count(), 1);
    }

    /// Attack: nobody answers on the phone, and the card has Ask again alone: whoever doesn't want it any more has no way to
    /// say so. Decline is under the panel then, and not while the phone may still say yes.
    #[test]
    fn a_card_whose_ask_ended_with_no_yes_can_still_be_declined() {
        let this = include_str!("ask_phone.rs");
        let fill = &this[this.find("\nfn fill(").unwrap()..];
        let fill = &fill[..fill.find("\n}\n").unwrap()];
        let panel = fill.find("b.append(&panel);").unwrap();
        assert!(fill[panel..].contains("act.decline().filter(|_| shown.decline)"));
        assert_eq!(fill.matches("act.decline()").count(), 2);
    }

    /// Attack: a yes is being carried out, this app's own clock runs out first, and the page behind stays as it was though the act
    /// may be done.
    #[test]
    fn a_wait_that_runs_out_reads_the_page_again() {
        let this = include_str!("ask_phone.rs");
        let wait = &this[this.find("\nasync fn wait(").unwrap()..];
        let wait = &wait[..wait.find("\n}\n").unwrap()];
        let unsure = &wait[wait.find("asked.status = Status::Unsure;").unwrap()..];
        assert!(unsure[..unsure.find("return;").unwrap()].contains("done();"));
    }

    /// Attack: the phone said yes, and until the chat was read again the computer's card had its Approve back, for a second
    /// yes to the same card.
    #[test]
    fn a_yes_stands_until_the_chat_was_read() {
        let card = What::Card {
            card: CardAsk {
                draft: "drf_yes".into(),
                version: "v1".into(),
                decline: None,
                tap: Rc::new(|| {}),
            },
            act: None,
            done: Rc::new(|| {}),
        };
        assert!(stands_after_a_yes(&card));
        let yes = |id: &str| asks::Asked {
            id: id.into(),
            status: Status::Done,
            expires_at: "2026-12-26T02:00:00Z".into(),
            phone_name: "Pixel".into(),
            told: None,
            others: vec![],
        };
        let call = call_of(&card);
        set(&call, Some(HeldAsk::Asked(yes("ask_1"))));
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let shown = asks::shown_card(&w, now_of(&call).as_ref(), chrono::Utc::now(), None);
        assert!(shown.approved && !shown.asks && !shown.ask_again);
        // Another ask since keeps its place; the one that was answered is let go of.
        assert!(!yes_let_go(&call, &yes("ask_0")));
        assert!(now_of(&call).is_some());
        assert!(yes_let_go(&call, &yes("ask_1")));
        assert!(now_of(&call).is_none());
        // The wait itself: nothing is let go of before the page behind is read.
        let this = include_str!("ask_phone.rs");
        let wait = &this[this.find("\nasync fn wait(").unwrap()..];
        let wait = &wait[..wait.find("\n}\n").unwrap()];
        assert!(wait.contains("asked.status == Status::Done && !stands_after_a_yes(&act)"));
        assert!(wait.find("done();").unwrap() < wait.find("yes_let_go(").unwrap());
    }

    /// Attack: the phone said yes to a connection, planque lists it as approved, and for the seconds until Coach goes on its card
    /// offers "Decline" alone and says nothing of the yes.
    #[test]
    fn a_connections_yes_is_said_though_nothing_is_left_to_ask() {
        let ask = tafs_core::coach_lines::GrantAsk {
            grant: "grt_yes".into(),
            body: b"{}".to_vec(),
            route: tafs_core::coach_lines::GrantAskRoute::Approve,
        };
        YESES.with(|y| y.borrow_mut().insert(ask.grant.clone(), ask.clone()));
        assert_eq!(yes_on("grt_yes"), None, "no ask stands");
        let call = grant_key(kept().as_ref(), &ask);
        let asked = |status| {
            Some(HeldAsk::Asked(asks::Asked {
                id: "ask_1".into(),
                status,
                expires_at: "2026-12-26T02:00:00Z".into(),
                phone_name: "Pixel".into(),
                told: None,
                others: vec![],
            }))
        };
        set(&call, asked(Status::Done));
        assert_eq!(yes_on("grt_yes"), Some(ask));
        assert_eq!(yes_on("grt_other"), None);
        // Declined, or let go of once the chat was read: nothing is said of a yes.
        set(&call, asked(Status::Declined));
        assert_eq!(yes_on("grt_yes"), None);
        set(&call, None);
        assert_eq!(yes_on("grt_yes"), None);
        // The card asks for it where it has nothing else to ask.
        let coach = include_str!("coach.rs");
        let at = &coach[coach.find("\nfn connection_ask(").unwrap()..];
        assert!(at[..at.find("\n}\n").unwrap()]
            .contains("match (ask.or(stands.as_ref()), &page.source)"));
    }

    /// Attack: the same on a job's one card, which is asked as a Card: seen by hand on the signed file of v1.2.38, ten seconds of
    /// "Decline" alone after the yes, since only a connection's was remembered. And while KIFF takes the yes in.
    #[test]
    fn a_jobs_card_says_its_yes_though_nothing_is_left_to_ask() {
        let card = CardAsk {
            draft: "drf_yes".into(),
            version: "v1".into(),
            decline: None,
            tap: Rc::new(|| {}),
        };
        let call = card_key(kept().as_ref(), &card);
        let asked = |status| {
            Some(HeldAsk::Asked(asks::Asked {
                id: "ask_2".into(),
                status,
                expires_at: "2026-12-26T10:00:00Z".into(),
                phone_name: "Pixel".into(),
                told: None,
                others: vec![],
            }))
        };
        set(&call, asked(Status::Done));
        assert_eq!(yes_on_card("drf_yes"), None, "asked, and no yes heard yet");
        remember_yes(&What::Card {
            card,
            act: None,
            done: Rc::new(|| {}),
        });
        for (status, stands) in [
            (Status::Finishing, true),
            (Status::Done, true),
            (Status::Declined, false),
        ] {
            set(&call, asked(status));
            assert_eq!(yes_on_card("drf_yes").is_some(), stands, "{status:?}");
        }
        assert_eq!(yes_on_card("drf_other"), None);
        set(&call, None);
        assert_eq!(yes_on_card("drf_yes"), None);
        // Heard in one place, for each kind; and the card asks for it where it has nothing else to ask.
        let this = include_str!("ask_phone.rs");
        let wait = &this[this.find("\nasync fn wait(").unwrap()..];
        let wait = &wait[..wait.find("\n}\n").unwrap()];
        assert!(
            wait.contains("if said_yes(asked.status) {") && wait.contains("remember_yes(&act);")
        );
        let coach = include_str!("coach.rs");
        let at = &coach[coach.find("\nfn card_ask(").unwrap()..];
        assert!(at[..at.find("\n}\n").unwrap()].contains("let yes = page.cards_yes(&id)?;"));
    }

    /// Attack: the request changed while it waited, the card says to ask again to see the new one, and Ask again sends the old
    /// one, for good. It reads the card anew, and nothing is sent.
    #[test]
    fn ask_again_after_a_change_reads_the_new_request_and_sends_none() {
        let this = include_str!("ask_phone.rs");
        let send = &this[this.find("\nfn send(").unwrap()..];
        let send = &send[..send.find("\n}\n").unwrap()];
        let stale = send.find("a.status == Status::Stale").unwrap();
        let reads = stale + send[stale..].find("return done();").unwrap();
        assert!(reads < send.find("crate::first_yes::before(").unwrap());
        assert!(send[stale..reads].contains("set(&call, None);"));
    }

    /// Attack: "Open Google Calendar's sign-in again" beside "Decline", in the narrowest chat, pushes the panel past the window's
    /// edge, and its Send with it. Measured in every language that ships.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn a_cards_answers_fit_the_narrowest_chat_in_every_language() {
        use tafs_core::words::WordBook;
        // With the app's own edges on them, which are wider than the desktop's.
        crate::style::install(&gtk::gdk::Display::default().unwrap());
        let wrapped = |b: &gtk::Widget| {
            let b = b.downcast_ref::<gtk::Button>().unwrap();
            b.child().and_downcast::<gtk::Label>().unwrap().wrap_mode()
        };
        let root = WordBook::default_root();
        let mut read = 0;
        for lang in std::fs::read_dir(&root).unwrap().flatten() {
            let lang = lang.file_name().to_string_lossy().to_string();
            let Ok(w) = WordBook::load(&root, &lang) else {
                continue;
            };
            let Ok(again) = w.get(
                "coach.sign_in.open_again_app",
                &[("app", "Google Calendar")],
            ) else {
                continue;
            };
            read += 1;
            let first = w
                .get("connect.v2.sign_in_to", &[("app", "Google Calendar")])
                .unwrap();
            let decline = w.line("coach.approval.decline").unwrap();
            let server = "a1b2c3d4e5f6g7h8i9j0k1l2m3n4o5p6.lambda-url.eu-west-1.example.net";
            let own = w.get("connect.v2.sign_in_to", &[("app", server)]).unwrap();
            // Khmer's words have no spaces, and another computer's font draws them wider than this one's.
            let unspaced = "\u{1785}\u{17bc}\u{179b}".repeat(30);
            for open in [
                crate::widgets::outline(&again),
                crate::widgets::primary(&first),
                crate::widgets::primary(&own),
                crate::widgets::primary(&unspaced),
            ] {
                let row = answers(Some(open), Some(crate::widgets::outline(&decline)));
                // The refusal's own words stay whole, beside it or under it.
                assert_eq!(
                    wrapped(&row.last_child().unwrap()),
                    gtk::pango::WrapMode::Word,
                    "{lang}"
                );
                let (least, ..) = row.measure(gtk::Orientation::Horizontal, -1);
                assert!(least <= NARROWEST, "{lang}: {least} px");
            }
        }
        assert!(read >= 44, "{read} languages");
        // Two words that fit alone and not together, whatever the font: one under the other, both whole.
        let half = (1..40)
            .map(|n| "W".repeat(n))
            .find(|t| {
                let (own, ..) =
                    crate::widgets::outline(t).measure(gtk::Orientation::Horizontal, -1);
                own > NARROWEST / 2
            })
            .unwrap();
        let two = answers(
            Some(crate::widgets::primary(&half)),
            Some(crate::widgets::outline(&half)),
        );
        assert_eq!(two.orientation(), gtk::Orientation::Vertical);
        for b in [two.first_child().unwrap(), two.last_child().unwrap()] {
            assert_eq!(wrapped(&b), gtk::pango::WrapMode::Word);
        }
        // Attack: "Open Notion's sign-in again" on three lines, with room for it beside Decline.
        let again = answers(
            Some(crate::widgets::outline("Open Notion's sign-in again")),
            Some(crate::widgets::outline("Decline")),
        );
        let whole = crate::widgets::outline("Open Notion's sign-in again");
        let alone = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        alone.add_css_class("tafs-answers");
        alone.append(&whole);
        let (_, line, ..) = alone.measure(gtk::Orientation::Horizontal, -1);
        let (_, asked, ..) = again
            .first_child()
            .unwrap()
            .measure(gtk::Orientation::Horizontal, -1);
        assert_eq!(asked, line, "its natural width is its words on one line");
        // Short ones stay side by side.
        let short = answers(
            Some(crate::widgets::primary("Yes")),
            Some(crate::widgets::outline("No")),
        );
        assert_eq!(short.orientation(), gtk::Orientation::Horizontal);
    }

    /// Done by this computer's own key, an act leaves no "Approve" standing: on the time zone's page it read as if something were
    /// still to come.
    #[test]
    fn an_act_done_here_leaves_no_approve_behind() {
        let app = include_str!("ask_phone.rs");
        let here = app.split("Sent::DoneHere => {").nth(1).unwrap();
        let here = here.split("Sent::Refused(").next().unwrap();
        let gone = here.find("b.set_visible(false);").unwrap();
        assert!(gone < here.find("done();").unwrap());
    }

    /// Attack: the phone has said yes, and Approve still stands, bright, beside "Approved on {device}.": seen by hand on a change's
    /// card. A line of why it didn't go is no box, and leaves the button.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn the_button_goes_once_its_ask_stands_in_its_place() {
        let (b, slot) = (
            gtk::Button::with_label("Approve"),
            gtk::Box::new(gtk::Orientation::Vertical, 8),
        );
        in_place_of(&b, &slot);
        assert!(b.is_visible());
        let why = gtk::Label::new(Some("It didn't go."));
        slot.append(&why);
        in_place_of(&b, &slot);
        assert!(b.is_visible());
        slot.remove(&why);
        let asked = gtk::Box::new(gtk::Orientation::Vertical, 8);
        asked.set_widget_name(ACT_BOX);
        slot.append(&asked);
        in_place_of(&b, &slot);
        assert!(!b.is_visible());
    }

    /// Attack: a card couldn't be read, somebody presses Try again, and the read brings the same answer: the page isn't drawn
    /// anew, the button stays grey, and there's nothing left to press. Pressed here for real, twice.
    /// Alone, with a display: GTK takes the main loop that other tests wait on.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn try_again_can_be_pressed_again_when_nothing_new_was_read() {
        use tafs_core::words::WordBook;
        let w = Rc::new(WordBook::load(&WordBook::default_root(), "en").unwrap());
        let read = Rc::new(std::cell::Cell::new(0));
        let again: Rc<dyn Fn()> = {
            let read = read.clone();
            Rc::new(move || read.set(read.get() + 1))
        };
        let says = |b: &gtk::Box| {
            let first = b.first_child().and_downcast::<gtk::Label>().unwrap();
            first.label().to_string()
        };
        let long_ago = std::time::Instant::now() - NOT_READ_AFTER;
        let failed = Rc::new(std::cell::RefCell::new(None::<String>));
        let why: Why = {
            let failed = failed.clone();
            Rc::new(move || failed.borrow().clone())
        };
        let b = reading_box(&w, long_ago, false, why.clone(), again.clone());
        for pressed in 1..=2 {
            assert!(says(&b).starts_with("Couldn't read what to approve."));
            let button = b.last_child().and_downcast::<gtk::Button>().unwrap();
            assert!(button.is_sensitive(), "press {pressed}");
            button.emit_clicked();
            assert_eq!(read.get(), pressed);
            assert_eq!(says(&b), "Reading the request…");
            assert!(b.last_child().and_downcast::<gtk::Button>().is_none());
            // Its new minute over, with the same answer.
            reading(&b, &w, Duration::ZERO, &why, &again);
        }
        // The reason of a read that failed meanwhile is the one said: somebody offline isn't told that it's on our side.
        assert!(says(&b).ends_with(&w.line("error.on_our_side").unwrap()));
        failed.replace(Some("You're offline.".into()));
        reading(&b, &w, Duration::ZERO, &why, &again);
        assert_eq!(says(&b), "Couldn't read what to approve. You're offline.");
        // One just shown says that it reads, whatever another said before.
        assert_eq!(
            says(&reading_box(
                &w,
                std::time::Instant::now(),
                false,
                why.clone(),
                again.clone()
            )),
            "Reading the request…"
        );
        // Unless its read has failed: there's nothing to wait a minute for.
        assert_eq!(
            says(&reading_box(
                &w,
                std::time::Instant::now(),
                true,
                why,
                again
            )),
            "Couldn't read what to approve. You're offline."
        );
    }

    #[test]
    fn a_grant_ask_is_kept_per_account_grant_and_body() {
        use tafs_core::coach_lines::GrantAsk;
        let a = session("t1", "alice");
        let ask = |grant: &str, body: &str| GrantAsk {
            grant: grant.into(),
            body: body.as_bytes().to_vec(),
            route: tafs_core::coach_lines::GrantAskRoute::Approve,
        };
        let one = ask("grt_AAAAAAAAAAAAAAAA", r#"{"digest":"a"}"#);
        assert_eq!(grant_key(Some(&a), &one), grant_key(Some(&a), &one));
        // Another account, or none signed in, never sees it.
        assert_ne!(
            grant_key(Some(&a), &one),
            grant_key(Some(&session("t2", "bob")), &one)
        );
        assert_ne!(grant_key(Some(&a), &one), grant_key(None, &one));
        // Another grant, or the same grant with another digest, starts with nothing asked.
        assert_ne!(
            grant_key(Some(&a), &one),
            grant_key(Some(&a), &ask("grt_BBBBBBBBBBBBBBBB", r#"{"digest":"a"}"#))
        );
        assert_ne!(
            grant_key(Some(&a), &one),
            grant_key(Some(&a), &ask("grt_AAAAAAAAAAAAAAAA", r#"{"digest":"b"}"#))
        );
        // Its widgets are named apart from a held call's.
        let what = What::Grant {
            ask: one,
            decline: None,
            done: Rc::new(|| {}),
            fresh: None,
        };
        assert_eq!(
            what.name("held.ask-line", "coach-tools.ask-line"),
            "approval.phone-ask-line"
        );
    }

    /// Attack: a request goes to another phone with no tap on one, or to one that this computer says is likely, or as a new request.
    #[test]
    fn another_phone_is_only_ever_its_persons_tap() {
        let code = include_str!("ask_phone.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        let list =
            &code[code.find("fn others(").unwrap()..code.find("/// `button` does `does`").unwrap()];
        // The one place that sends on is a phone's own row, with what was sent before.
        assert_eq!(code.matches("Some(on.clone())").count(), 1);
        let sends = list.find("weak.clone(),").unwrap();
        assert_eq!(list.matches("weak.clone(),").count(), 1);
        assert!(list.find("row.connect_clicked").unwrap() < sends);
        assert!(list.contains("list.set_visible(false);"));
        assert!(!list.contains("sort"), "KIFF's order");
    }
}
