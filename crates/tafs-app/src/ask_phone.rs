//! A held call's Approve once asked of the phone, while this computer can't approve
//! (design/2026-12-15-computer-asks-phone.md, the computer's screen): the ask names the hold with
//! no body, signed by the device key with nothing asked of the person, since it grants nothing. The
//! phone reads the hold itself and signs its own answer. The card shows who it went to and the time
//! left, with Cancel; once it ends, how (`asks::shown`), with Ask again after a decline or no
//! answer.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};
use tafs_core::asks::{self, Checked, HeldAsk, Sent, Status};
use tafs_core::needs_you::PhoneAsk;
use tafs_core::session::KeptSession;
use tafs_core::signed::Act;
use tafs_core::signin::Answer;
use tafs_core::words::WordBook;

thread_local! {
    /// Each held call's ask, by its KIFF id, kept across Needs you's redraws.
    static ASKS: RefCell<HashMap<String, HeldAsk>> = RefCell::default();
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

/// What this computer asks its phone for: a held call's Approve once, or Coach's tools batch
/// (`CoachTools::phone_batch`), with the step's Give and what's done once the phone approved it.
#[derive(Clone)]
pub enum What {
    Held(PhoneAsk),
    Tools {
        batch: String,
        give: String,
        done: Rc<dyn Fn()>,
    },
}

impl What {
    /// The words of the button that asks.
    fn asks_words(&self, w: &WordBook) -> String {
        match self {
            What::Held(_) => w.line("needs_you.approve_once").unwrap_or_default(),
            What::Tools { give, .. } => give.clone(),
        }
    }

    /// A widget's name: the held call's, or the tools step's.
    fn name(&self, held: &'static str, tools: &'static str) -> &'static str {
        match self {
            What::Held(_) => held,
            What::Tools { .. } => tools,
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
    }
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
    };
    if let Some(line) = &shown.line {
        let l = crate::widgets::text(line, 13, if shown.cancel { 600 } else { 400 }, &[]);
        l.set_widget_name(act.name("held.ask-line", "coach-tools.ask-line"));
        b.append(&l);
    }
    if let (Some(wait), Some(HeldAsk::Asked(asked))) = (&shown.wait, &ask) {
        let l = crate::widgets::text(wait, 13, 400, &["tafs-soft"]);
        l.set_widget_name(act.name("held.ask-wait-left", "coach-tools.ask-wait-left"));
        b.append(&l);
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
    if shown.cancel {
        let c = crate::widgets::outline(&w.line("common.cancel").unwrap_or_default());
        c.set_widget_name(act.name("held.ask-cancel", "coach-tools.ask-cancel"));
        let (weak, w2, act2, langs) = (b.downgrade(), w.clone(), act.clone(), languages.to_vec());
        c.connect_clicked(move |c| {
            c.set_sensitive(false);
            cancel(weak.clone(), w2.clone(), act2.clone(), langs.clone());
        });
        b.append(&c);
        return;
    }
    if shown.asks || shown.ask_again {
        let label = if shown.ask_again {
            w.line("approval.ask_again").unwrap_or_default()
        } else {
            act.asks_words(w)
        };
        let a = crate::widgets::outline(&label);
        a.set_widget_name(if shown.ask_again {
            act.name("held.ask-again", "coach-tools.ask-again")
        } else {
            act.name("approval.on-phone", "coach-tools.give")
        });
        a.set_sensitive(!shown.busy);
        let (weak, w2, act2, langs) = (b.downgrade(), w.clone(), act.clone(), languages.to_vec());
        a.connect_clicked(move |_| send(weak.clone(), w2.clone(), act2.clone(), langs.clone()));
        b.append(&a);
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

    fn signed_at(&mut self) -> String {
        crate::key_approval::signed_at()
    }
}

fn kept() -> Option<KeptSession> {
    crate::store::load(chrono::Utc::now().timestamp())
}

/// "Approve once", or Ask again: the act sent to KIFF as an ask, then waited on.
fn send(b: glib::WeakRef<gtk::Box>, w: Rc<WordBook>, act: What, languages: Vec<String>) {
    let call = call_of(&act);
    if matches!(now_of(&call), Some(HeldAsk::Sending)) {
        return;
    }
    let Some(kept) = kept().filter(asks::may_ask) else {
        return;
    };
    set(&call, Some(HeldAsk::Sending));
    redraw(&b, &w, &act, &languages);
    let (words, langs) = ((*w).clone(), languages.clone());
    // The ask's request, owned for the blocking call: a held call's act, or the tools batch.
    let (act2, batch) = match &act {
        What::Held(held) => (Some(held.clone()), None),
        What::Tools { batch, .. } => (None, Some(batch.clone())),
    };
    glib::spawn_future_local(async move {
        let sent = gio::spawn_blocking(move || {
            let languages: Vec<&str> = langs.iter().map(String::as_str).collect();
            let mut calls = KiffCalls {
                token: &kept.token,
                languages: &languages,
                w: &words,
            };
            match (act2, batch) {
                (Some(act2), _) => asks::ask(&words, &kept, act2.act(), &mut calls),
                (None, Some(batch)) => asks::ask_batch(&words, &kept, batch.as_bytes(), &mut calls),
                (None, None) => Sent::NotAsked,
            }
        })
        .await
        .unwrap_or(Sent::NotAsked);
        match sent {
            Sent::Asked(asked) => {
                set(&call, Some(HeldAsk::Asked(asked.clone())));
                redraw(&b, &w, &act, &languages);
                wait(b, w, act, languages, asked).await;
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
            }
        }
    });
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
    let end = chrono::DateTime::parse_from_rfc3339(&asked.expires_at)
        .map(|e| e.timestamp())
        .unwrap_or_else(|_| chrono::Utc::now().timestamp())
        .min(chrono::Utc::now().timestamp() + 5 * 60);
    while !asked.status.is_over() && chrono::Utc::now().timestamp() < end + asks::GRACE_SECONDS {
        glib::timeout_future(READ_EVERY).await;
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
        match checked {
            Checked::Now(fresh) if fresh.status != asked.status => {
                asked = with_phone(fresh, &asked);
                ended(&call, &asked);
                redraw(&b, &w, &act, &languages);
                // The phone approved Coach's tools step: it's done here.
                if let (Status::Done, What::Tools { done, .. }) = (asked.status, &act) {
                    set(&call, None);
                    done();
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
    // Still open by the last read past its end and the grace (the reads failed, or KIFF hadn't
    // said): drawn again, so the card says no answer came and its countdown stops.
    if !asked.status.is_over() && same_ask(&call, &asked) {
        redraw(&b, &w, &act, &languages);
    }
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
    if let Some(b) = b.upgrade() {
        draw(&b, w, act, languages);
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
}
