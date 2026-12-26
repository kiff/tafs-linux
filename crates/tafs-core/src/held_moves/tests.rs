use super::*;
use crate::held::{held, CardException};
use crate::needs_you::lines;
use crate::words::WordBook;
use chrono::Local;
use serde_json::json;

fn en() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

/// A held refund of €9,999.00 by its parameters, with KIFF's `moves` as given (none when None).
fn exception(moves: Option<Value>) -> CardException {
    let mut e = json!({
        "id": "ce_7", "proposal_id": "p7", "subject": "refunds", "action": "stripe.refund",
        "entity_id": "call_7", "title": "Refund a payment", "status": "held",
        "breaches": [{"mandate_id": "m1", "outcome": "per_action_exceeded", "quantity": "amount", "limit": 4000}],
        "parameters": {"amount": 999900}, "parameter_units": {"amount": {"unit": "EUR", "scale": 2}},
        "created_at": "2026-12-16T18:00:00Z", "expires_at": "2099-12-16T18:10:00Z", "accounting_version": 1
    });
    if let Some(m) = moves {
        e["moves"] = m;
    }
    serde_json::from_value(e).expect("a held call that reads")
}

fn kiff_read() -> Value {
    json!({"read": true, "minor": 2000, "currency": "EUR", "scale": 2, "text": "€20.00"})
}

#[test]
fn a_money_call_kiff_read_carries_kiffs_own_text() {
    assert_eq!(
        read(&kiff_read()),
        Some(HeldMoves {
            read: true,
            text: Some("€20.00".into())
        })
    );
    let call = held(&en(), &exception(Some(kiff_read())), "refunds").unwrap();
    assert_eq!(call.moves.and_then(|m| m.text).as_deref(), Some("€20.00"));
}

#[test]
fn a_money_call_kiff_couldnt_read_says_so() {
    let call = held(&en(), &exception(Some(json!({"read": false}))), "refunds").unwrap();
    assert_eq!(
        call.moves,
        Some(HeldMoves {
            read: false,
            text: None
        })
    );
}

/// Fails closed: once KIFF sends `moves`, the parameters' figure
/// never comes back by way of a shape the app can't read.
#[test]
fn moves_present_that_doesnt_read_is_unread_and_the_hold_still_reads() {
    for bad in [
        json!("€20"),
        json!({"read": "true", "minor": 2000, "currency": "EUR", "scale": 2, "text": "€20.00"}),
        json!({"read": true, "minor": 2000, "currency": "eur", "scale": 2, "text": "€20.00"}),
        json!({"read": true, "minor": -5, "currency": "EUR", "scale": 2, "text": "€20.00"}),
        json!({"read": true, "minor": 20.5, "currency": "EUR", "scale": 2, "text": "€20.00"}),
        json!({"read": true, "minor": 2000, "currency": "EUR", "scale": 2, "text": "  "}),
        json!({"read": true, "minor": 2000, "currency": "EUR", "text": "€20.00"}),
        json!({"read": true, "minor": 2000, "currency": "EURO", "scale": 2, "text": "€20.00"}),
    ] {
        assert_eq!(read(&bad), None, "{bad}");
        assert_eq!(of(&bad), Some(HeldMoves::unread()), "{bad}");
        let call = held(&en(), &exception(Some(bad.clone())), "refunds").unwrap();
        assert_eq!(call.moves, Some(HeldMoves::unread()), "{bad}");
        let c = card(Some(bad.clone()));
        assert_eq!(c.amount, None, "{bad}: no figure");
        assert_eq!(
            c.amount_unread.as_deref(),
            Some("KIFF couldn't read the amount."),
            "{bad}"
        );
        assert!(!c.sentence.contains("9,999"), "{bad}: {}", c.sentence);
    }
    let older = held(&en(), &exception(None), "refunds").unwrap();
    assert_eq!(older.moves, None, "an older KIFF: as before");
    let null = held(&en(), &exception(Some(Value::Null)), "refunds").unwrap();
    assert_eq!(null.moves, None, "a null moves: as before");
    assert!(card(Some(Value::Null)).amount.is_some());
}

#[test]
fn kiffs_text_loses_direction_characters_before_its_drawn() {
    let m = json!({"read": true, "minor": 2000, "currency": "EUR", "scale": 2, "text": "\u{202e}€20.00\u{200f}"});
    assert_eq!(read(&m).and_then(|m| m.text).as_deref(), Some("€20.00"));
}

/// The card's amount and what a screen reader says, from one held call.
fn card(moves: Option<Value>) -> crate::needs_you::CardLines {
    let w = en();
    let call = held(&w, &exception(moves), "refunds").unwrap();
    let l = lines(
        &w,
        &[call],
        &[],
        &crate::needs_you::MayAnswer::Yes,
        false,
        false,
        Local::now(),
    )
    .unwrap();
    l.cards.into_iter().next().unwrap()
}

#[test]
fn the_card_draws_kiffs_amount_and_never_the_figure_worked_out_here() {
    let worked = card(None)
        .amount
        .expect("the parameters still read as a figure");
    let c = card(Some(kiff_read()));
    assert_eq!(c.amount.as_deref(), Some("€20.00"));
    assert_eq!(c.amount_unread, None);
    assert!(c.sentence.contains("Amount: €20.00"), "{}", c.sentence);
    assert!(!c.sentence.contains(&worked), "{} has {worked}", c.sentence);
}

#[test]
fn a_card_kiff_couldnt_read_says_so_in_the_amounts_place() {
    let c = card(Some(json!({"read": false})));
    assert_eq!(c.amount, None, "no figure in its place");
    assert_eq!(
        c.amount_unread.as_deref(),
        Some("KIFF couldn't read the amount.")
    );
    assert!(
        c.sentence.contains("KIFF couldn't read the amount."),
        "{}",
        c.sentence
    );
}

#[test]
fn with_no_moves_the_card_is_as_before() {
    let c = card(None);
    assert_eq!(c.amount_unread, None);
    let amount = c.amount.expect("the figure, as before");
    assert!(amount.contains("9,999"), "{amount}");
    assert!(!c.sentence.contains("Amount:"), "{}", c.sentence);
}

#[test]
fn every_language_has_both_lines() {
    for lang in crate::words::SHIPPED {
        let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
        let said = w.get("needs_you.moves", &[("amount", "€20.00")]).unwrap();
        assert!(said.contains("€20.00"), "{lang}: {said}");
        assert!(
            !w.line("needs_you.moves_unread").unwrap().is_empty(),
            "{lang}"
        );
    }
}

/// A brief's decision on a held money call, as tafs cloud serves it.
fn decision(moves: Value) -> crate::brief::Decision {
    let v = json!({"id": "d1", "question": "Refund €20?", "answers": [{"id": "yes", "words": "Refund"}], "moves": moves});
    crate::brief::Decision::read_one(&v)
}

#[test]
fn a_brief_decision_says_kiffs_amount_and_any_other_decision_none() {
    let w = en();
    assert_eq!(
        decision(kiff_read()).amount_line(&w).unwrap(),
        Some(("Amount: €20.00".to_string(), false))
    );
    assert_eq!(
        decision(json!({"read": false})).amount_line(&w).unwrap(),
        Some(("KIFF couldn't read the amount.".to_string(), true))
    );
    let bad = decision(json!("€20"));
    assert_eq!(
        bad.amount_line(&w).unwrap(),
        Some(("KIFF couldn't read the amount.".to_string(), true)),
        "fails closed"
    );
    assert_eq!(
        bad.question, "Refund €20?",
        "a moves that doesn't read never fails the decision"
    );
    assert_eq!(decision(Value::Null).amount_line(&w).unwrap(), None);
    let plain = crate::brief::Decision::read_one(
        &json!({"id": "d2", "question": "Pause it?", "answers": [{"id": "yes", "words": "Pause"}]}),
    );
    assert_eq!(plain.amount_line(&w).unwrap(), None);
}

/// The same refund, with a breach that declares its unit, so the app's own money line can be
/// built from the parameters ("€9,999.00 is over the €40.00 limit for one call").
fn exception_with_unit(moves: Option<Value>) -> CardException {
    let mut e = exception(moves);
    e.breaches[0].unit = Some("EUR".into());
    e.breaches[0].scale = Some(2);
    e
}

/// The reason line is KIFF's words: no figure is built here from the parameters, with moves or
/// without. Once KIFF sends `moves`, in any shape, the notification builds none either.
#[test]
fn the_reason_line_builds_no_figure_once_kiff_sends_its_moves() {
    let w = en();
    let older = held(&w, &exception_with_unit(None), "refunds").unwrap();
    assert!(!older.reason.contains("9,999"), "{}", older.reason);
    for moves in [kiff_read(), json!({"read": false}), json!("€20")] {
        let call = held(&w, &exception_with_unit(Some(moves.clone())), "refunds").unwrap();
        assert!(!call.reason.contains("9,999"), "{moves}: {}", call.reason);
        assert!(!call.reason.is_empty(), "{moves}: a reason is still said");
        let alert = crate::hold_alert::lines(
            &w,
            &exception_with_unit(Some(moves.clone())),
            None,
            &chrono::Utc::now(),
        )
        .unwrap();
        assert!(!alert.body.contains("9,999"), "{moves}: {}", alert.body);
    }
    let read = crate::hold_alert::lines(
        &w,
        &exception_with_unit(Some(kiff_read())),
        None,
        &chrono::Utc::now(),
    )
    .unwrap();
    assert!(
        read.body.contains("€20.00"),
        "KIFF's own amount: {}",
        read.body
    );
    let unread = crate::hold_alert::lines(
        &w,
        &exception_with_unit(Some(json!({"read": false}))),
        None,
        &chrono::Utc::now(),
    )
    .unwrap();
    assert!(
        unread.body.contains("KIFF couldn't read the amount."),
        "{}",
        unread.body
    );
    let null = held(&w, &exception_with_unit(Some(Value::Null)), "refunds").unwrap();
    assert!(
        !null.reason.contains("9,999"),
        "a null moves: KIFF's words, no figure"
    );
    let before =
        crate::hold_alert::lines(&w, &exception_with_unit(None), None, &chrono::Utc::now())
            .unwrap();
    assert!(
        before.body.contains("9,999"),
        "an older KIFF: {}",
        before.body
    );
}
