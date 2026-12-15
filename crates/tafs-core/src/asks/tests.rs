use super::*;
use crate::session::ApprovalMode;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{DerSignature, VerifyingKey};
use p256::pkcs8::DecodePublicKey;
use serde_json::json;

const AT: &str = "2026-12-15T01:00:00Z";

fn confirm() -> Act {
    Act::ConfirmDraft {
        draft: "d_1".into(),
        version: "v3".into(),
        trial: false,
        kinds: None,
    }
}

fn session(mode: ApprovalMode, tenant: Option<&str>, key: &str) -> KeptSession {
    KeptSession {
        host: KIFF_HOST.into(),
        token: "tok".into(),
        tenant: tenant.map(str::to_string),
        subject: None,
        approval_mode: mode,
        expires_at: i64::MAX,
        device_key: key.into(),
        paired: true,
        security_key: None,
        security_key_public: None,
    }
}

#[test]
fn an_ask_is_exactly_the_acts_own_request_on_its_services_host() {
    let cases = [
        (confirm(), "https://api.kiff.dev"),
        (
            Act::AllowFromNowOn {
                draft: "d_2".into(),
                version: "v1".into(),
                hold: Some(("call_9".into(), 4)),
            },
            "https://api.kiff.dev",
        ),
        (
            Act::InstallVersion {
                taf: "t1".into(),
                version: 3,
            },
            "https://cloud.tafs.kiff.dev",
        ),
        (
            Act::InstallTrial { taf: "t1".into() },
            "https://cloud.tafs.kiff.dev",
        ),
        (
            Act::MakeLive {
                taf: "t1".into(),
                version: 2,
            },
            "https://cloud.tafs.kiff.dev",
        ),
    ];
    for (act, origin) in cases {
        let (method, path, body) = match &act {
            Act::MakeLive { taf, version } => (
                "POST",
                crate::versions::switch_path(taf, *version),
                crate::versions::switch_body(),
            ),
            _ => act.request().unwrap(),
        };
        let ask = Ask::of_act(&act).unwrap_or_else(|| panic!("{act:?}"));
        // In this order, the body as text byte for byte.
        let text = String::from_utf8(body).unwrap();
        let expected = format!(
            "{{\"method\":{},\"url\":{},\"body\":{}}}",
            serde_json::to_string(method).unwrap(),
            serde_json::to_string(&format!("{origin}{path}")).unwrap(),
            serde_json::to_string(&text).unwrap()
        );
        assert_eq!(
            String::from_utf8(ask.body().to_vec()).unwrap(),
            expected,
            "{act:?}"
        );
    }
}

#[test]
fn an_id_with_a_tilde_is_asked_with_the_tilde_as_itself() {
    // The acts' escaping writes `~` as `%7E`; KIFF takes no `%` in an ask, and `~` means the same.
    let act = Act::ConfirmDraft {
        draft: "inbox.v2~a".into(),
        version: "v3".into(),
        trial: false,
        kinds: None,
    };
    assert!(act.request().unwrap().1.contains("%7E"));
    let ask = Ask::of_act(&act).expect("asked");
    let wire: serde_json::Value = serde_json::from_slice(ask.body()).unwrap();
    assert_eq!(
        wire["url"],
        "https://api.kiff.dev/v1/me/agent-drafts/inbox.v2~a/confirm"
    );
    let live = Act::MakeLive {
        taf: "t~1".into(),
        version: 2,
    };
    let wire: serde_json::Value =
        serde_json::from_slice(Ask::of_act(&live).expect("asked").body()).unwrap();
    assert_eq!(
        wire["url"],
        "https://cloud.tafs.kiff.dev/v1/tafs/t~1/versions/2/switch"
    );
    // Any other escape still isn't asked.
    let spaced = Act::ConfirmDraft {
        draft: "d 1".into(),
        version: "v3".into(),
        trial: false,
        kinds: None,
    };
    assert!(Ask::of_act(&spaced).is_none());
}

#[test]
fn only_kiffs_askable_routes_are_asked() {
    for (method, path, service) in [
        ("POST", "/v1/me/agent-drafts/d1/confirm", Service::Kiff),
        ("POST", "/v1/me/mandates", Service::Kiff),
        ("POST", "/v1/me/mandates/m1/extra-room", Service::Kiff),
        ("POST", "/v1/tafs/t1/versions/2/switch", Service::Tafs),
        ("POST", "/v1/tafs/t1/versions/2/go-back", Service::Tafs),
        ("POST", "/v1/tafs/t1/versions/2/live", Service::Tafs),
        ("POST", "/v1/tafs/t1/trial/install", Service::Tafs),
        (
            "POST",
            "/v1/me/mandates/inbox.v2~a-b_c/extra-room",
            Service::Kiff,
        ),
        ("POST", "/v1/tafs/t1/versions/10/live", Service::Tafs),
        (
            "POST",
            "/v1/tafs/t1/versions/2147483647/live",
            Service::Tafs,
        ),
    ] {
        assert_eq!(askable(method, path), Some(service), "{method} {path}");
    }
    let long = |n: usize| format!("/v1/me/agent-drafts/{}/confirm", "a".repeat(n));
    assert!(askable("POST", &long(128)).is_some());
    assert!(askable("POST", &long(129)).is_none());
    for (method, path) in [
        // Another method on an askable path.
        ("PUT", "/v1/me/mandates"),
        ("DELETE", "/v1/me/agent-drafts/d1/confirm"),
        // Every route KIFF never lets an ask name.
        ("POST", "/v1/me/pairings"),
        ("DELETE", "/v1/me/devices/x"),
        ("POST", "/v1/me/devices/x/lift-ask-pause"),
        ("POST", "/v1/me/device/approval-key"),
        ("POST", "/v1/me/passkeys"),
        ("POST", "/v1/keys"),
        ("PUT", "/v1/groups/g/members/s"),
        ("POST", "/v1/agents/a/grants"),
        ("PUT", "/v1/me/sign-in"),
        ("POST", "/v1/me/data-export"),
        ("POST", "/v1/me/delete"),
        ("POST", "/v1/account/delete"),
        ("POST", "/v1/me/asks"),
        ("POST", "/v1/me/asks/a1/decline"),
        // An act this computer signs that isn't askable.
        ("POST", "/v1/me/card-exceptions/c1/change-card"),
        ("DELETE", "/v1/tafs/t1"),
        // Paths that aren't plain, or not one segment where KIFF reads one.
        ("POST", "/v1/me/agent-drafts//confirm"),
        ("POST", "/v1/me/agent-drafts/a%2Fb/confirm"),
        ("POST", "/v1/me/agent-drafts/../confirm"),
        ("POST", "/v1/me/agent-drafts/./confirm"),
        ("POST", "/v1/me/agent-drafts/a/b/confirm"),
        ("POST", "/v1/me/mandates?x=1"),
        ("POST", "/v1/me/mandates#x"),
        ("POST", "/v1/me/mandates/"),
        ("POST", "v1/me/mandates"),
        ("POST", "/v2/me/mandates"),
        // What the phone never draws: a version not written plainly, an id it doesn't read.
        ("POST", "/v1/tafs/t1/versions/0/live"),
        ("POST", "/v1/tafs/t1/versions/03/switch"),
        ("POST", "/v1/tafs/t1/versions/2147483648/live"),
        ("POST", "/v1/tafs/t1/versions/99999999999999999999/live"),
        ("POST", "/v1/tafs/t1/versions/+1/live"),
        ("POST", "/v1/tafs/t1/versions/-1/live"),
        ("POST", "/v1/tafs/t1/versions/v2/live"),
        ("POST", "/v1/tafs/t1/versions/1234567890123456789/live"),
        ("POST", "/v1/me/agent-drafts/a+b/confirm"),
        ("POST", "/v1/me/agent-drafts/a@b/confirm"),
    ] {
        assert_eq!(askable(method, path), None, "{method} {path}");
        assert!(Ask::of(method, path, b"{}").is_none(), "{method} {path}");
    }
}

#[test]
fn no_askable_route_is_one_kiff_never_asks() {
    // The never-askable check is a second wall: no route is on both lists, and this keeps it so.
    let drawn = |pattern: &str| {
        pattern
            .split('/')
            .map(|p| match p {
                "{n}" => "1",
                _ if p.starts_with('{') => "x",
                _ => p,
            })
            .collect::<Vec<_>>()
            .join("/")
    };
    for (a, never) in [
        (&ASKABLE[..], &NEVER_ASKABLE[..]),
        (&NEVER_ASKABLE[..], &ASKABLE[..]),
    ] {
        for r in a {
            let path = drawn(r.path);
            assert!(
                !never
                    .iter()
                    .any(|n| n.method == r.method && matches(n.path, &path)),
                "{} {}",
                r.method,
                r.path
            );
        }
    }
}

#[test]
fn acts_off_the_list_are_never_asked() {
    for act in [
        Act::SignOutDevice { device: "d".into() },
        Act::RemovePasskey {
            passkey: "p".into(),
        },
        Act::CreateGroup { name: "n".into() },
        Act::RemoveTaf { taf: "t1".into() },
        // An id that has to be escaped is a path KIFF won't take.
        Act::ConfirmDraft {
            draft: "a/b".into(),
            version: "v".into(),
            trial: false,
            kinds: None,
        },
        Act::MakeLive {
            taf: "..".into(),
            version: 2,
        },
    ] {
        assert!(Ask::of_act(&act).is_none(), "{act:?}");
    }
}

#[test]
fn a_body_kiff_wont_take_isnt_asked() {
    let path = "/v1/me/mandates";
    assert!(Ask::of("POST", path, &vec![b' '; MAX_BODY]).is_some());
    assert!(Ask::of("POST", path, &vec![b' '; MAX_BODY + 1]).is_none());
    assert!(Ask::of("POST", path, &[0xff, 0xfe]).is_none(), "not text");
    // A body within KIFF's limit whose escaping puts the whole ask past it.
    let quotes = vec![b'"'; MAX_BODY - 1024];
    assert!(
        Ask::of("POST", path, &quotes).is_none(),
        "escaped past the ask's limit"
    );
    assert!(Ask::of("POST", path, &vec![b'"'; 2048]).is_some());
}

#[test]
fn signed_by_the_device_key_over_the_asks_own_post() {
    let key = DeviceKey::generate();
    let ask = Ask::of_act(&confirm()).unwrap();
    let signed = ask.sign("t_acme", &key, AT).expect("signed");
    assert_eq!(signed.body(), ask.body());
    let (t, v1) = signed.header().split_once(",v1=").unwrap();
    assert_eq!(t, format!("t={AT}"));
    let public = VerifyingKey::from_public_key_der(&key.public_spki_der()).unwrap();
    let der = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, v1).unwrap();
    let sig = DerSignature::try_from(der.as_slice()).unwrap();
    let message = crate::passkey::request_v1("t_acme", "POST", ASKS_PATH, ask.body(), AT);
    assert!(public.verify(&message, &sig).is_ok());
    // Never over the act itself: the ask alone grants nothing, the phone's signature does.
    let (m, p, b) = confirm().request().unwrap();
    let act = crate::passkey::request_v1("t_acme", m, &p, &b, AT);
    assert!(public.verify(&act, &sig).is_err());
    assert!(ask.sign("", &key, AT).is_none(), "no tenant");
    assert!(ask.sign("t_acme", &key, "").is_none(), "no time");
}

#[test]
fn only_a_phone_session_asks() {
    let key = DeviceKey::generate().to_kept();
    assert!(may_ask(&session(ApprovalMode::Phone, Some("t_acme"), &key)));
    for mode in [ApprovalMode::View, ApprovalMode::Key, ApprovalMode::Passkey] {
        assert!(!may_ask(&session(mode, Some("t_acme"), &key)), "{mode:?}");
    }
    assert!(!may_ask(&session(ApprovalMode::Phone, None, &key)));
    assert!(!may_ask(&session(ApprovalMode::Phone, Some(""), &key)));
    assert!(!may_ask(&session(ApprovalMode::Phone, Some("t_acme"), "")));
    // A sign-in, never added with a phone, doesn't ask whatever it's called.
    let signed_in = KeptSession {
        paired: false,
        ..session(ApprovalMode::Phone, Some("t_acme"), &key)
    };
    assert!(!may_ask(&signed_in));
}

#[test]
fn a_phone_session_approves_nothing_here() {
    assert_eq!(ApprovalMode::from_kiff(Some("phone")), ApprovalMode::Phone);
    assert!(ApprovalMode::Phone.is_view_only());
    assert!(ApprovalMode::Phone.asks_phone());
    for word in [
        None,
        Some("view"),
        Some("key"),
        Some("passkey"),
        Some("Phone"),
    ] {
        assert!(!ApprovalMode::from_kiff(word).asks_phone(), "{word:?}");
    }
    // Kept as KIFF's word, and read back.
    let kept = serde_json::to_value(ApprovalMode::Phone).unwrap();
    assert_eq!(kept, json!("phone"));
}

#[test]
fn an_asks_end_is_a_time_as_rfc_3339_writes_one() {
    // As KIFF's Go writes expires_at, RFC 3339's other ways, and what isn't a time; the Windows
    // core takes and refuses the same.
    let cases = [
        ("2026-12-15T01:05:00Z", true),
        ("2026-12-15T01:00:00.123456789Z", true),
        ("2026-12-15T01:00:00.000000007Z", true),
        ("2026-12-15T01:00:00.1Z", true),
        ("2026-12-15T02:00:00+01:00", true),
        ("2026-12-14T15:30:00-09:30", true),
        ("9999-12-31T23:59:59.999999999Z", true),
        ("2026-12-15 01:00:00Z", true),
        ("2026-12-15t01:00:00z", true),
        ("2026-12-15T01:00:60Z", true),
        ("2026-12-15T01:00:00-00:00", true),
        ("2026-12-15T01:00:00", false),
        ("2026-12-15T01:00Z", false),
        ("2026-12-15", false),
        ("12/15/2026 01:00:00", false),
        ("Tue, 15 Dec 2026 01:00:00 GMT", false),
        ("2026-12-15T01:00:00+0100", false),
        ("2026-12-15T01:00:00.Z", false),
        (" 2026-12-15T01:00:00Z", false),
        ("2026-02-30T01:00:00Z", false),
        ("2026-12-15T25:00:00Z", false),
        ("soon", false),
    ];
    for (ends, time) in cases {
        let body = json!({"id": "ask_1", "status": "open", "expires_at": ends});
        let read = Asked::read(&serde_json::to_vec(&body).unwrap());
        assert_eq!(read.is_some(), time, "{ends}");
    }
}

#[test]
fn kiffs_answers_read_as_said() {
    let taken =
        Asked::read(br#"{"id":"ask_1","status":"open","expires_at":"2026-12-15T01:05:00Z"}"#)
            .unwrap();
    assert_eq!(taken.id, "ask_1");
    assert_eq!(taken.status, Status::Open);
    assert!(!taken.status.is_over());
    assert_eq!(taken.expires_at, "2026-12-15T01:05:00Z");
    assert_eq!(taken.path().as_deref(), Some("/v1/me/asks/ask_1"));
    let safe = Asked {
        id: "a.b~c_d-1".into(),
        ..taken.clone()
    };
    assert_eq!(safe.path().as_deref(), Some("/v1/me/asks/a.b~c_d-1"));
    for id in ["..", ".", "a/b", "a b", "a%2Fb", &"a".repeat(129)] {
        let odd = Asked {
            id: id.into(),
            ..taken.clone()
        };
        assert_eq!(odd.path(), None, "{id}");
    }
    for (word, status) in [
        ("done", Status::Done),
        ("declined", Status::Declined),
        ("expired", Status::Expired),
        ("ended", Status::Ended),
    ] {
        let body = json!({"id": "ask_1", "status": word, "created_at": "x", "expires_at": "2026-12-15T01:10:00Z", "ended_at": "z"});
        let read = Asked::read(&serde_json::to_vec(&body).unwrap()).unwrap();
        assert_eq!(read.status, status, "{word}");
        assert!(read.status.is_over(), "{word}");
    }
    // A word this app doesn't know: not known, never done, and waited on.
    for word in ["signed", "DONE", "signing"] {
        let body = json!({"id": "ask_1", "status": word, "expires_at": "2026-12-15T01:10:00Z"});
        let read = Asked::read(&serde_json::to_vec(&body).unwrap()).unwrap();
        assert_eq!(read.status, Status::NotKnown, "{word}");
        assert!(!read.status.is_over(), "{word}");
    }
    for body in [
        &br#"{"status":"open"}"#[..],
        br#"{"id":"","status":"open"}"#,
        br#"{"id":"ask_1"}"#,
        br#"{"id":7,"status":"open"}"#,
        // No end: KIFF always says one, and a wait with none would never stop.
        br#"{"id":"ask_1","status":"open"}"#,
        br#"{"id":"ask_1","status":"open","expires_at":""}"#,
        br#"{"id":"ask_1","status":"open","expires_at":7}"#,
        br#"{"id":"ask_1","status":"open","expires_at":"soon"}"#,
        b"not json",
    ] {
        assert!(
            Asked::read(body).is_none(),
            "{}",
            String::from_utf8_lossy(body)
        );
    }
}

#[test]
fn kiffs_refusals_read_by_status_and_word() {
    let r = |status, word: &str| {
        Refused::read(
            status,
            &serde_json::to_vec(&json!({"error": word, "detail": "x"})).unwrap(),
        )
    };
    assert_eq!(r(409, "ask_open"), Refused::AskOpen);
    assert_eq!(r(403, "asks_paused"), Refused::Paused);
    assert_eq!(r(403, "view_only"), Refused::ViewOnly);
    assert_eq!(r(400, "not_askable"), Refused::NotAskable);
    assert_eq!(r(503, "ask_unavailable"), Refused::Unavailable);
    assert_eq!(Refused::read(503, b""), Refused::Unavailable);
    assert_eq!(r(400, "invalid_request"), Refused::Other);
    assert_eq!(
        r(403, "ask_open"),
        Refused::Other,
        "the word with another status"
    );
    assert_eq!(Refused::read(500, b"oops"), Refused::Other);
}

/// `vectors/asks-ask.json`: the act's own request in, the ask this computer sends out, or none.
fn words() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

/// KIFF as the app's HTTP: each call answered in turn, and what was sent kept.
struct Fake {
    sent: Vec<SignedAsk>,
    read: Vec<String>,
    answers: Vec<Result<Answer, String>>,
}

impl Fake {
    fn answering(answers: Vec<Result<(u16, serde_json::Value), String>>) -> Fake {
        Fake {
            sent: vec![],
            read: vec![],
            answers: answers
                .into_iter()
                .map(|a| {
                    a.map(|(status, body)| Answer {
                        status,
                        body: serde_json::to_vec(&body).unwrap(),
                    })
                })
                .collect(),
        }
    }

    fn next(&mut self) -> Result<Answer, String> {
        assert!(!self.answers.is_empty(), "one call too many");
        self.answers.remove(0)
    }
}

impl Calls for Fake {
    fn send(&mut self, signed: &SignedAsk) -> Result<Answer, String> {
        self.sent.push(signed.clone());
        self.next()
    }

    fn read(&mut self, path: &str) -> Result<Answer, String> {
        self.read.push(path.into());
        self.next()
    }

    fn signed_at(&mut self) -> String {
        AT.into()
    }
}

fn open() -> serde_json::Value {
    json!({"id": "ask_1", "status": "open", "expires_at": "2026-12-15T01:10:00Z"})
}

#[test]
fn an_ask_sends_the_acts_request_signed_and_waits_on_kiffs_id() {
    let w = words();
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::Phone, Some("t_acme"), &key.to_kept());
    let mut kiff = Fake::answering(vec![Ok((201, open()))]);
    let sent = ask(&w, &kept, &confirm(), &mut kiff);
    assert_eq!(
        sent,
        Sent::Asked(Asked {
            id: "ask_1".into(),
            status: Status::Open,
            expires_at: "2026-12-15T01:10:00Z".into(),
        })
    );
    let expected = Ask::of_act(&confirm())
        .unwrap()
        .sign("t_acme", &key, AT)
        .unwrap();
    assert_eq!(kiff.sent.len(), 1);
    assert_eq!(kiff.sent[0].body(), expected.body());
    assert!(kiff.sent[0].header().starts_with(&format!("t={AT},v1=")));
}

#[test]
fn nothing_is_sent_for_a_session_that_may_not_ask_or_an_act_no_phone_is_asked_for() {
    let w = words();
    let key = DeviceKey::generate().to_kept();
    for kept in [
        session(ApprovalMode::View, Some("t_acme"), &key),
        session(ApprovalMode::Key, Some("t_acme"), &key),
        session(ApprovalMode::Phone, None, &key),
        session(ApprovalMode::Phone, Some("t_acme"), ""),
    ] {
        let mut kiff = Fake::answering(vec![]);
        assert_eq!(ask(&w, &kept, &confirm(), &mut kiff), Sent::NotAsked);
        assert!(kiff.sent.is_empty());
    }
    let kept = session(ApprovalMode::Phone, Some("t_acme"), &key);
    let off_list = Act::ConfirmDraft {
        draft: "../pairings".into(),
        version: "v3".into(),
        trial: false,
        kinds: None,
    };
    let mut kiff = Fake::answering(vec![]);
    assert_eq!(ask(&w, &kept, &off_list, &mut kiff), Sent::NotAsked);
    assert!(kiff.sent.is_empty());
}

#[test]
fn kiffs_refusals_end_the_ask_and_an_unreadable_taking_is_no_ask() {
    let w = words();
    let key = DeviceKey::generate().to_kept();
    let kept = session(ApprovalMode::Phone, Some("t_acme"), &key);
    let cases = [
        (
            Ok((409, json!({"error": "ask_open"}))),
            Sent::Refused(Refused::AskOpen),
        ),
        (
            Ok((403, json!({"error": "asks_paused"}))),
            Sent::Refused(Refused::Paused),
        ),
        (
            Ok((403, json!({"error": "view_only"}))),
            Sent::Refused(Refused::ViewOnly),
        ),
        (
            Ok((503, json!({"error": "ask_unavailable"}))),
            Sent::Refused(Refused::Unavailable),
        ),
        (Ok((401, json!({}))), Sent::SignedOut),
        (Err("offline".to_string()), Sent::Failed("offline".into())),
    ];
    for (answer, expected) in cases {
        let mut kiff = Fake::answering(vec![answer]);
        assert_eq!(ask(&w, &kept, &confirm(), &mut kiff), expected);
    }
    let unexpected = w.line("kiff.kiff_did_not_answer_expected").unwrap();
    // Each with an end, so only its id fails it: no id, an empty one, or one with no path of its own.
    let end = "2026-12-15T01:10:00Z";
    for body in [
        json!({"status": "open", "expires_at": end}),
        json!({"id": "..", "status": "open", "expires_at": end}),
        json!({"id": "a/b", "status": "open", "expires_at": end}),
        json!({"id": "", "status": "open", "expires_at": end}),
    ] {
        let mut kiff = Fake::answering(vec![Ok((201, body.clone()))]);
        assert_eq!(
            ask(&w, &kept, &confirm(), &mut kiff),
            Sent::Failed(unexpected.clone()),
            "{body}"
        );
    }
}

#[test]
fn checking_reads_the_ask_again_and_only_its_own_answer_counts() {
    let w = words();
    let asked = Asked::read(&serde_json::to_vec(&open()).unwrap()).unwrap();
    let mut kiff = Fake::answering(vec![Ok((
        200,
        json!({"id": "ask_1", "status": "done", "created_at": "x", "expires_at": "2026-12-15T01:10:00Z", "ended_at": "z"}),
    ))]);
    let now = check(&w, &asked, &mut kiff);
    assert_eq!(kiff.read, vec!["/v1/me/asks/ask_1".to_string()]);
    let Checked::Now(now) = now else {
        panic!("{now:?}")
    };
    assert_eq!(now.status, Status::Done);
    assert!(now.status.is_over());

    let unexpected = w.line("kiff.kiff_did_not_answer_expected").unwrap();
    let cases = [
        (
            Ok((
                200,
                json!({"id": "ask_2", "status": "done", "expires_at": "2026-12-15T01:10:00Z"}),
            )),
            Checked::Failed(unexpected.clone()),
        ),
        (
            Ok((200, json!({"id": "ask_1"}))),
            Checked::Failed(unexpected.clone()),
        ),
        (Ok((401, json!({}))), Checked::SignedOut),
        (
            Err("offline".to_string()),
            Checked::Failed("offline".into()),
        ),
    ];
    for (answer, expected) in cases {
        let mut kiff = Fake::answering(vec![answer]);
        assert_eq!(check(&w, &asked, &mut kiff), expected);
    }
    let mut kiff = Fake::answering(vec![Ok((404, json!({"error": "not_found"})))]);
    assert!(matches!(check(&w, &asked, &mut kiff), Checked::Failed(why) if !why.is_empty()));
    // A word this app doesn't know is read, and waited on: never done.
    let mut kiff = Fake::answering(vec![Ok((
        200,
        json!({"id": "ask_1", "status": "signed", "expires_at": "2026-12-15T01:10:00Z"}),
    ))]);
    assert!(
        matches!(check(&w, &asked, &mut kiff), Checked::Now(a) if a.status == Status::NotKnown && !a.status.is_over())
    );
    // An id that names another route is never read.
    let dots = Asked {
        id: "..".into(),
        ..asked.clone()
    };
    let mut kiff = Fake::answering(vec![]);
    assert_eq!(check(&w, &dots, &mut kiff), Checked::Failed(unexpected));
    assert!(kiff.read.is_empty());
}
