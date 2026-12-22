use super::*;
use p256::ecdsa::signature::Verifier;
use p256::pkcs8::DecodePublicKey;

const T: &str = "t_acme";

fn card_ask(draft: &str, version: &str, message: String) -> Ask {
    Ask {
        id: "ask_1".into(),
        step: "cards".into(),
        message,
        reason: "Approve the Card".into(),
        kiff: Some(AskDraft {
            draft: draft.into(),
            version: version.into(),
        }),
        scheme: None,
        request: None,
    }
}

#[test]
fn only_the_cards_step_for_the_drawn_draft_and_version_is_signed_here() {
    let good = card_ask("drf_1", "v7", cards_message(T, "drf_1", "v7"));
    assert!(signs_here(&good, "drf_1", "v7", T));
    // The connection's step, whatever it says, is the phone's.
    let connect = Ask {
        step: "connect".into(),
        ..good.clone()
    };
    assert!(!signs_here(&connect, "drf_1", "v7", T));
    // Another draft, another version, another account, or a message this computer didn't build.
    for (ask, draft, shown, tenant) in [
        (good.clone(), "drf_2", "v7", T),
        (good.clone(), "drf_1", "v8", T),
        (good.clone(), "drf_1", "v7", "t_other"),
        (good.clone(), "drf_1", "v7", ""),
        (
            card_ask("drf_1", "v7", cards_message(T, "drf_1", "v8")),
            "drf_1",
            "v7",
            T,
        ),
        (
            card_ask(
                "drf_1",
                "v7",
                format!("{}|x", cards_message(T, "drf_1", "v7")),
            ),
            "drf_1",
            "v7",
            T,
        ),
        (
            card_ask("drf_9", "v7", cards_message(T, "drf_1", "v7")),
            "drf_1",
            "v7",
            T,
        ),
        (
            card_ask("drf_1", "v9", cards_message(T, "drf_1", "v7")),
            "drf_1",
            "v7",
            T,
        ),
        (
            Ask {
                kiff: None,
                ..good.clone()
            },
            "drf_1",
            "v7",
            T,
        ),
    ] {
        assert!(
            !signs_here(&ask, draft, shown, tenant),
            "{ask:?} {draft} {shown} {tenant}"
        );
    }
    assert_eq!(
        cards_message(T, "drf_1", "v7"),
        "tafs.cards.v1|t_acme|drf_1|v7"
    );
}

#[test]
fn approve_is_offered_only_once_the_connection_is_made_and_the_card_is_next() {
    assert!(offered(true, true, Some("drf_1"), Some("v7")));
    for (connected, next, draft, shown) in [
        (false, true, Some("drf_1"), Some("v7")),
        (true, false, Some("drf_1"), Some("v7")),
        (true, true, None, Some("v7")),
        (true, true, Some("drf_1"), None),
        (true, true, Some(""), Some("v7")),
        (true, true, Some("drf_1"), Some("")),
    ] {
        assert!(!offered(connected, next, draft, shown));
    }
}

#[test]
fn tafs_clouds_answers_are_read_leniently_and_never_as_a_signature() {
    let read = |s: &str| Decision::read(s.as_bytes());
    assert_eq!(
        read(r#"{"outcome":"answered","answer":"approved","note":"Done"}"#),
        Decision::Answered {
            note: Some("Done".into())
        }
    );
    assert_eq!(
        read(r#"{"outcome":"read_again"}"#),
        Decision::ReadAgain { note: None }
    );
    let sign = read(
        r#"{"outcome":"sign","session":"s_1","ask":{"id":"a1","step":"cards","message":"tafs.cards.v1|t_acme|d|v","reason":"Approve","kiff":{"draft":"d","version":"v"}}}"#,
    );
    let Decision::Sign { ask, session } = sign else {
        panic!("{sign:?}");
    };
    assert_eq!(session.as_deref(), Some("s_1"));
    assert!(signs_here(&ask, "d", "v", T));
    // A connection's ask reads, and is then refused by `signs_here`.
    assert!(matches!(
        read(r#"{"outcome":"sign","ask":{"id":"a1","step":"connect","message":"m","reason":"r"}}"#),
        Decision::Sign { .. }
    ));
    // Anything unreadable signs nothing.
    for bad in [
        "",
        "[]",
        r#"{"outcome":"sign"}"#,
        r#"{"outcome":"sign","ask":{"step":"cards","message":"m"}}"#,
        r#"{"outcome":"sign","ask":{"id":"a","step":"cards","message":"m","kiff":{"draft":"d"}}}"#,
        r#"{"outcome":"sign","ask":{"id":"a","step":"cards","message":"m","kiff":"d"}}"#,
        r#"{"outcome":"sign_in"}"#,
        r#"{"outcome":"later"}"#,
    ] {
        assert_eq!(read(bad), Decision::Unknown, "{bad}");
    }
}

#[test]
fn the_ask_and_the_report_go_where_tafs_cloud_takes_them() {
    assert_eq!(
        ask_path("taf 1", "c/2"),
        "/v1/tafs/taf%201/components/c%2F2/approval"
    );
    assert_eq!(
        report_path("taf1", "c2", "ask 3"),
        "/v1/tafs/taf1/components/c2/approval/ask%203"
    );
    let body: Value =
        serde_json::from_slice(&ask_body("g1", "drf_1", "v7", Some("s_1"), false)).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"grant":"g1","draft":"drf_1","shown_draft":"v7","session":"s_1"})
    );
    let body: Value = serde_json::from_slice(&ask_body("g1", "drf_1", "v7", None, false)).unwrap();
    assert!(body.get("session").is_none());
    // What came of it, never an answer: confirmed, or failed with why (trimmed, at most 500).
    assert_eq!(
        report_body(&Ok(()), Some("s_1")),
        br#"{"result":"confirmed","session":"s_1"}"#
    );
    assert_eq!(
        report_body(&Err("  KIFF said no.  ".into()), None),
        br#"{"result":"failed","why":"KIFF said no."}"#
    );
    let long: Value = serde_json::from_slice(&report_body(&Err("x".repeat(900)), None)).unwrap();
    assert_eq!(long["why"].as_str().unwrap().len(), 500);
}

#[test]
fn the_report_is_signed_over_exactly_the_bytes_sent() {
    let key = DeviceKey::generate();
    let path = report_path("taf1", "c2", "ask3");
    let body = report_body(&Ok(()), Some("s_1"));
    let at = "2026-11-24T05:00:00.000Z";
    let header = report_signature(&key, T, &path, &body, at);
    let (t, v1) = header.split_once(",v1=").unwrap();
    assert_eq!(t, format!("t={at}"));
    use base64::Engine;
    let sig = base64::engine::general_purpose::STANDARD
        .decode(v1)
        .unwrap();
    let sig = p256::ecdsa::Signature::from_der(&sig).unwrap();
    let vk = p256::ecdsa::VerifyingKey::from_public_key_der(&key.public_spki_der()).unwrap();
    // KIFF's `RequestMessage` for this very request.
    let message = crate::passkey::request_v1(T, "POST", &path, &body, at);
    assert!(vk.verify(&message, &sig).is_ok());
    // Another body, path or time doesn't hold.
    let other = report_body(&Err("no".into()), Some("s_1"));
    for m in [
        crate::passkey::request_v1(T, "POST", &path, &other, at),
        crate::passkey::request_v1(T, "POST", &report_path("taf1", "c2", "ask4"), &body, at),
        crate::passkey::request_v1(T, "POST", &path, &body, "2026-11-24T05:00:00.001Z"),
    ] {
        assert!(vk.verify(&m, &sig).is_err());
    }
}

/// A connected grant this computer read whole: no browser, its digest rebuilt, never asked again.
fn read_grant(extra: Value) -> crate::connections::Grant {
    let mut base = serde_json::json!({
        "id": "g1", "status": "connected", "text": "Refunds", "digest": "sha256:dg1",
        "request": {"server": "https://stripe.example", "agent": "a1", "tools": [{"tool": "refund"}]},
        "events": []
    });
    for (k, v) in extra.as_object().unwrap() {
        if k == "browser" {
            base["request"]["browser"] = v.clone();
        } else {
            base[k] = v.clone();
        }
    }
    let mut g = crate::connections::Grant::read(&base).unwrap();
    g.digest_matches = true;
    g
}

#[test]
fn the_built_set_is_offered_from_a_grant_read_whole_with_its_digest_shown() {
    let g = read_grant(serde_json::json!({}));
    assert!(offers_built(Some(&g), "g1", Some("sha256:dg1")));
    let hosted = read_grant(serde_json::json!({"browser": {"region": "eu"}}));
    assert!(offers_built(Some(&hosted), "g1", Some("sha256:dg1")));
    let no_driver = read_grant(serde_json::json!({"browser": {"driver": null}}));
    assert!(offers_built(Some(&no_driver), "g1", Some("sha256:dg1")));
}

/// One row for each way the built set is never offered.
#[test]
fn the_built_set_is_never_offered() {
    use serde_json::json;
    let base = || read_grant(json!({}));
    let mut mismatch = base();
    mismatch.digest_matches = false;
    let mut no_digest = base();
    no_digest.digest = String::new();
    let rows: Vec<(&str, Option<crate::connections::Grant>, &str, Option<&str>)> = vec![
        ("no grant", None, "g1", Some("sha256:dg1")),
        (
            "another card's grant",
            Some(base()),
            "g2",
            Some("sha256:dg1"),
        ),
        (
            "a card naming no grant",
            Some(base()),
            "",
            Some("sha256:dg1"),
        ),
        (
            "the owner's own Chrome",
            Some(read_grant(json!({"browser": {"driver": "extension"}}))),
            "g1",
            Some("sha256:dg1"),
        ),
        (
            "a hosted driver named",
            Some(read_grant(json!({"browser": {"driver": "hosted"}}))),
            "g1",
            Some("sha256:dg1"),
        ),
        (
            "a driver of another shape",
            Some(read_grant(json!({"browser": {"driver": 1}}))),
            "g1",
            Some("sha256:dg1"),
        ),
        (
            "a browser this computer can't read",
            Some(read_grant(json!({"browser": "hosted"}))),
            "g1",
            Some("sha256:dg1"),
        ),
        (
            "a request that doesn't match its digest",
            Some(mismatch),
            "g1",
            Some("sha256:dg1"),
        ),
        (
            "a grant planque asked again",
            Some(read_grant(
                json!({"setup_reads_ask": {"tools": ["refund_read"], "digest": "sha256:ask"}}),
            )),
            "g1",
            Some("sha256:dg1"),
        ),
        (
            "a malformed ask again",
            Some(read_grant(json!({"setup_reads_ask": "sha256:ask"}))),
            "g1",
            Some("sha256:dg1"),
        ),
        ("no digest shown", Some(base()), "g1", None),
        (
            "another digest shown",
            Some(base()),
            "g1",
            Some("sha256:dg0"),
        ),
        ("a grant with no digest", Some(no_digest), "g1", Some("")),
    ];
    for (what, grant, card_grant, shown) in rows {
        assert!(!offers_built(grant.as_ref(), card_grant, shown), "{what}");
    }
}

#[test]
fn the_built_set_is_asked_for_only_where_offered() {
    let offered: Value =
        serde_json::from_slice(&ask_body("g1", "drf_1", "v7", Some("s_1"), true)).unwrap();
    assert_eq!(offered["can"], serde_json::json!(["built_cards"]));
    let not: Value =
        serde_json::from_slice(&ask_body("g1", "drf_1", "v7", Some("s_1"), false)).unwrap();
    assert!(not.get("can").is_none());
}

const BUILT_BODY: &str = r#"{"agent_id":"agt_refunds","label":"Refunds","cards":[{"id":"c1"}]}"#;

fn built(ask: &str) -> String {
    format!(r#"{{"outcome":"sign","session":"s_9","ask":{ask}}}"#)
}

fn good_ask() -> String {
    format!(
        r#"{{"id":"ask_3","step":"built_cards","scheme":"kiff.request.v1","message":"","request":{{"id":"draft","method":"POST","path":"/v1/me/agent-drafts","body":{BUILT_BODY}}},"preview":{{"card_title":"tafs cloud's words"}},"reason":"Approve Refunds","key":"critical"}}"#
    )
}

#[test]
fn a_built_cards_ask_is_read_whole_and_signed_only_on_kiffs_draft_route() {
    let Decision::Sign { ask, session } = Decision::read(built(&good_ask()).as_bytes()) else {
        panic!("read");
    };
    assert_eq!(session.as_deref(), Some("s_9"));
    assert_eq!(ask.step, BUILT_CARDS);
    assert_eq!(ask.reason, "Approve Refunds");
    let request = signs_built(&ask, true).expect("signed");
    // Not asked for on this tap: the same ask signs nothing.
    assert!(signs_built(&ask, false).is_none());
    assert_eq!(request.path, "/v1/me/agent-drafts");
    let body: Value = serde_json::from_slice(&request.body).unwrap();
    assert_eq!(body, serde_json::from_str::<Value>(BUILT_BODY).unwrap());
    // A built set is never the Card step's: its message isn't one this computer builds.
    assert!(!signs_here(&ask, "drf_1", "v7", T));
}

/// The ask read whole: anything else beside it, or any key written twice, reads as nothing.
#[test]
fn a_built_cards_ask_of_any_other_shape_signs_nothing() {
    let good = good_ask();
    let rows: Vec<(&str, String)> = vec![
        ("a key of its own", good.replacen(r#""key":"critical""#, r#""key":"critical","extra":1"#, 1)),
        ("a kiff draft beside it", good.replacen(r#""key":"critical""#, r#""key":"critical","kiff":{"draft":"d","version":"v"}"#, 1)),
        ("a key written twice", good.replacen(r#""message":"""#, r#""message":"","message":"""#, 1)),
        ("a request key written twice", good.replacen(r#""method":"POST""#, r#""method":"PUT","method":"POST""#, 1)),
        ("a body key written twice", good.replacen(r#""label":"Refunds""#, r#""label":"Other","label":"Refunds""#, 1)),
        ("a request key of its own", good.replacen(r#""id":"draft""#, r#""id":"draft","extra":1"#, 1)),
        ("a request missing its id", good.replacen(r#""id":"draft","#, "", 1)),
        ("a body that isn't an object", good.replacen(BUILT_BODY, r#""{}""#, 1)),
        ("no scheme", good.replacen(r#""scheme":"kiff.request.v1","#, "", 1)),
        ("a message of another shape", good.replacen(r#""message":"""#, r#""message":null"#, 1)),
        ("no request", good.replacen(&format!(r#""request":{{"id":"draft","method":"POST","path":"/v1/me/agent-drafts","body":{BUILT_BODY}}},"#), "", 1)),
        ("a reason of another shape", good.replacen(r#""reason":"Approve Refunds""#, r#""reason":3"#, 1)),
    ];
    for (what, ask) in rows {
        assert_eq!(
            Decision::read(built(&ask).as_bytes()),
            Decision::Unknown,
            "{what}"
        );
    }
    // Two asks in the answer: nothing is read.
    let twice = format!(r#"{{"outcome":"sign","ask":{good},"ask":{good}}}"#);
    assert_eq!(Decision::read(twice.as_bytes()), Decision::Unknown);
}

/// Read, but never signed: another scheme, a message to sign, or any route but KIFF's drafts.
#[test]
fn a_built_cards_ask_for_anything_but_kiffs_draft_route_is_never_signed() {
    let good = good_ask();
    let rows: Vec<(&str, String)> = vec![
        (
            "another scheme",
            good.replacen("kiff.request.v1", "kiff.requests.v1", 1),
        ),
        (
            "a message to sign",
            good.replacen(r#""message":"""#, r#""message":"tafs.cards.v1|t|d|v""#, 1),
        ),
        (
            "KIFF's preview route",
            good.replacen(
                r#""path":"/v1/me/agent-drafts""#,
                r#""path":"/v1/me/agent-drafts/preview""#,
                1,
            ),
        ),
        (
            "a draft's own route",
            good.replacen(
                r#""path":"/v1/me/agent-drafts""#,
                r#""path":"/v1/me/agent-drafts/d_1/confirm""#,
                1,
            ),
        ),
        (
            "the gateway's route",
            good.replacen(
                r#""path":"/v1/me/agent-drafts""#,
                r#""path":"/v1/connections/batch""#,
                1,
            ),
        ),
        (
            "another method",
            good.replacen(r#""method":"POST""#, r#""method":"PUT""#, 1),
        ),
        (
            "another request",
            good.replacen(r#""id":"draft""#, r#""id":"connect""#, 1),
        ),
    ];
    for (what, ask) in rows {
        let Decision::Sign { ask, .. } = Decision::read(built(&ask).as_bytes()) else {
            panic!("{what}: read");
        };
        assert!(signs_built(&ask, true).is_none(), "{what}");
    }
    // The Card step itself is never a built set.
    let card = card_ask("drf_1", "v7", cards_message(T, "drf_1", "v7"));
    assert!(signs_built(&card, true).is_none());
}

#[test]
fn the_draft_kiff_made_is_reported_only_when_it_went() {
    assert_eq!(
        made_draft(br#"{"id":"dr_9","status":"draft"}"#).as_deref(),
        Some("dr_9")
    );
    for none in [
        &br#"{"id":""}"#[..],
        br#"{"id":3}"#,
        br#"{}"#,
        br#"[]"#,
        b"x",
    ] {
        assert_eq!(made_draft(none), None);
    }
    assert_eq!(
        report_body_made(&Ok(()), Some("s_1"), Some("dr_9")),
        br#"{"draft":"dr_9","result":"confirmed","session":"s_1"}"#
    );
    assert_eq!(
        report_body_made(&Err("no".into()), Some("s_1"), Some("dr_9")),
        br#"{"result":"failed","session":"s_1","why":"no"}"#
    );
}

/// Every row of the shared table every app's no-app Approve reads
/// (`shared/vectors/approve-offered.json`) comes out as it says, as the iPad's
/// `ApproveOfferedVectorTests`, Windows' and the Mac's: the approval as tafs cloud sends it, KIFF's
/// draft as this computer read it (null: not read), and whether `no_app_approvable` offers Approve.
/// A false row offered here would sign what no one drew.
#[test]
fn every_row_of_the_shared_no_app_table_comes_out_as_it_says() {
    let path = format!(
        "{}/../../shared/vectors/approve-offered.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let vector: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let rows = vector["rows"].as_array().unwrap();
    assert!(rows.len() >= 16);
    let mut approved = 0;
    for row in rows {
        let name = row["name"].as_str().unwrap();
        let Ok(card) = Component::read(&row["card"]) else {
            panic!("{name}: the card doesn't read");
        };
        let draft = if row["draft"].is_null() {
            None
        } else {
            AgentDraft::read(&serde_json::to_vec(&row["draft"]).unwrap())
        };
        let want = row["no_app_approve"].as_bool().unwrap();
        assert_eq!(no_app_approvable(&card, draft.as_ref()), want, "{name}");
        if want {
            approved += 1;
        }
    }
    assert_eq!(approved, 1);
}

/// Only a draft KIFF still calls `draft` is offered: a signed one, a discarded one or a status this
/// app doesn't know isn't, on the table's own row that approves.
#[test]
fn a_no_app_draft_is_offered_only_while_its_status_is_draft() {
    let path = format!(
        "{}/../../shared/vectors/approve-offered.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let vector: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let row = vector["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["no_app_approve"] == true)
        .unwrap();
    let Ok(card) = Component::read(&row["card"]) else {
        panic!("the card doesn't read");
    };
    for (status, want) in [
        ("draft", true),
        ("confirmed", false),
        ("claimed", false),
        ("discarded", false),
        ("rolling_back", false),
        ("Draft", false),
        ("", false),
    ] {
        let mut draft = row["draft"].clone();
        draft["status"] = Value::String(status.into());
        let draft = AgentDraft::read(&serde_json::to_vec(&draft).unwrap());
        assert_eq!(
            no_app_approvable(&card, draft.as_ref()),
            want,
            "status {status:?}"
        );
    }
}

/// A new app's approval signs no Card here: tafs cloud asks an app for the tools and the Card under one
/// signature (`tools_and_cards`, `key_and_cards`) only when its `can` names that step, and this
/// computer's never does. It's asked the connection alone, which it doesn't sign, and signs the Card at
/// its own step once the app is connected.
#[test]
fn a_new_apps_approval_never_offers_a_step_that_signs_two_things() {
    for built in [false, true] {
        let body: Value =
            serde_json::from_slice(&ask_body("g1", "drf_1", "v7", Some("s1"), built)).unwrap();
        let can = body.get("can").cloned().unwrap_or(serde_json::json!([]));
        assert_eq!(
            can,
            if built {
                serde_json::json!(["built_cards"])
            } else {
                serde_json::json!([])
            }
        );
    }
}
