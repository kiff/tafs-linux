use super::*;
use crate::session::ApprovalMode;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{DerSignature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use serde_json::json;

const AT: &str = "2026-12-10T12:30:00Z";

/// The talks-first start as tafs cloud serves it (kiff/tafs `docs/coach.md`, "Coach talks first").
fn served() -> Value {
    json!({
        "setup": null,
        "tools": null,
        "start": {
            "talks_first": true,
            "state": "to_give",
            "scheme": "kiff.request.v1",
            "agent_id": "setup",
            "requests": [{
                "id": "draft",
                "method": "POST",
                "path": "/v1/me/agent-drafts",
                "body": {"agent_id": "setup", "label": "Coach", "no_tools": true}
            }]
        }
    })
}

fn bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

fn contract(name: &str) -> Vec<u8> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../shared/contracts")
        .join(name);
    let file: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("run tools/sync.sh first")).unwrap();
    serde_json::to_vec(&file["answer"]).unwrap()
}

fn session(mode: ApprovalMode, tenant: Option<&str>, key: &str) -> KeptSession {
    KeptSession {
        host: crate::session::KIFF_HOST.into(),
        token: "tok".into(),
        tenant: tenant.map(str::to_string),
        subject: None,
        approval_mode: mode,
        expires_at: i64::MAX,
        device_key: key.into(),
        paired: false,
        security_key: None,
        security_key_public: None,
    }
}

#[test]
fn the_served_start_reads_with_its_body_byte_for_byte() {
    // Spaces and key order as tafs cloud wrote them: the body is never written again here.
    let raw = br#"{"setup":null,"start":{"talks_first":true,"state":"to_give","scheme":"kiff.request.v1","agent_id":"setup","requests":[{"id":"draft","method":"POST","path":"/v1/me/agent-drafts","body":{ "no_tools" : true, "label":"Coach \u00e9", "agent_id":"setup" }}]}}"#;
    let s = Start::read(raw).expect("the talks-first start");
    assert_eq!(
        s.body(),
        br#"{ "no_tools" : true, "label":"Coach \u00e9", "agent_id":"setup" }"#
    );
    assert!(Start::read(&bytes(&served())).is_some());
}

#[test]
fn a_label_is_optional_but_agent_and_no_tools_are_not() {
    let mut v = served();
    v["start"]["requests"][0]["body"] = json!({"agent_id": "setup", "no_tools": true});
    assert!(Start::read(&bytes(&v)).is_some(), "no label");
    v["start"]["requests"][0]["body"] = json!({"no_tools": true, "label": "Coach"});
    assert!(Start::read(&bytes(&v)).is_none(), "no agent");
    v["start"]["requests"][0]["body"] = json!({"agent_id": "setup", "label": "Coach"});
    assert!(Start::read(&bytes(&v)).is_none(), "no no_tools");
}

/// Every near miss reads as none, so nothing is signed: each would need an approval, or could be
/// read two ways.
#[test]
fn near_misses_are_never_a_start() {
    type Change = fn(&mut Value);
    let misses: Vec<(&str, Change)> = vec![
        ("talks_first false", |v| {
            v["start"]["talks_first"] = json!(false)
        }),
        ("talks_first a string", |v| {
            v["start"]["talks_first"] = json!("true")
        }),
        ("talks_first a number", |v| {
            v["start"]["talks_first"] = json!(1)
        }),
        ("talks_first missing", |v| {
            v["start"].as_object_mut().unwrap().remove("talks_first");
        }),
        ("Coach already there", |v| v["setup"] = json!({"id": "s1"})),
        ("given", |v| v["start"]["state"] = json!("given")),
        ("two signed together", |v| {
            v["start"]["scheme"] = json!("kiff.requests.v1")
        }),
        ("another agent", |v| v["start"]["agent_id"] = json!("nora")),
        ("two requests", |v| {
            let d = v["start"]["requests"][0].clone();
            v["start"]["requests"].as_array_mut().unwrap().push(d);
        }),
        ("a second request this app can't read", |v| {
            v["start"]["requests"]
                .as_array_mut()
                .unwrap()
                .push(json!(7));
        }),
        ("no requests", |v| v["start"]["requests"] = json!([])),
        ("not the draft", |v| {
            v["start"]["requests"][0]["id"] = json!("connect")
        }),
        ("a GET", |v| {
            v["start"]["requests"][0]["method"] = json!("GET")
        }),
        ("another path", |v| {
            v["start"]["requests"][0]["path"] = json!("/v1/me/agent-drafts/x/confirm")
        }),
        ("the gateway", |v| {
            v["start"]["requests"][0]["gateway"] = json!(true)
        }),
        ("a card title", |v| {
            v["start"]["requests"][0]["card_title"] = json!("Coach")
        }),
        ("KIFF's words for a Card", |v| {
            v["start"]["requests"][0]["cards"] = json!([{"title": "Reads", "lines": ["x"]}])
        }),
        ("a Card in the body", |v| {
            v["start"]["requests"][0]["body"]["cards"] = json!([{"id": "coach-reads"}])
        }),
        ("another agent in the body", |v| {
            v["start"]["requests"][0]["body"]["agent_id"] = json!("nora")
        }),
        ("no_tools a string", |v| {
            v["start"]["requests"][0]["body"]["no_tools"] = json!("true")
        }),
        ("no_tools false", |v| {
            v["start"]["requests"][0]["body"]["no_tools"] = json!(false)
        }),
        ("a label that isn't words", |v| {
            v["start"]["requests"][0]["body"]["label"] = json!(5)
        }),
        ("a body that isn't an object", |v| {
            v["start"]["requests"][0]["body"] = json!([1])
        }),
        ("another field in the body", |v| {
            v["start"]["requests"][0]["body"]["key"] = json!("k")
        }),
    ];
    for (what, change) in misses {
        let mut v = served();
        change(&mut v);
        assert!(Start::read(&bytes(&v)).is_none(), "{what}");
    }
}

#[test]
fn a_key_said_twice_is_never_a_start() {
    for body in [
        r#"{"agent_id":"setup","no_tools":true,"no_tools":true}"#,
        r#"{"agent_id":"nora","agent_id":"setup","no_tools":true}"#,
        r#"{"agent_id":"setup","label":"a","label":"b","no_tools":true}"#,
    ] {
        let raw = format!(
            r#"{{"start":{{"talks_first":true,"state":"to_give","scheme":"kiff.request.v1","agent_id":"setup","requests":[{{"id":"draft","method":"POST","path":"/v1/me/agent-drafts","body":{body}}}]}}}}"#
        );
        assert!(Start::read(raw.as_bytes()).is_none(), "{body}");
    }
}

#[test]
fn tafs_cloud_s_other_starts_and_coach_itself_are_never_a_start() {
    for name in [
        "setup-start.json",
        "setup-start-draft-alone.json",
        "setup-start-items.json",
        "setup-coach.json",
    ] {
        assert!(Start::read(&contract(name)).is_none(), "{name}");
    }
}

#[test]
fn signed_by_the_device_key_over_kiff_request_v1_and_exactly_the_served_body() {
    let key = DeviceKey::generate();
    let s = Start::read(&bytes(&served())).unwrap();
    let signed = s.sign("t_acme", &key, AT).expect("signed");
    assert_eq!(signed.body(), s.body());
    let (t, v1) = signed.header().split_once(",v1=").unwrap();
    assert_eq!(t, format!("t={AT}"));
    let message = crate::passkey::request_v1("t_acme", "POST", DRAFT_PATH, s.body(), AT);
    let public = VerifyingKey::from_public_key_der(&key.public_spki_der()).unwrap();
    let der = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, v1).unwrap();
    let sig = DerSignature::try_from(der.as_slice()).unwrap();
    assert!(public.verify(&message, &sig).is_ok());
    // Not over another account's request.
    let other = crate::passkey::request_v1("t_other", "POST", DRAFT_PATH, s.body(), AT);
    assert!(public.verify(&other, &sig).is_err());
    assert!(s.sign("", &key, AT).is_none(), "no tenant");
    assert!(s.sign("t_acme", &key, "").is_none(), "no time");
}

#[test]
fn any_session_with_a_tenant_and_a_device_key_may_talk_first_a_view_session_too() {
    let key = DeviceKey::generate().to_kept();
    for mode in [
        ApprovalMode::View,
        ApprovalMode::Key,
        ApprovalMode::Passkey,
        ApprovalMode::Phone,
    ] {
        assert!(
            may_talk_first(&session(mode, Some("t_acme"), &key)),
            "{mode:?}"
        );
        assert!(
            !may_talk_first(&session(mode, None, &key)),
            "{mode:?}: no tenant"
        );
        assert!(
            !may_talk_first(&session(mode, Some(""), &key)),
            "{mode:?}: a blank tenant"
        );
        assert!(
            !may_talk_first(&session(mode, Some("t_acme"), "")),
            "{mode:?}: no key"
        );
    }
}

#[test]
fn kiff_s_answer_has_exactly_one_claim() {
    assert_eq!(
        Drafted::read(br#"{"id":"drf_1","claim_secret":"kiff_claim_x"}"#),
        Some(Drafted {
            id: "drf_1".into(),
            claim: Claim::Secret("kiff_claim_x".into())
        })
    );
    assert_eq!(
        Drafted::read(br#"{"id":"drf_1","sealed_claim":"tc-1.abc"}"#),
        Some(Drafted {
            id: "drf_1".into(),
            claim: Claim::Sealed("tc-1.abc".into())
        })
    );
    for both_or_neither in [
        r#"{"id":"drf_1","claim_secret":"s","sealed_claim":"c"}"#,
        r#"{"id":"drf_1"}"#,
        r#"{"id":"drf_1","claim_secret":"","sealed_claim":""}"#,
        r#"{"id":"drf_1","claim_secret":7}"#,
        r#"{"claim_secret":"s"}"#,
        r#"{"id":"","sealed_claim":"c"}"#,
        r#"[]"#,
        "not json",
    ] {
        assert_eq!(
            Drafted::read(both_or_neither.as_bytes()),
            None,
            "{both_or_neither}"
        );
    }
    // A blank one is none: the other one alone is the claim.
    assert_eq!(
        Drafted::read(br#"{"id":"d","claim_secret":"","sealed_claim":"c"}"#).map(|d| d.claim),
        Some(Claim::Sealed("c".into()))
    );
}

#[test]
fn the_claim_carries_one_of_the_two_as_it_came() {
    let file: Value = serde_json::from_slice(
        &std::fs::read(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../shared/contracts/sealed-claim-v1.json"),
        )
        .expect("run tools/sync.sh first"),
    )
    .unwrap();
    let sealed = file["open"]["sealed_claim"].as_str().unwrap();
    let draft = file["open"]["draft_id"].as_str().unwrap();
    let answer = json!({"id": draft, "sealed_claim": sealed});
    let made = Drafted::read(&bytes(&answer)).unwrap();
    let body: Value = serde_json::from_slice(&made.claim_body()).unwrap();
    assert_eq!(body, json!({"draft_id": draft, "sealed_claim": sealed}));

    let secret = Drafted::read(br#"{"id":"drf_1","claim_secret":"kiff_claim_x"}"#).unwrap();
    let body: Value = serde_json::from_slice(&secret.claim_body()).unwrap();
    assert_eq!(
        body,
        json!({"draft_id": "drf_1", "claim_secret": "kiff_claim_x"})
    );

    // As it came, byte for byte: a claim with space around it is never trimmed, either kind.
    for (key, claim) in [
        ("sealed_claim", " c2VhbGVk\n"),
        ("claim_secret", "\tkiff_claim_x "),
    ] {
        let made = Drafted::read(&bytes(&json!({"id": "drf_1", key: claim}))).unwrap();
        let body: Value = serde_json::from_slice(&made.claim_body()).unwrap();
        assert_eq!(body, json!({"draft_id": "drf_1", key: claim}), "{key}");
    }
}

fn en() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

fn ok(body: &Value) -> Result<Answer, String> {
    Ok(Answer {
        status: 200,
        body: bytes(body),
    })
}

/// tafs cloud and KIFF as the tests answer them, with what was sent.
struct Fake {
    setup: Result<Answer, String>,
    drafted: Result<Answer, String>,
    claimed: Result<Answer, String>,
    submitted: Vec<Signed>,
    claims: Vec<Value>,
}

impl Fake {
    fn new(drafted: Value) -> Fake {
        Fake {
            setup: ok(&served()),
            drafted: ok(&drafted),
            // tafs cloud answers the claim with Coach as it reads it (`{setup: view(…)}`).
            claimed: Ok(Answer {
                status: 200,
                body: contract("setup-coach.json"),
            }),
            submitted: vec![],
            claims: vec![],
        }
    }
}

impl Calls for Fake {
    fn read_setup(&mut self) -> Result<Answer, String> {
        self.setup.clone()
    }
    fn submit(&mut self, signed: &Signed) -> Result<Answer, String> {
        self.submitted.push(signed.clone());
        self.drafted.clone()
    }
    fn claim(&mut self, body: &[u8]) -> Result<Answer, String> {
        self.claims.push(serde_json::from_slice(body).unwrap());
        self.claimed.clone()
    }
    fn signed_at(&mut self) -> String {
        AT.into()
    }
}

#[test]
fn a_view_session_talks_first_and_sends_kiff_s_sealed_claim_as_it_came() {
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::View, Some("t_acme"), &key.to_kept());
    let mut fake = Fake::new(json!({"id": "drf_1", "sealed_claim": "tc-1.sealed"}));
    assert_eq!(start(&en(), &kept, &mut fake), Talked::Started);
    let [signed] = fake.submitted.as_slice() else {
        panic!("one draft");
    };
    assert_eq!(
        signed,
        &Start::read(&bytes(&served()))
            .unwrap()
            .sign("t_acme", &key, AT)
            .unwrap()
    );
    assert_eq!(
        fake.claims,
        vec![json!({"draft_id": "drf_1", "sealed_claim": "tc-1.sealed"})]
    );
}

#[test]
fn a_key_session_talks_first_and_sends_its_claim_secret() {
    for mode in [ApprovalMode::Key, ApprovalMode::Passkey] {
        let kept = session(mode, Some("t_acme"), &DeviceKey::generate().to_kept());
        let mut fake = Fake::new(json!({"id": "drf_1", "claim_secret": "kiff_claim_x"}));
        assert_eq!(start(&en(), &kept, &mut fake), Talked::Started, "{mode:?}");
        assert_eq!(
            fake.claims,
            vec![json!({"draft_id": "drf_1", "claim_secret": "kiff_claim_x"})]
        );
    }
}

#[test]
fn both_claims_or_neither_claims_nothing() {
    let kept = session(
        ApprovalMode::View,
        Some("t_acme"),
        &DeviceKey::generate().to_kept(),
    );
    for answer in [
        json!({"id": "drf_1", "claim_secret": "s", "sealed_claim": "c"}),
        json!({"id": "drf_1"}),
        json!({"id": "drf_1", "claim_secret": "", "sealed_claim": ""}),
        json!({"sealed_claim": "c"}),
    ] {
        let mut fake = Fake::new(answer.clone());
        let talked = start(&en(), &kept, &mut fake);
        assert!(matches!(talked, Talked::Failed(_)), "{answer}: {talked:?}");
        assert!(fake.claims.is_empty(), "{answer}");
    }
}

#[test]
fn a_start_that_changed_signs_and_sends_nothing() {
    let kept = session(
        ApprovalMode::View,
        Some("t_acme"),
        &DeviceKey::generate().to_kept(),
    );
    let mut v = served();
    v["start"]["requests"][0]["body"]["cards"] = json!([{"id": "coach-reads"}]);
    let mut fake = Fake::new(json!({"id": "drf_1", "claim_secret": "s"}));
    fake.setup = ok(&v);
    assert_eq!(start(&en(), &kept, &mut fake), Talked::Changed);
    assert!(fake.submitted.is_empty() && fake.claims.is_empty());
}

#[test]
fn a_session_with_no_tenant_or_key_signs_and_sends_nothing() {
    let key = DeviceKey::generate().to_kept();
    for kept in [
        session(ApprovalMode::Key, None, &key),
        session(ApprovalMode::Key, Some(""), &key),
        session(ApprovalMode::Key, Some("t_acme"), ""),
    ] {
        let mut fake = Fake::new(json!({"id": "drf_1", "claim_secret": "s"}));
        assert_eq!(start(&en(), &kept, &mut fake), Talked::Changed);
        assert!(fake.submitted.is_empty() && fake.claims.is_empty());
    }
}

#[test]
fn coach_already_there_is_used_as_it_is() {
    let kept = session(
        ApprovalMode::View,
        Some("t_acme"),
        &DeviceKey::generate().to_kept(),
    );
    let mut fake = Fake::new(json!({"id": "drf_1", "claim_secret": "s"}));
    fake.setup = Ok(Answer {
        status: 200,
        body: contract("setup-coach.json"),
    });
    assert_eq!(start(&en(), &kept, &mut fake), Talked::Started);
    assert!(fake.submitted.is_empty() && fake.claims.is_empty());
}

#[test]
fn a_refusal_or_a_sign_out_stops_where_it_came() {
    let w = en();
    let kept = session(
        ApprovalMode::View,
        Some("t_acme"),
        &DeviceKey::generate().to_kept(),
    );
    let refused = |status| {
        Ok(Answer {
            status,
            body: br#"{"error":"sealed_claim_off"}"#.to_vec(),
        })
    };

    let mut fake = Fake::new(json!({"id": "drf_1", "sealed_claim": "c"}));
    fake.setup = refused(401);
    assert_eq!(start(&w, &kept, &mut fake), Talked::SignedOut);
    assert!(fake.submitted.is_empty());

    // A session that lapses between the steps is sent to sign in, at the draft or at the claim.
    let mut fake = Fake::new(json!({}));
    fake.drafted = refused(401);
    assert_eq!(start(&w, &kept, &mut fake), Talked::SignedOut);
    assert!(
        fake.claims.is_empty(),
        "signed out at the draft: nothing claimed"
    );

    let mut fake = Fake::new(json!({"id": "drf_1", "sealed_claim": "c"}));
    fake.claimed = refused(401);
    assert_eq!(start(&w, &kept, &mut fake), Talked::SignedOut);

    let mut fake = Fake::new(json!({}));
    fake.drafted = refused(403);
    assert!(matches!(start(&w, &kept, &mut fake), Talked::Failed(_)));
    assert!(fake.claims.is_empty(), "KIFF refused: nothing claimed");

    // A refusal is never read for a claim, whatever its body holds.
    let mut fake = Fake::new(json!({}));
    fake.drafted = Ok(Answer {
        status: 403,
        body: br#"{"error":"view_only","id":"drf_1","sealed_claim":"c"}"#.to_vec(),
    });
    // Said of the computer, never of the person's role.
    let cant = w.line("approval.device_can_not_approve_phone").unwrap();
    assert_eq!(
        start(&w, &kept, &mut fake),
        Talked::Failed(w.get("coach.couldnt_start", &[("why", &cant)]).unwrap())
    );
    assert!(
        fake.claims.is_empty(),
        "a refusal with a claim in it: nothing claimed"
    );

    let mut fake = Fake::new(json!({"id": "drf_1", "sealed_claim": "c"}));
    fake.claimed = refused(503);
    let Talked::Failed(why) = start(&w, &kept, &mut fake) else {
        panic!("tafs cloud refused the claim");
    };
    // In tafs cloud's words, as any refusal is read: never ours in their place.
    let theirs = crate::signin::refusal(
        &Answer {
            status: 503,
            body: br#"{"error":"sealed_claim_off"}"#.to_vec(),
        },
        Some(&w),
    )
    .words(&w)
    .unwrap();
    assert_eq!(
        why,
        w.get("coach.couldnt_start", &[("why", &theirs)]).unwrap()
    );
    let ours = w.line("error.ours").unwrap();
    assert_ne!(
        why,
        w.get("coach.couldnt_start", &[("why", &ours)]).unwrap()
    );

    let mut fake = Fake::new(json!({"id": "drf_1", "sealed_claim": "c"}));
    fake.claimed = Err("Offline".into());
    assert_eq!(
        start(&w, &kept, &mut fake),
        Talked::Failed(w.get("coach.couldnt_start", &[("why", "Offline")]).unwrap())
    );

    let mut fake = Fake::new(json!({"id": "drf_1", "sealed_claim": "c"}));
    fake.claimed = ok(&json!({"setup": null}));
    assert!(
        matches!(start(&w, &kept, &mut fake), Talked::Failed(_)),
        "no Coach in the claim's answer"
    );
}

#[test]
fn the_app_lets_any_session_talk_first_and_draws_tools_given_elsewhere_as_a_line() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let read = |f: &str| std::fs::read_to_string(format!("{root}/{f}")).unwrap();
    let coach = read("crates/tafs-app/src/coach.rs");
    // The box with no Coach: offered from tafs cloud's start, to a session that may send it.
    assert!(coach.contains("tafs_core::talks_first::Start::read(&a.body)"));
    assert!(coach.contains("tafs_core::talks_first::may_talk_first(kept)"));
    assert!(coach.contains("tafs_core::talks_first::start(&w, &kept, &mut calls)"));
    assert!(coach.contains(".set_visible(c.setup.is_some() || talks_first)"));
    // Sent only through the one send that takes a `Signed`.
    assert!(coach.contains("crate::kiff::send_talks_first(self.token, self.languages, signed)"));
    // The box only for a session that may send it: tafs cloud's start alone isn't enough.
    assert!(coach.contains("*self.talks_first.borrow_mut() = start.filter(|_| may);"));
    assert_eq!(
        coach.matches("*self.talks_first.borrow_mut() = ").count(),
        1
    );
    // Tools given on another device: a line that opens nothing, unless this session asks its
    // phone for their batch. The row's one sensitivity is that line's, and Open tools refuses
    // them inside itself, before anything is drawn.
    assert!(coach.contains("self.tools_row.set_sensitive(elsewhere.is_none())"));
    assert_eq!(coach.matches("tools_row.set_sensitive(").count(), 1);
    let open = coach.find("fn open_tools(").expect("open_tools");
    let body = &coach[open..];
    let body = &body[..body[1..].find("\n    fn ").map_or(body.len(), |e| e + 1)];
    let refused = body
        .find(".filter(|t| !t.elsewhere() || (asks && t.phone_batch.is_some()))")
        .expect("open_tools refuses tools given elsewhere");
    assert!(refused < body.find("coach_tools::sheet(").expect("the sheet"));
    let kiff = read("crates/tafs-app/src/kiff.rs");
    assert!(kiff.contains("format!(\"{KIFF_API}{}\", tafs_core::talks_first::DRAFT_PATH)"));
    assert!(kiff.contains(".set(tafs_core::device_signed::HEADER, signed.header())"));
}
