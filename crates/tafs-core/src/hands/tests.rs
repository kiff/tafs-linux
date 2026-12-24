use serde_json::{json, Value};

use super::*;

fn en() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

fn turn(since: &str) -> Value {
    json!({"grant": "grt_1", "hand": "hh_1", "site": "shop.example.com", "ask": "Pass the check",
        "since": since, "expires": "2026-12-16T09:10:00Z", "taf": {"id": "taf_1", "name": "Orders"},
        "words": {"title": "Your turn on shop.example.com", "ask": "“Pass the check”",
            "until": "Until 10:10", "open": "Open", "not_now": "Not now"}})
}

fn send(since: &str) -> Value {
    json!({"kind": "send", "grant": "grt_1", "hand": "hh_1", "to": "desk.example.com",
        "site": "desk.example.com", "since": since, "expires": "2026-12-16T09:10:00Z",
        "taf": {"id": "taf_1", "name": "Desk replies"},
        "words": {"title": "Send to desk.example.com?", "line": "Desk replies wants to send this.",
            "until": "Until 10:10", "open": "Open", "not_now": "Not now"}})
}

fn notice() -> Value {
    json!({"kind": "send_not_shown", "grant": "grt_2", "hand": "hh_2", "to": "desk.example.com",
        "since": "2026-12-16T09:01:00Z", "expires": "2026-12-16T09:11:00Z",
        "taf": {"id": "taf_1", "name": "Desk replies"},
        "words": {"title": "Not sent", "line": "It couldn't be shown, so it wasn't sent.", "ok": "OK"}})
}

fn with(mut v: Value, path: &[&str], to: Option<Value>) -> Value {
    let (last, parents) = path.split_last().unwrap();
    let mut o = &mut v;
    for p in parents {
        o = o.get_mut(*p).unwrap();
    }
    let o = o.as_object_mut().unwrap();
    match to {
        Some(t) => o.insert(last.to_string(), t),
        None => o.remove(*last),
    };
    v
}

#[test]
fn a_turn_reads_in_tafs_clouds_words_and_order() {
    let home = json!({"your_turns": [turn("2026-12-16T09:02:00Z"), with(turn("2026-12-16T09:00:00Z"), &["hand"], Some(json!("hh_0")))]});
    let turns = your_turns(&home);
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[1].hand, "hh_0");
    let t = &turns[0];
    assert_eq!(
        (t.grant.as_str(), t.hand.as_str(), t.site.as_str()),
        ("grt_1", "hh_1", "shop.example.com")
    );
    assert_eq!(
        (t.taf_id.as_str(), t.taf_name.as_str()),
        ("taf_1", "Orders")
    );
    assert_eq!(
        t.words,
        YourTurnWords {
            title: "Your turn on shop.example.com".into(),
            ask: "“Pass the check”".into(),
            until: "Until 10:10".into(),
            open: "Open".into(),
            not_now: "Not now".into()
        }
    );
}

#[test]
fn none_null_or_not_a_list_is_none() {
    for home in [
        json!({}),
        json!({"your_turns": null, "held_sends": null}),
        json!({"your_turns": {"grant": "g"}, "held_sends": "x"}),
        json!([1]),
    ] {
        assert!(your_turns(&home).is_empty());
        assert!(held_sends(&home).is_empty());
    }
}

#[test]
fn a_turn_with_no_words_to_draw_is_left_out() {
    let cases: Vec<(&[&str], Option<Value>)> = vec![
        (&["grant"], None),
        (&["hand"], Some(json!("hh 1/../x"))),
        (&["words", "title"], Some(json!("  "))),
        (&["words", "open"], None),
        (&["words", "not_now"], None),
        (&["taf"], None),
        (&["taf", "id"], Some(json!(""))),
        (&["words"], Some(json!("Open"))),
    ];
    for (path, to) in cases {
        let home = json!({"your_turns": [with(turn("2026-12-16T09:00:00Z"), path, to.clone()), turn("2026-12-16T09:01:00Z")]});
        assert_eq!(your_turns(&home).len(), 1, "{path:?} → {to:?}");
    }
}

/// Attack: tafs cloud lists what waits newest first, and this app sorts it again, so what has just come stands last.
#[test]
fn they_stand_in_tafs_clouds_order_and_at_most_twenty() {
    let at = |i: u32| format!("2026-12-16T09:{i:02}:00Z");
    // An order no clock gives, so a sort of any kind shows.
    let order: Vec<u32> = [24, 3, 17].into_iter().chain((0..25).rev()).collect();
    let served: Vec<String> = order.iter().map(|i| at(*i)).collect();
    let turns: Vec<Value> = served.iter().map(|t| turn(t)).collect();
    let turns = your_turns(&json!({"your_turns": turns}));
    let sends: Vec<Value> = served.iter().map(|t| send(t)).collect();
    let sends = held_sends(&json!({"held_sends": sends}));
    assert_eq!((turns.len(), sends.len()), (MAX, MAX));
    assert!(turns.iter().zip(&served).all(|(t, at)| &t.since == at));
    assert!(sends.iter().zip(&served).all(|(s, at)| &s.since == at));
}

#[test]
fn a_held_send_and_a_notice_read_with_their_own_words() {
    let sends = held_sends(&json!({"held_sends": [send("2026-12-16T09:00:00Z"), notice()]}));
    assert_eq!(sends.len(), 2);
    let (s, n) = (&sends[0], &sends[1]);
    assert!(s.can_send() && !n.can_send());
    assert_eq!(
        (s.to.as_str(), s.taf_name.as_str()),
        ("desk.example.com", "Desk replies")
    );
    assert_eq!(s.words.open.as_deref(), Some("Open"));
    assert_eq!(s.words.not_now.as_deref(), Some("Not now"));
    assert_eq!(s.words.ok, None);
    assert_eq!(n.kind, HeldSendKind::NotShown);
    assert_eq!(n.words.ok.as_deref(), Some("OK"));
    assert_eq!(
        (n.words.open.clone(), n.words.not_now.clone()),
        (None, None)
    );
}

#[test]
fn a_malformed_send_is_left_out() {
    let cases: Vec<(&[&str], Option<Value>)> = vec![
        (&["kind"], Some(json!("turn"))),
        (&["kind"], Some(json!("something_new"))),
        (&["grant"], None),
        (&["hand"], Some(json!("hh 1/../x"))),
        (&["to"], Some(json!("https://desk.example.com/path"))),
        (&["to"], Some(json!(""))),
        (&["to"], Some(json!("localhost"))),
        (&["since"], None),
        (&["words", "open"], None),
        (&["words", "not_now"], None),
        (&["words", "title"], None),
        (&["words", "line"], Some(json!(" "))),
        (&["taf"], None),
    ];
    for (path, to) in cases {
        let home = json!({"held_sends": [with(send("2026-12-16T09:00:00Z"), path, to.clone()), send("2026-12-16T09:01:00Z")]});
        assert_eq!(held_sends(&home).len(), 1, "{path:?} → {to:?}");
    }
}

#[test]
fn a_notice_without_its_ok_is_left_out() {
    let home = json!({"held_sends": [with(notice(), &["words", "ok"], None)]});
    assert!(held_sends(&home).is_empty());
}

#[test]
fn each_ask_goes_to_its_hand_on_its_grant() {
    assert_eq!(
        view_path("t_1", "grt_1", "hh_1").unwrap(),
        "/v1/accounts/t_1/grants/grt_1/hands/hh_1/view"
    );
    assert_eq!(
        decline_path("t_1", "grt_1", "hh_1").unwrap(),
        "/v1/accounts/t_1/grants/grt_1/hands/hh_1/decline"
    );
    assert_eq!(
        view_path("t 1", "grt/1", "hh?1").unwrap(),
        "/v1/accounts/t%201/grants/grt%2F1/hands/hh%3F1/view"
    );
    for (t, g, h) in [
        ("t", "..", "hh"),
        ("t", "g", "."),
        ("t", "", "hh"),
        ("", "g", "hh"),
    ] {
        assert_eq!(view_path(t, g, h), None, "{t}/{g}/{h}");
        assert_eq!(decline_path(t, g, h), None);
    }
}

/// Not now and OK sign planque's decline for the one hand they're on, as Home listed it for this
/// account, and nothing for a hand Home doesn't list: another account's, another connection's,
/// or one already gone.
#[test]
fn not_now_and_ok_decline_only_a_hand_home_lists_for_this_account() {
    let home = json!({"your_turns": [turn("2026-12-16T09:00:00Z")], "held_sends": [notice()]});
    let (turns, sends) = (your_turns(&home), held_sends(&home));
    assert_eq!(
        decline(&turns, &sends, "grt_1", "hh_1"),
        Some(crate::planque::Safe::Decline("grt_1", "hh_1"))
    );
    assert_eq!(
        decline(&turns, &sends, "grt_2", "hh_2"),
        Some(crate::planque::Safe::Decline("grt_2", "hh_2"))
    );
    assert_eq!(
        decline(&turns, &sends, "grt_1", "hh_1")
            .unwrap()
            .path("t_1"),
        decline_path("t_1", "grt_1", "hh_1").unwrap()
    );
    for (g, h) in [
        ("grt_1", "hh_2"),
        ("grt_2", "hh_1"),
        ("grt_9", "hh_9"),
        ("", ""),
    ] {
        assert_eq!(decline(&turns, &sends, g, h), None, "{g}/{h}");
    }
    assert_eq!(decline(&[], &[], "grt_1", "hh_1"), None);
    // A hand whose ids can't be a path isn't signed for, even if one were listed.
    let mut odd = turns[0].clone();
    odd.hand = "..".into();
    assert_eq!(decline(&[odd], &[], "grt_1", ".."), None);
}

#[test]
fn open_and_not_now_sign_an_empty_object() {
    assert_eq!(EMPTY, b"{}");
}

/// Send it is on planque's own view (d-2026-12-08-planque714-merged): this computer's asks are Open
/// and Not now, and nothing here builds a send's path or body, or reads its answer.
#[test]
fn this_computer_has_no_way_to_ask_planque_to_send_a_held_request() {
    let src = include_str!("../hands.rs");
    for gone in [
        "hand, \"send\")",
        "fn send_path",
        "fn send_body",
        "fn read_send(",
        "HeldSendAnswer",
        "HeldSendEnd",
    ] {
        assert!(!src.contains(gone), "hands.rs has {gone}");
    }
}

fn view() -> Value {
    json!({"view": "https://planque.kiff.dev/browser/view/tok_1", "expires": "2026-12-16T09:10:00Z",
        "site": "desk.example.com", "kind": "send", "digest": "sha256:ab12", "method": "POST",
        "origin": "https://desk.example.com", "to": "desk.example.com", "path": "/api/replies",
        "fields": [{"name": "body", "value": "Thanks, it's on its way."},
            {"name": "token", "masked": true, "length": 40, "last4": "9f3a", "value": "never-kept"}],
        "query": [{"name": "draft", "value": "0"}, {"value": "no name"}]})
}

fn body(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

#[test]
fn a_held_sends_view_reads_what_it_would_send() {
    let Opened::View(v) = read_send_view(&en(), 200, &body(&view())) else {
        panic!("no view")
    };
    assert_eq!(v.view, "https://planque.kiff.dev/browser/view/tok_1");
    assert_eq!(
        (v.digest.as_str(), v.method.as_str()),
        ("sha256:ab12", "POST")
    );
    assert_eq!(
        (v.origin.as_str(), v.to.as_str(), v.path.as_str()),
        (
            "https://desk.example.com",
            "desk.example.com",
            "/api/replies"
        )
    );
    assert_eq!(
        v.fields[0],
        HeldField {
            name: "body".into(),
            value: Some("Thanks, it's on its way.".into()),
            masked: false,
            length: 0,
            last4: None
        }
    );
    assert_eq!(
        v.query,
        vec![HeldField {
            name: "draft".into(),
            value: Some("0".into()),
            masked: false,
            length: 0,
            last4: None
        }]
    );
}

#[test]
fn a_masked_value_is_never_kept_even_when_sent() {
    let Opened::View(v) = read_send_view(&en(), 200, &body(&view())) else {
        panic!("no view")
    };
    assert_eq!(
        v.fields[1],
        HeldField {
            name: "token".into(),
            value: None,
            masked: true,
            length: 40,
            last4: Some("9f3a".into())
        }
    );
    assert!(!format!("{v:?}").contains("never-kept"));
}

#[test]
fn a_view_off_planques_views_is_never_opened() {
    let w = en();
    for address in [
        "https://desk.example.com/browser/view/tok_1",
        "https://planque.kiff.dev/elsewhere/tok_1",
        "http://planque.kiff.dev/browser/view/tok_1",
        "https://planque.kiff.dev/browser/view/",
        "https://planque.kiff.dev:8443/browser/view/tok_1",
        "https://me@planque.kiff.dev/browser/view/tok_1",
        "https://planque.kiff.dev/browser/view/tok 1",
        "https://planque.kiff.dev.example.com/browser/view/tok_1",
    ] {
        let down = w.line("error.down").unwrap();
        assert_eq!(
            read_send_view(
                &w,
                200,
                &body(&with(view(), &["view"], Some(json!(address))))
            ),
            Opened::Not(down.clone()),
            "{address}"
        );
        assert_eq!(
            read_turn_view(&w, 200, &body(&json!({"view": address}))),
            Opened::Not(down),
            "{address}"
        );
    }
}

#[test]
fn an_answer_that_isnt_a_held_sends_view_is_never_drawn_as_one() {
    let w = en();
    let ours = Opened::Not(w.line("error.ours").unwrap());
    let cases: Vec<(&[&str], Option<Value>)> = vec![
        (&["kind"], None),
        (&["kind"], Some(json!("turn"))),
        (&["digest"], None),
        (&["digest"], Some(json!("d".repeat(MAX_DIGEST + 1)))),
        (&["method"], Some(json!(""))),
        (&["origin"], None),
        (&["to"], Some(json!("desk example"))),
        (&["view"], None),
    ];
    for (path, to) in cases {
        assert_eq!(
            read_send_view(&w, 200, &body(&with(view(), path, to.clone()))),
            ours,
            "{path:?} → {to:?}"
        );
    }
    assert_eq!(read_send_view(&w, 200, b"not json"), ours);
    let longest = with(view(), &["digest"], Some(json!("d".repeat(MAX_DIGEST))));
    assert!(matches!(
        read_send_view(&w, 200, &body(&longest)),
        Opened::View(_)
    ));
}

#[test]
fn a_send_no_longer_waiting_is_gone_in_planques_words() {
    let w = en();
    let gone = json!({"error": "hand_gone", "code": "expired", "title": "Gone", "words": "It no longer waits."});
    assert_eq!(
        read_send_view(&w, 410, &body(&gone)),
        Opened::Gone(Some("It no longer waits.".into()))
    );
    assert_eq!(read_send_view(&w, 410, b""), Opened::Gone(None));
}

#[test]
fn a_view_planque_refused_says_why_plainly() {
    let w = en();
    for (status, key) in [
        (401u16, "error.youre_signed_out"),
        (503, "error.down"),
        (0, "error.offline"),
        (404, "error.ours"),
    ] {
        let plain = w.line(key).unwrap();
        assert_eq!(
            read_send_view(&w, status, b""),
            Opened::Not(plain.clone()),
            "{status}"
        );
        assert_eq!(
            read_turn_view(&w, status, b"{\"error\":\"x\"}"),
            Opened::Not(plain),
            "{status}"
        );
    }
    let said = body(&json!({"error": "x", "words": "planque's own words"}));
    assert_eq!(
        read_send_view(&w, 403, &said),
        Opened::Not("planque's own words".into())
    );
    assert_eq!(
        read_turn_view(&w, 403, &said),
        Opened::Not("planque's own words".into())
    );
}

#[test]
fn a_turns_view_opens_only_on_planques_views() {
    let w = en();
    let answer = body(
        &json!({"view": "https://planque.kiff.dev/browser/view/tok_9", "expires": "x", "site": "s", "words": "Do the check, then come back."}),
    );
    assert_eq!(
        read_turn_view(&w, 200, &answer),
        Opened::View(TurnView {
            view: "https://planque.kiff.dev/browser/view/tok_9".into(),
            words: Some("Do the check, then come back.".into())
        })
    );
    assert_eq!(
        read_turn_view(&w, 200, b"{}"),
        Opened::Not(w.line("error.ours").unwrap())
    );
}

#[test]
fn a_turn_no_longer_waiting_is_gone_with_no_line() {
    let gone = body(&json!({"error": "gone", "words": "It no longer waits."}));
    assert_eq!(read_turn_view(&en(), 410, &gone), Opened::Gone(None));
}

#[test]
fn a_declines_answer_ends_the_card_or_says_why_it_stays() {
    let w = en();
    for status in [200, 204, 410] {
        assert_eq!(
            read_decline(&w, status, b"{\"ok\":true}"),
            Declined::Ended,
            "{status}"
        );
    }
    assert_eq!(
        read_decline(
            &w,
            403,
            br#"{"error":"this needs the phone's approval key","code":"window_required"}"#
        ),
        Declined::OnPhone
    );
    assert_eq!(
        read_decline(&w, 401, br#"{"error":"KIFF doesn't know the device"}"#),
        Declined::OnPhone
    );
    // Another 403 (another account's hand, a person who can't connect tools) isn't the phone's.
    let Declined::Refused(why) = read_decline(&w, 403, br#"{"error":"not a member"}"#) else {
        panic!("a 403 without window_required is refused");
    };
    assert!(!why.is_empty() && !why.contains("not a member"));
    assert_eq!(
        read_decline(&w, 404, br#"{"words":"That step isn't there any more."}"#),
        Declined::Refused("That step isn't there any more.".into())
    );
    let Declined::Refused(why) = read_decline(&w, 502, b"") else {
        panic!("planque down keeps the card");
    };
    assert!(!why.is_empty());
}
