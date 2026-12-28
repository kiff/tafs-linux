//! What stands where an approval's button would while this computer can't approve
//! (`ApprovalSetupView.swift` › `ApprovalGate`, `ApprovalNotReady`). It never can: it has no
//! Face ID or Touch ID (`tafs_core::approval::THIS_COMPUTER`), so signed in with KIFF the
//! words stand in the button's place; the sample, which signs nothing, keeps the button, and its
//! tap says it isn't in the sample.

use gtk::prelude::*;
use tafs_core::approval::{self, Gate, NotReady};
use tafs_core::security_key::words;
use tafs_core::sidebar::Mode;
use tafs_core::words::WordBook;

use crate::widgets::{outline, text};

/// `ApprovalNotReady`: the state's line (14, ink), the new face or fingerprint note (12, dim)
/// where it applies, and Check again unless the device can never approve. Open Settings isn't
/// drawn: it opens tafs' own iOS settings, which this computer has none of. This computer's
/// state has neither, so in practice it's the line alone.
pub fn not_ready(n: &NotReady) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_hexpand(true);
    let line = text(&n.line, 14, 400, &["tafs-ink"]);
    line.set_widget_name("approvalNotReady");
    b.append(&line);
    if let Some(note) = &n.note {
        b.append(&text(note, 12, 400, &["tafs-dim"]));
    }
    if let Some(again) = &n.check_again {
        // Reading this computer again can't change it: there, and nothing more.
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.append(&outline(again));
        b.append(&row);
    }
    b
}

/// What this computer can't do, and where on the phone it's done. A line, and no button: "Approve on your phone instead" stood here
/// and only put the words away, while its person took it for a request that had gone to their phone.
pub fn cant_here(w: &WordBook, refused: &gtk::Box, place: &str) {
    while let Some(c) = refused.first_child() {
        refused.remove(&c);
    }
    if let Ok(n) = approval::not_ready(w, approval::THIS_COMPUTER, None) {
        refused.append(&not_ready(&n));
    }
    refused.append(&where_on_the_phone(tafs_core::asks::done_on_the_phone(
        w, place,
    )));
    refused.set_visible(true);
}

fn where_on_the_phone(line: Option<String>) -> gtk::Label {
    let l = text(line.as_deref().unwrap_or_default(), 13, 400, &["tafs-soft"]);
    l.set_visible(line.is_some());
    l.set_widget_name("approval.where-on-phone");
    l
}

/// `ApprovalGate`: the button, or while this device can't approve, why in its place.
pub fn gate(w: &WordBook, mode: Mode, button: &impl IsA<gtk::Widget>) -> gtk::Widget {
    match approval::gate(w, mode, approval::THIS_COMPUTER) {
        Ok(Gate::NotReady(n)) => not_ready(&n).upcast(),
        _ => crate::internet::held(w, button).upcast(),
    }
}

/// Where the can't-approve words go once a tap would have signed: hidden until then.
pub fn refusal_slot() -> gtk::Box {
    let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    slot.set_widget_name("cantSign");
    slot.set_visible(false);
    slot
}

/// What's read again once an act went, by the key here or on the phone. Every caller says it: with none, the screen would go on
/// showing the state before, with the same button to press again.
pub type Then = std::rc::Rc<dyn Fn()>;

/// Home read again, and every screen drawn from it.
pub fn home() -> Then {
    std::rc::Rc::new(crate::shell::reread_home)
}

/// The tap that would sign `act` (`tafs_core::signed::tap`): this computer sends nothing, and
/// `slot` says it can't approve here. In the sample, which signs nothing, `slot` says it isn't in
/// the sample (`sample.not_in_sample`).
///
/// With this computer's security key on (`key_approval`), signed in with a session that approves
/// with it, the tap asks the key instead, and `slot` says why when KIFF or the key refused.
pub fn refuse(w: &WordBook, mode: Mode, act: &tafs_core::signed::Act, slot: &gtk::Box, then: Then) {
    refuse_as(w, mode, act, None, slot, then)
}

/// `refuse`, with the act named as the iPad names it to Face ID (`what`: "Sign the iPad out of
/// your account"): the security key's sheet says it in its lead.
pub fn refuse_as(
    w: &WordBook,
    mode: Mode,
    act: &tafs_core::signed::Act,
    what: Option<String>,
    slot: &gtk::Box,
    then: Then,
) {
    refuse_then(w, mode, act, what, vec![], slot, then)
}

/// `refuse_as`, revoking `cards` at KIFF once the key approved and before the act goes: a taf
/// removed for good (`AppModel.removeTaf`). `then` once the act went: what's shown is read again.
pub fn refuse_then(
    w: &WordBook,
    mode: Mode,
    act: &tafs_core::signed::Act,
    what: Option<String>,
    cards: Vec<String>,
    slot: &gtk::Box,
    then: Then,
) {
    while let Some(c) = slot.first_child() {
        slot.remove(&c);
    }
    if mode == Mode::Kiff {
        let kept = crate::store::load(chrono::Utc::now().timestamp());
        // Approved with the key (the act's own request or answer), or, for Disconnect and Clear,
        // the key's touch and PIN and then the device key at planque (the owner's rule: never on the
        // device key alone).
        let approves = crate::key_approval::can_approve(kept.as_ref(), act);
        let ends = crate::key_approval::can_end(kept.as_ref(), act);
        // Raise the limit and Decline: the key's touch and PIN, then the device key, every time.
        let signs = crate::key_approval::can_sign(kept.as_ref(), act);
        if let (true, Some(kept)) = (approves || ends || signs, kept) {
            let (slot2, then) = (slot.clone(), then.clone());
            let languages =
                tafs_core::language::screen_languages(&tafs_core::language::preferred_from_env());
            let done: crate::key_approval::Approved =
                std::rc::Rc::new(move |outcome| match outcome {
                    Some(Err(why)) => {
                        slot2.append(&text(&why, 13, 400, &["tafs-no"]));
                        slot2.set_visible(true);
                    }
                    Some(Ok(())) => {
                        slot2.set_visible(false);
                        then();
                    }
                    None => slot2.set_visible(false),
                });
            let what = what.or_else(|| act.own_prompt(w));
            let w = std::rc::Rc::new(w.clone());
            if approves {
                crate::key_approval::approve(
                    w,
                    slot,
                    kept,
                    languages,
                    act,
                    what.as_deref(),
                    cards.clone(),
                    done,
                );
            } else if signs {
                crate::key_approval::sign_with_presence(
                    w,
                    slot,
                    kept,
                    languages,
                    act,
                    what.as_deref(),
                    vec![],
                    done,
                );
            } else {
                crate::key_approval::end_with_presence(
                    w,
                    slot,
                    kept,
                    languages,
                    act,
                    what.as_deref(),
                    done,
                );
            }
            return;
        }
    }
    // This computer can't sign it. The phone is asked for it, whatever it is: KIFF says whether it may be, and how else it's
    // done. Only where there's no phone to ask, or nothing to ask it with, does the line below stand.
    if mode == Mode::Kiff {
        let languages =
            tafs_core::language::screen_languages(&tafs_core::language::preferred_from_env())
                .iter()
                .map(|l| l.to_string())
                .collect();
        let w = std::rc::Rc::new(w.clone());
        if let Some(asked) = crate::ask_phone::act_box(&w, act, !cards.is_empty(), then, languages)
        {
            slot.append(&asked);
            slot.set_visible(true);
            crate::widgets::into_view(slot);
            return;
        }
    }
    match tafs_core::signed::tap(w, mode, act) {
        Ok(Some(n)) => {
            slot.append(&not_ready(&n));
            // With the key on, signed in with KIFF: no key with this computer says what one is,
            // and wherever this computer can't approve (no key, or an act only the phone does),
            // where on the phone it's done. Nothing is handed over: the act
            // is done again there.
            if tafs_core::passkey::ENABLED && mode == Mode::Kiff {
                let kept = crate::store::load(chrono::Utc::now().timestamp());
                let has_key = kept.as_ref().is_some_and(|k| k.security_key.is_some());
                if let (false, Ok(line)) = (has_key, words::none_paired(w)) {
                    slot.append(&text(&line, 12, 400, &["tafs-dim"]));
                }
                slot.append(&where_on_the_phone(tafs_core::asks::on_the_phone(w, act)));
            }
            slot.set_visible(true);
            // Measured as it was added, a wrapped line can keep a one-line height: every part of
            // it is measured again once drawn (an idle came too soon in a door's sheet), so the
            // sheet or screen around it makes room.
            let slot = slot.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(150), move || {
                fn resize(w: &gtk::Widget) {
                    w.queue_resize();
                    let mut c = w.first_child();
                    while let Some(child) = c {
                        resize(&child);
                        c = child.next_sibling();
                    }
                }
                resize(slot.upcast_ref());
                crate::widgets::into_view(&slot);
            });
        }
        _ => slot.set_visible(false),
    }
}

#[cfg(test)]
mod on_the_phone {
    /// Attack: a person presses "Approve on your phone instead" and waits for their phone, while the button only put its own words
    /// away. In the sheet that asks for a key's PIN it's Cancel under another name, and that's what it does there.
    #[test]
    fn no_button_says_approve_on_your_phone_and_asks_nothing() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for file in std::fs::read_dir(src).unwrap() {
            let path = file.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name == "pin_sheet.rs" || name == "approval.rs" {
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap();
            assert!(!code.contains("words::on_phone("), "{name}");
        }
        let own = include_str!("approval.rs");
        let own = &own[..own.find("mod on_the_phone").unwrap()];
        assert!(!own.contains("words::on_phone("));
        assert!(own.contains("tafs_core::asks::on_the_phone(w, act)"));
    }

    /// Attack: this computer says that it can't, and leaves its person to look for the place, in some language.
    #[test]
    fn where_its_done_is_said_in_every_language() {
        use tafs_core::words::{WordBook, SHIPPED};
        for lang in SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            for place in ["connect.apps.title", "needs_you.title"] {
                let line = tafs_core::asks::done_on_the_phone(&w, place).unwrap();
                assert!(line.contains(&w.line(place).unwrap()), "{lang}: {line}");
            }
        }
    }
}
