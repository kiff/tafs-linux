//! A hold is approved only as it's shown: every row of tafs's shared held-shown table
//! (`vectors/held-shown.json`), the one the Mac, the iPhone and Android read, comes out on Linux
//! as it says. KIFF's words on one line in lists and with their breaks on the card, else the
//! outcome's shared words, and Approve once only where KIFF allows it and everything was read.

use chrono::Local;
use serde_json::Value;
use tafs_core::held::{held, outcome_text, read_held_each, reason_breach, shown};
use tafs_core::needs_you::{lines, MayAnswer};
use tafs_core::words::WordBook;

fn shared(path: &str) -> Value {
    let full = format!("{}/../../shared/{path}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_slice(&std::fs::read(&full).unwrap_or_else(|e| panic!("{full}: {e}"))).unwrap()
}

/// The row's hold as KIFF's list serves it: KIFF always sends what the hold is on (`entity_id`),
/// its state (`status`) and when it lapses (`expires_at`, null for none), which Linux reads as
/// required, so a row that leaves them out gets them; nothing the row says changes.
fn served(hold: &Value) -> Value {
    let mut hold = hold.clone();
    let o = hold.as_object_mut().unwrap();
    o.entry("entity_id").or_insert("call_1".into());
    o.entry("status").or_insert("held".into());
    o.entry("expires_at").or_insert(Value::Null);
    hold
}

#[test]
fn every_row_of_the_shared_held_shown_table_draws_as_it_says() {
    let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
    let table = shared("vectors/held-shown.json");
    let rows = table["rows"].as_array().unwrap();
    assert!(rows.len() >= 13, "the table holds every row");
    for row in rows {
        check(&w, row);
    }
}

/// What the shared table's B1h and B2h don't hold, kept here: a soft hyphen inside real words is
/// drawn as sent, and the tag range's first character, U+E0000, draws nothing as its last does.
#[test]
fn a_soft_hyphen_in_words_is_drawn_and_the_tag_range_starts_at_e0000() {
    let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
    let row = |id: &str, why: &str, expect: Value| {
        serde_json::json!({
            "id": id,
            "hold": {"id": format!("ce_{id}"), "subject": "setup-acme", "action": "taf_results",
                "created_at": "2026-10-30T22:50:00Z", "can_approve_once": true,
                "breaches": [{"outcome": "limit_reached", "quantity": "count", "limit": 20, "used": 20, "draw": 1, "window": "calendar_day"}],
                "reason_text": why},
            "expect": expect,
        })
    };
    for r in [
        row(
            "tag_start",
            "\u{E0000} \u{E007F}",
            serde_json::json!({"outcome": "limit_reached", "approve_once": false}),
        ),
        row(
            "soft_hyphen",
            "Soft\u{00AD}ware",
            serde_json::json!({"reason": "Soft\u{00AD}ware", "approve_once": true}),
        ),
    ] {
        check(&w, &r);
    }
}

fn check(w: &WordBook, row: &Value) {
    {
        let id = row["id"].as_str().unwrap();
        let body = serde_json::json!({ "exceptions": [served(&row["hold"])] }).to_string();
        let read = read_held_each(body.as_bytes()).unwrap();
        assert!(
            read.unread == 0 && read.calls.len() == 1,
            "{id}: the hold reads"
        );
        let hold = &read.calls[0];
        let call = held(w, hold, "Acme").unwrap();
        // The card as Needs you draws it.
        let card = lines(
            w,
            std::slice::from_ref(&call),
            &[],
            &MayAnswer::Yes,
            false,
            false,
            Local::now(),
        )
        .unwrap()
        .cards
        .remove(0);
        let expect = &row["expect"];
        if let Some(reason) = expect["reason"].as_str() {
            assert_eq!(call.reason, reason, "{id}: one line");
            assert_eq!(card.reason_line, reason, "{id}: the dial's line");
        }
        if let Some(lines) = expect["reason_lines"]
            .as_str()
            .or(expect["reason"].as_str())
        {
            assert_eq!(card.reason, lines, "{id}: the card");
        }
        if let Some(outcome) = expect["outcome"].as_str() {
            // No words of KIFF's to draw: the outcome's shared words, "Outside the Card" for none.
            assert!(
                shown(hold.reason_text.as_deref()).is_none(),
                "{id}: no reason of KIFF's read"
            );
            assert_eq!(
                reason_breach(hold).map_or("", |b| b.outcome.as_str()),
                outcome,
                "{id}: outcome"
            );
            let words = outcome_text(w, (!outcome.is_empty()).then_some(outcome)).unwrap();
            assert!(
                call.reason == words && card.reason == words,
                "{id}: drawn in the shared words"
            );
        }
        assert_eq!(
            call.approvable_once,
            expect["approve_once"].as_bool().unwrap(),
            "{id}: approve once"
        );
    }
}
