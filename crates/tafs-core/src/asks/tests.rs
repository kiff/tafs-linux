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
        coach: None,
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
        coach: None,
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
        coach: None,
    };
    assert!(Ask::of_act(&spaced).is_none());
}

/// Attack: an act stands on a list of this app's that KIFF's has moved on from, and its person reads that it can't be done.
/// The ask goes to KIFF, which decides, and it names the act's own server and nothing else.
#[test]
fn any_act_with_a_request_of_its_own_is_put_to_kiff() {
    for (act, url) in [
        (
            Act::SignOutDevice { device: "d".into() },
            "https://api.kiff.dev/v1/me/devices/d",
        ),
        (
            Act::CreateGroup { name: "n".into() },
            "https://api.kiff.dev/v1/groups",
        ),
        (
            Act::Resume {
                agent: Some("a1".into()),
            },
            "https://api.kiff.dev/v1/agents/a1/resume",
        ),
        (
            Act::RemoveTaf { taf: "t1".into() },
            "https://cloud.tafs.kiff.dev/v1/tafs/t1",
        ),
    ] {
        let ask = Ask::of_act(&act).unwrap_or_else(|| panic!("{act:?}"));
        let v: serde_json::Value = serde_json::from_slice(ask.body()).unwrap();
        assert_eq!(v["url"], url, "{act:?}");
        let (method, _, body) = act.request().unwrap();
        assert_eq!(
            (v["method"].as_str(), v["body"].as_str()),
            (Some(method), std::str::from_utf8(&body).ok())
        );
    }
    for act in [
        // planque's, and one whose id would have to be escaped: this computer has no request to put to KIFF.
        Act::Disconnect { grant: "g1".into() },
        Act::SignOutDevice {
            device: "a/b".into(),
        },
    ] {
        assert!(Ask::of_act(&act).is_none(), "{act:?}");
    }
}

/// Attack: a refused ask is offered again though it's done elsewhere, or KIFF's "ask" is taken for a way on from an ask.
#[test]
fn a_refused_ask_says_how_the_act_goes_on() {
    use crate::go_on::GoOn;
    let read = |word: &str| {
        Refused::read(
            400,
            format!(r#"{{"error":"not_askable","go_on":"{word}"}}"#).as_bytes(),
        )
    };
    assert_eq!(read("on_phone"), Refused::GoesOn(GoOn::OnPhone));
    assert_eq!(read("not_yet"), Refused::GoesOn(GoOn::NotYet));
    assert_eq!(read("sign"), Refused::GoesOn(GoOn::Sign));
    assert_eq!(read("add_phone"), Refused::NoPhone);
    assert_eq!(read("ask"), Refused::NotAskable);
    assert_eq!(read("later"), Refused::NotAskable);
    assert_eq!(
        Refused::read(409, br#"{"error":"ask_open","go_on":"on_phone"}"#),
        Refused::AskOpen
    );
}

#[test]
fn a_body_kiff_wont_take_isnt_asked() {
    let path = "/v1/me/mandates";
    assert!(Ask::to(Service::Kiff, "POST", path, &vec![b' '; MAX_BODY]).is_some());
    assert!(Ask::to(Service::Kiff, "POST", path, &vec![b' '; MAX_BODY + 1]).is_none());
    assert!(
        Ask::to(Service::Kiff, "POST", path, &[0xff, 0xfe]).is_none(),
        "not text"
    );
    // A body within KIFF's limit whose escaping puts the whole ask past it.
    let quotes = vec![b'"'; MAX_BODY - 1024];
    assert!(
        Ask::to(Service::Kiff, "POST", path, &quotes).is_none(),
        "escaped past the ask's limit"
    );
    assert!(Ask::to(Service::Kiff, "POST", path, &vec![b'"'; 2048]).is_some());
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
fn any_session_with_a_device_key_asks_and_kiff_says_which_phone() {
    // Whatever the mode, and paired or not: which phone is asked is KIFF's to say, the one that paired this computer or its person's
    // own, and 403 no_phone_to_ask when there's none.
    let key = DeviceKey::generate().to_kept();
    for mode in [
        ApprovalMode::Phone,
        ApprovalMode::View,
        ApprovalMode::Key,
        ApprovalMode::Passkey,
    ] {
        assert!(may_ask(&session(mode, Some("t_acme"), &key)), "{mode:?}");
    }
    assert!(!may_ask(&session(ApprovalMode::Phone, None, &key)));
    assert!(!may_ask(&session(ApprovalMode::Phone, Some(""), &key)));
    assert!(!may_ask(&session(ApprovalMode::Phone, Some("t_acme"), "")));
    // A sign-in, never added with a phone, doesn't ask whatever it's called.
    let signed_in = KeptSession {
        paired: false,
        ..session(ApprovalMode::Phone, Some("t_acme"), &key)
    };
    assert!(
        may_ask(&signed_in),
        "signed in through the browser: KIFF knows its person's own phone"
    );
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
        ("cancelled", Status::Cancelled),
        ("stale", Status::Stale),
    ] {
        let body = json!({"id": "ask_1", "status": word, "created_at": "x", "expires_at": "2026-12-15T01:10:00Z", "ended_at": "z"});
        let read = Asked::read(&serde_json::to_vec(&body).unwrap()).unwrap();
        assert_eq!(read.status, status, "{word}");
        assert!(read.status.is_over(), "{word}");
    }
    // Beside `done`, what the yes came to. Nothing there is how it was; a word this app doesn't know is never taken for done.
    for (came_to, status, over) in [
        (json!("taken"), Status::Done, true),
        (json!("acting"), Status::Finishing, false),
        (json!("refused"), Status::NotDone, true),
        (json!("unknown"), Status::Unsure, true),
        (json!("half"), Status::Unsure, true),
        (json!(""), Status::Unsure, true),
        (json!(3), Status::Unsure, true),
    ] {
        let read = |word: &str| {
            let body = json!({"id": "ask_1", "status": word, "expires_at": "2026-12-15T01:10:00Z", "came_to": came_to});
            Asked::read(&serde_json::to_vec(&body).unwrap())
                .unwrap()
                .status
        };
        assert_eq!(read("done"), status, "{came_to}");
        assert_eq!(status.is_over(), over, "{came_to}");
        assert_eq!(read("open"), Status::Open, "{came_to}: of a yes alone");
        assert_eq!(
            status.may_be_done(),
            matches!(status, Status::Done | Status::Unsure)
        );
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
    assert_eq!(r(403, "no_phone_to_ask"), Refused::NoPhone);
    // With the phone's name, that phone is there and signed out: said with what to do, and asked again once it's done.
    for (name, line) in [
        (
            json!("Pixel 9"),
            "Your phone “Pixel 9” is signed out. Sign in there again, then ask again.",
        ),
        (
            json!(""),
            "You're signed out of tafs on your phone. Sign in there again, then ask again.",
        ),
        (
            json!("\u{200b}"),
            "You're signed out of tafs on your phone. Sign in there again, then ask again.",
        ),
    ] {
        let body = json!({"error": "no_phone_to_ask", "phone_name": name, "go_on": "add_phone", "detail": "x"});
        let body = serde_json::to_vec(&body).unwrap();
        let refused = Refused::read(403, &body);
        assert_eq!(refused, Refused::PhoneSignedOut);
        let s = shown_at(Some(&HeldAsk::Refused(refused, Refused::phone(403, &body))));
        assert_eq!(s.line.as_deref(), Some(line));
        assert!(s.ask_again && s.in_place && !s.asks && !s.approved);
    }
    assert_eq!(r(400, "not_askable"), Refused::NotAskable);
    assert_eq!(r(429, "asks_stale"), Refused::StaleCapped);
    assert_eq!(r(429, "too_many"), Refused::Other);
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
    cancelled: Vec<(String, String)>,
    here: Vec<(String, String, Vec<u8>, String)>,
    answers: Vec<Result<Answer, String>>,
}

impl Fake {
    fn answering(answers: Vec<Result<(u16, serde_json::Value), String>>) -> Fake {
        Fake {
            sent: vec![],
            read: vec![],
            cancelled: vec![],
            here: vec![],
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

    fn cancel(&mut self, path: &str, header: &str) -> Result<Answer, String> {
        self.cancelled.push((path.into(), header.into()));
        self.next()
    }

    fn sign_here(&mut self, s: &SignedHere) -> Result<Answer, String> {
        self.here.push((
            s.method().into(),
            s.path().into(),
            s.body().to_vec(),
            s.header().into(),
        ));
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
    let sent = ask(&w, &kept, &confirm(), None, &mut kiff);
    assert_eq!(
        sent,
        Sent::Asked(Asked {
            id: "ask_1".into(),
            status: Status::Open,
            expires_at: "2026-12-15T01:10:00Z".into(),
            phone_name: String::new(),
            told: None,
            others: vec![],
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
        session(ApprovalMode::Key, None, &key),
        session(ApprovalMode::Phone, None, &key),
        session(ApprovalMode::Phone, Some("t_acme"), ""),
    ] {
        let mut kiff = Fake::answering(vec![]);
        assert_eq!(ask(&w, &kept, &confirm(), None, &mut kiff), Sent::NotAsked);
        assert!(kiff.sent.is_empty());
    }
    let kept = session(ApprovalMode::Phone, Some("t_acme"), &key);
    let off_list = Act::ConfirmDraft {
        draft: "../pairings".into(),
        version: "v3".into(),
        trial: false,
        kinds: None,
        coach: None,
    };
    let mut kiff = Fake::answering(vec![]);
    assert_eq!(ask(&w, &kept, &off_list, None, &mut kiff), Sent::NotAsked);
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
            Sent::Refused(Refused::AskOpen, String::new()),
        ),
        (
            Ok((403, json!({"error": "asks_paused"}))),
            Sent::Refused(Refused::Paused, String::new()),
        ),
        (
            Ok((403, json!({"error": "view_only"}))),
            Sent::Refused(Refused::ViewOnly, String::new()),
        ),
        (
            Ok((503, json!({"error": "ask_unavailable"}))),
            Sent::Refused(Refused::Unavailable, String::new()),
        ),
        (Ok((401, json!({}))), Sent::SignedOut),
        (Err("offline".to_string()), Sent::Failed("offline".into())),
    ];
    for (answer, expected) in cases {
        let mut kiff = Fake::answering(vec![answer]);
        assert_eq!(ask(&w, &kept, &confirm(), None, &mut kiff), expected);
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
            ask(&w, &kept, &confirm(), None, &mut kiff),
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

#[test]
fn approving_a_held_call_once_is_asked_with_no_body_at_kiff() {
    // The phone reads the held call itself and signs its own answer over KIFF's record: the ask
    // names the hold, never its words.
    let ask = Ask::to(
        Service::Kiff,
        "POST",
        "/v1/me/card-exceptions/c_1/approve-once",
        b"",
    )
    .unwrap();
    let v: serde_json::Value = serde_json::from_slice(ask.body()).unwrap();
    assert_eq!(
        v,
        json!({"method": "POST", "url": format!("https://{KIFF_HOST}/v1/me/card-exceptions/c_1/approve-once"), "body": ""})
    );
    assert_eq!(
        std::str::from_utf8(ask.body()).unwrap(),
        format!(
            r#"{{"method":"POST","url":"https://{KIFF_HOST}/v1/me/card-exceptions/c_1/approve-once","body":""}}"#
        )
    );
    // From the dial's Approve once: the same ask, never the signed answer this computer can't make.
    let act = Act::ApproveOnce {
        call: "c_1".into(),
        accounting_version: Some(3),
    };
    assert_eq!(Ask::of_act(&act), Some(ask));
    // Coach's held install is approved only after this computer made the version live: never asked.
    let installed = Act::ApproveInstalled {
        call: "c_1".into(),
        accounting_version: Some(3),
    };
    assert!(Ask::of_act(&installed).is_none());
}

#[test]
fn the_phones_name_is_kiffs_drawn_with_nothing_hidden_and_capped() {
    let read = |name: serde_json::Value| {
        Asked::read(
            &serde_json::to_vec(&json!({"id": "ask_1", "status": "open", "expires_at": "2026-12-15T01:10:00Z", "phone_name": name})).unwrap(),
        )
        .unwrap()
        .phone_name
    };
    assert_eq!(read(json!("Sam's Pixel")), "Sam's Pixel");
    assert_eq!(read(json!(" \u{202e}Pixel\u{200b} ")), "Pixel");
    assert_eq!(read(json!(7)), "");
    assert_eq!(
        read(json!("p".repeat(100))),
        format!("{}…", "p".repeat(PHONE_NAME_LIMIT))
    );
    assert_eq!(
        read(json!("p".repeat(PHONE_NAME_LIMIT))),
        "p".repeat(PHONE_NAME_LIMIT)
    );
    let none =
        Asked::read(br#"{"id":"ask_1","status":"open","expires_at":"2026-12-15T01:10:00Z"}"#)
            .unwrap();
    assert_eq!(none.phone_name, "");
}

fn asked_open() -> Asked {
    Asked::read(&serde_json::to_vec(&open()).unwrap()).unwrap()
}

#[test]
fn cancel_is_signed_by_this_computer_with_no_body_and_reads_kiffs_cancelled_ask() {
    let w = words();
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::Key, Some("t_acme"), &key.to_kept());
    let mut kiff = Fake::answering(vec![Ok((
        200,
        json!({"id": "ask_1", "status": "cancelled", "expires_at": "2026-12-15T01:10:00Z"}),
    ))]);
    let done = cancel(&w, &kept, &asked_open(), &mut kiff);
    assert!(matches!(done, Checked::Now(a) if a.status == Status::Cancelled && a.status.is_over()));
    assert_eq!(kiff.cancelled.len(), 1);
    let (path, header) = &kiff.cancelled[0];
    assert_eq!(path, "/v1/me/asks/ask_1/cancel");
    let (t, v1) = header.split_once(",v1=").unwrap();
    assert_eq!(t, format!("t={AT}"));
    let public = VerifyingKey::from_public_key_der(&key.public_spki_der()).unwrap();
    let der = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, v1).unwrap();
    let sig = DerSignature::try_from(der.as_slice()).unwrap();
    let message = crate::passkey::request_v1("t_acme", "POST", path, &[], AT);
    assert!(public.verify(&message, &sig).is_ok());
}

#[test]
fn a_cancel_kiff_didnt_take_or_answered_for_another_ask_is_no_cancel() {
    let w = words();
    let key = DeviceKey::generate().to_kept();
    let kept = session(ApprovalMode::Phone, Some("t_acme"), &key);
    for (status, body) in [
        (409, json!({"error": "ask_not_open"})),
        (404, json!({"error": "not_found"})),
        (
            200,
            json!({"id": "ask_2", "status": "cancelled", "expires_at": "2026-12-15T01:10:00Z"}),
        ),
    ] {
        let mut kiff = Fake::answering(vec![Ok((status, body))]);
        assert!(
            matches!(
                cancel(&w, &kept, &asked_open(), &mut kiff),
                Checked::Failed(_)
            ),
            "{status}"
        );
    }
    let mut kiff = Fake::answering(vec![Ok((401, json!({})))]);
    assert_eq!(
        cancel(&w, &kept, &asked_open(), &mut kiff),
        Checked::SignedOut
    );
    // Nothing is cancelled for a session that may not ask, or an id naming another route.
    let mut kiff = Fake::answering(vec![]);
    let dots = Asked {
        id: "..".into(),
        ..asked_open()
    };
    assert!(matches!(
        cancel(&w, &kept, &dots, &mut kiff),
        Checked::Failed(_)
    ));
    assert!(matches!(
        cancel(
            &w,
            &session(ApprovalMode::Key, None, &key),
            &asked_open(),
            &mut kiff
        ),
        Checked::Failed(_)
    ));
    assert!(kiff.cancelled.is_empty());
}

#[test]
fn the_time_left_is_minutes_and_seconds_to_the_asks_end_never_below_zero_or_past_five() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-15T17:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    for (ends, shown) in [
        ("2026-12-15T17:05:00Z", Some("5:00")),
        ("2026-12-15T17:04:12Z", Some("4:12")),
        ("2026-12-15T17:00:09.900Z", Some("0:09")),
        ("2026-12-15T18:04:12+01:00", Some("4:12")),
        ("2026-12-15T16:59:00Z", Some("0:00")),
        ("2026-12-15T19:00:00Z", Some("5:00")),
        ("2026-12-15", None),
    ] {
        let asked = Asked {
            expires_at: ends.into(),
            ..asked_open()
        };
        assert_eq!(left(&asked, now).as_deref(), shown, "{ends}");
    }
}

#[test]
fn each_end_and_refusal_says_what_happened_in_one_line() {
    assert_eq!(end_key(Status::Done), Some("approval.ask_approved_on"));
    assert_eq!(end_key(Status::Declined), Some("approval.ask_declined_on"));
    assert_eq!(end_key(Status::Expired), Some("approval.ask_no_answer"));
    assert_eq!(
        end_key(Status::Ended),
        Some("approval.device_can_not_approve_approve")
    );
    assert_eq!(end_key(Status::Stale), Some("approval.ask_stale"));
    for status in [Status::Open, Status::Cancelled, Status::NotKnown] {
        assert_eq!(end_key(status), None, "{status:?}");
    }
    for (status, again) in [
        (Status::Finishing, false),
        (Status::NotDone, true),
        (Status::Unsure, true),
        (Status::Declined, true),
        (Status::Expired, true),
        (Status::Stale, true),
        (Status::Done, false),
        (Status::Ended, false),
        (Status::Cancelled, false),
        (Status::Open, false),
        (Status::NotKnown, false),
    ] {
        assert_eq!(offers_again(status), again, "{status:?}");
    }
    assert_eq!(refused_key(Refused::Paused), Some("approval.ask_paused"));
    assert_eq!(
        refused_key(Refused::NoPhone),
        Some("approval.device_can_not_approve_approve")
    );
    for refused in [
        Refused::AskOpen,
        Refused::ViewOnly,
        Refused::NotAskable,
        Refused::Unavailable,
        Refused::Other,
    ] {
        assert_eq!(refused_key(refused), None, "{refused:?}");
    }
}

/// The pinned English, with the ask's lines (kiff/tafs's approval.json).
fn ask_words() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

fn shown_at(ask: Option<&HeldAsk>) -> Shown {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-15T17:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    shown(&ask_words(), ask, now)
}

fn held(status: Status, phone: &str) -> HeldAsk {
    HeldAsk::Asked(Asked {
        id: "a1".into(),
        status,
        expires_at: "2026-12-15T17:04:12Z".into(),
        phone_name: phone.into(),
        told: None,
        others: vec![],
    })
}

const DIDNT_GO: &str = "“Approve once” didn't go through.";
const CANT: &str =
    "This device can't approve. Approve on another device signed in to your account.";

#[test]
fn no_ask_yet_offers_the_button_that_asks() {
    assert_eq!(
        shown_at(None),
        Shown {
            asks: true,
            ..Shown::default()
        }
    );
}

#[test]
fn while_it_is_sent_the_button_stays_but_is_off() {
    let s = shown_at(Some(&HeldAsk::Sending));
    assert!(s.asks && s.busy && !s.cancel);
}

#[test]
fn an_open_ask_names_the_phone_counts_down_and_offers_cancel_only() {
    let s = shown_at(Some(&held(Status::Open, "Pixel 9")));
    assert_eq!(
        s.line.as_deref(),
        Some("Sent to Pixel 9. Open tafs there to answer it.")
    );
    assert_eq!(
        s.wait.as_deref(),
        Some("Confirm it with your face or fingerprint. 4:12 left.")
    );
    assert!(s.cancel && !s.asks && !s.ask_again);
}

/// Only a yes that was carried out, or is being, reads as one: a refused act and one that nobody knows of say so, with no mark of
/// approval; the two that are over can be asked for again, and only one that surely wasn't done can be declined. None of them turns into "no answer" when its time is up.
#[test]
fn what_a_yes_came_to_is_said() {
    for (status, approved, named, unnamed) in [
        (Status::Finishing, true, "Approved on Pixel 9. Finishing…", "Approved on your phone. Finishing…"),
        (
            Status::NotDone,
            false,
            "Approved on Pixel 9. It wasn't done: open it to see why.",
            "Approved on your phone. It wasn't done: open it to see why.",
        ),
        (
            Status::Unsure,
            false,
            "Approved on Pixel 9. Whether it was done isn't known: look at it before you ask again.",
            "Approved on your phone. Whether it was done isn't known: look at it before you ask again.",
        ),
    ] {
        for (phone, line) in [("Pixel 9", named), ("", unnamed)] {
            let ask = held(status, phone);
            let HeldAsk::Asked(asked) = &ask else { unreachable!() };
            let end = chrono::DateTime::parse_from_rfc3339(&asked.expires_at).unwrap().to_utc();
            for now in [end - chrono::Duration::seconds(60), end + chrono::Duration::seconds(600)] {
                let s = shown(&ask_words(), Some(&ask), now);
                assert_eq!(s.line.as_deref(), Some(line), "{status:?}");
                assert_eq!(s.approved, approved, "{status:?}");
                assert!(s.in_place && !s.asks && !s.cancel && s.wait.is_none(), "{status:?}");
                assert_eq!(s.ask_again, status != Status::Finishing, "{status:?}: a line alone leaves nothing to press");
                assert_eq!(s.decline, status == Status::NotDone, "{status:?}: one that may have been done isn't declined");
                assert_eq!(ask.under_way(now), status == Status::Finishing, "{status:?}: never sent twice while it's carried out");
            }
        }
    }
}

/// The panel stands where the buttons were while an ask is open and once it's over. Where nothing can be asked for, or the
/// ask never went, the card's own buttons are there, its Decline among them: a person is never left with a line alone.
#[test]
fn the_panel_takes_the_buttons_place_only_once_the_phone_is_asked() {
    for (status, approved) in [
        (Status::Open, false),
        (Status::Done, true),
        (Status::Declined, false),
        (Status::Expired, false),
        (Status::Stale, false),
        (Status::NotDone, false),
        (Status::Unsure, false),
    ] {
        let s = shown_at(Some(&held(status, "Pixel 9")));
        assert!(s.in_place && !s.asks, "{status:?}");
        assert_eq!(s.approved, approved, "{status:?}");
        assert!(s.cancel || s.approved || s.ask_again, "{status:?}");
    }
    let unread = HeldAsk::Unread(
        match held(Status::Open, "Pixel 9") {
            HeldAsk::Asked(a) => a,
            _ => unreachable!(),
        },
        "No connection.".into(),
    );
    let s = shown_at(Some(&unread));
    assert!(s.in_place && s.check_again && !s.approved);
    for ask in [
        HeldAsk::Sending,
        HeldAsk::Failed("No connection.".into()),
        held(Status::Cancelled, "Pixel 9"),
        held(Status::Ended, "Pixel 9"),
    ] {
        assert!(!shown_at(Some(&ask)).in_place, "{ask:?}");
    }
    assert!(!shown_at(None).in_place);
}

#[test]
fn a_status_this_app_doesnt_know_still_waits() {
    let s = shown_at(Some(&held(Status::NotKnown, "Pixel 9")));
    assert_eq!(
        s.line.as_deref(),
        Some("Sent to Pixel 9. Open tafs there to answer it.")
    );
    assert!(s.cancel);
}

#[test]
fn a_phone_with_no_name_reads_as_your_phone_in_whole_lines() {
    let s = shown_at(Some(&held(Status::Open, "")));
    assert_eq!(
        s.line.as_deref(),
        Some("Sent to your phone. Open tafs there to answer it.")
    );
    // A name with nothing left once cleaned is no name either, never "?"; a phone named "?" keeps it.
    assert_eq!(phone_name("\u{200b}\u{202e} "), "");
    let cleaned = shown_at(Some(&held(Status::Open, &phone_name("\u{200b}"))));
    assert_eq!(
        cleaned.line.as_deref(),
        Some("Sent to your phone. Open tafs there to answer it.")
    );
    assert_eq!(phone_name("?"), "?");
    // Each end that names the phone has its own nameless line; "can't approve" names none.
    for (status, line) in [
        (Status::Done, "Approved on your phone."),
        (
            Status::Declined,
            "Declined on your phone. Nothing was approved.",
        ),
        (
            Status::Expired,
            "No answer from your phone. Nothing was approved.",
        ),
        (Status::Ended, CANT),
    ] {
        let s = shown_at(Some(&held(status, "")));
        assert_eq!(s.line.as_deref(), Some(line), "{status:?}");
    }
}

#[test]
fn a_nameless_line_never_puts_a_device_into_a_sentence_in_any_language() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-15T17:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    for lang in crate::words::SHIPPED {
        let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
        let unnamed = w.line("settings.devices.unnamed").unwrap();
        for (ask, key) in [
            (held(Status::Open, ""), "approval.sent_to_device"),
            (held(Status::Done, ""), "approval.ask_approved_on"),
            (held(Status::Declined, ""), "approval.ask_declined_on"),
            (held(Status::Expired, ""), "approval.ask_no_answer"),
            (
                HeldAsk::Refused(Refused::Paused, String::new()),
                "approval.ask_paused",
            ),
        ] {
            let line = shown(&w, Some(&ask), now).line.unwrap_or_default();
            assert_eq!(
                line,
                w.line(&format!("{key}_unnamed")).unwrap(),
                "{lang}: {key}"
            );
            // Not the named line with "A device" put into it.
            assert_ne!(
                line,
                w.get(key, &[("device", &unnamed)]).unwrap(),
                "{lang}: {key}"
            );
            assert!(
                !line.is_empty() && !line.contains("{device}"),
                "{lang}: {key}: {line}"
            );
        }
    }
}

#[test]
fn an_ended_ask_says_how_with_ask_again_only_after_a_decline_or_no_answer() {
    for (status, line, again) in [
        (Status::Done, "Approved on Pixel 9.", false),
        (
            Status::Declined,
            "Declined on Pixel 9. Nothing was approved.",
            true,
        ),
        (
            Status::Expired,
            "No answer from Pixel 9. Nothing was approved.",
            true,
        ),
        (Status::Ended, CANT, false),
    ] {
        let s = shown_at(Some(&held(status, "Pixel 9")));
        assert_eq!(s.line.as_deref(), Some(line), "{status:?}");
        assert_eq!(s.ask_again, again, "{status:?}");
        assert!(s.wait.is_none() && !s.cancel && !s.asks, "{status:?}");
    }
}

#[test]
fn this_computers_own_cancel_puts_the_card_back_as_it_was() {
    assert_eq!(
        shown_at(Some(&held(Status::Cancelled, "Pixel 9"))),
        shown_at(None)
    );
}

#[test]
fn a_pause_says_how_its_ended_and_asks_again_once_it_is() {
    let s = shown_at(Some(&HeldAsk::Refused(Refused::Paused, String::new())));
    assert!(s
        .line
        .as_deref()
        .unwrap()
        .starts_with("This computer can't ask your phone for now."));
    assert!(s.how.unwrap().contains("Let this computer ask again"));
    assert!(!s.asks && s.ask_again && s.in_place);
}

/// Attack: an ask was refused for a pause, or there was no phone; that's mended on the phone, and the same button says the
/// old refusal for good. Only an ask that's on its way or may have been answered isn't sent anew.
#[test]
fn a_press_asks_anew_unless_an_ask_is_under_way() {
    let now = chrono::DateTime::parse_from_rfc3339("2026-12-15T17:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc);
    let HeldAsk::Asked(open) = held(Status::Open, "Pixel 9") else {
        unreachable!()
    };
    let end = chrono::DateTime::parse_from_rfc3339(&open.expires_at)
        .unwrap()
        .with_timezone(&chrono::Utc);
    let before = end - chrono::Duration::seconds(30);
    assert!(HeldAsk::Sending.under_way(now));
    assert!(HeldAsk::Unread(open.clone(), "Offline.".into()).under_way(now));
    assert!(HeldAsk::Asked(open.clone()).under_way(before));
    assert!(!HeldAsk::Asked(open).under_way(end + chrono::Duration::hours(1)));
    use crate::go_on::GoOn;
    for r in [
        Refused::Paused,
        Refused::NoPhone,
        Refused::GoesOn(GoOn::NotYet),
        Refused::NotAskable,
    ] {
        assert!(!HeldAsk::Refused(r, String::new()).under_way(now), "{r:?}");
    }
    for s in [Status::Done, Status::Declined, Status::Expired] {
        assert!(!held(s, "Pixel 9").under_way(before), "{s:?}");
    }
}

/// A taf's removal takes its Cards with it, which the phone's yes alone wouldn't: it's named, and not asked.
#[test]
fn an_act_with_more_to_do_says_where_on_the_phone_its_done() {
    let act = Act::RemoveTaf { taf: "t".into() };
    let line = on_the_phone(&words(), &act).unwrap();
    assert!(
        line.starts_with("This is done on your phone, in "),
        "{line}"
    );
}

#[test]
fn a_pause_names_the_phone_kiff_named() {
    let s = shown_at(Some(&HeldAsk::Refused(Refused::Paused, "Pixel 9".into())));
    assert!(s
        .line
        .as_deref()
        .unwrap()
        .starts_with("This computer can't ask Pixel 9 for now."));
    assert!(!s.asks);
}

#[test]
fn a_pause_carries_the_phone_kiff_names_drawn_as_an_asks() {
    let w = words();
    let key = DeviceKey::generate().to_kept();
    let kept = session(ApprovalMode::Phone, Some("t_acme"), &key);
    let mut kiff = Fake::answering(vec![Ok((
        403,
        json!({"error": "asks_paused", "phone_name": "Pixel\u{200B} 9", "detail": "x"}),
    ))]);
    assert_eq!(
        ask(&w, &kept, &confirm(), None, &mut kiff),
        Sent::Refused(Refused::Paused, "Pixel 9".into())
    );
    let body = |v: serde_json::Value| serde_json::to_vec(&v).unwrap();
    assert_eq!(
        Refused::phone(
            403,
            &body(json!({"error": "asks_paused", "phone_name": "x".repeat(70)}))
        ),
        format!("{}…", "x".repeat(64))
    );
    // Only a pause names the phone; any other refusal, a name that isn't text, or none at all,
    // names none.
    assert_eq!(
        Refused::phone(
            403,
            &body(json!({"error": "view_only", "phone_name": "Pixel 9"}))
        ),
        ""
    );
    assert_eq!(
        Refused::phone(403, &body(json!({"error": "asks_paused", "phone_name": 7}))),
        ""
    );
    assert_eq!(
        Refused::phone(403, &body(json!({"error": "asks_paused"}))),
        ""
    );
    assert_eq!(Refused::phone(403, b"not json"), "");
}

#[test]
fn no_phone_to_ask_says_this_device_cant_approve_and_asks_no_more() {
    for refused in [Refused::NoPhone, Refused::ViewOnly] {
        let s = shown_at(Some(&HeldAsk::Refused(refused, String::new())));
        assert_eq!(s.line.as_deref(), Some(CANT), "{refused:?}");
        assert!(!s.asks && !s.ask_again, "{refused:?}");
    }
}

#[test]
fn any_other_refusal_says_it_didnt_go_through_and_the_button_asks_again() {
    for refused in [
        Refused::AskOpen,
        // KIFF's own setting for planque's address was missing, and this said "this device can't approve".
        Refused::NotAskable,
        Refused::Unavailable,
        Refused::Other,
    ] {
        let s = shown_at(Some(&HeldAsk::Refused(refused, String::new())));
        assert_eq!(s.line.as_deref(), Some(DIDNT_GO), "{refused:?}");
        assert!(s.asks && !s.busy, "{refused:?}");
    }
}

/// Attack: the network goes while an ask waits, its phone approves it, and the card says "No answer. Nothing was sent." with
/// an Ask again that would ask twice. An ask that couldn't be read says that, and reads the same one again.
#[test]
fn an_ask_that_couldnt_be_read_never_says_no_answer() {
    let HeldAsk::Asked(asked) = held(Status::Open, "Pixel 9") else {
        unreachable!()
    };
    let s = shown_at(Some(&HeldAsk::Unread(
        asked,
        "It didn't reach the server.".into(),
    )));
    assert_eq!(
        s.line.as_deref(),
        Some("That request couldn't be read. It didn't reach the server.")
    );
    assert!(s.check_again && !s.ask_again && !s.asks && !s.cancel && s.wait.is_none());
}

#[test]
fn an_ask_that_didnt_get_there_says_why_and_the_button_asks_again() {
    let s = shown_at(Some(&HeldAsk::Failed("It didn't reach the server.".into())));
    assert_eq!(
        s.line.as_deref(),
        Some("“Approve once” didn't go through. It didn't reach the server.")
    );
    assert!(s.asks);
}

/// An ask KIFF last said was open (its later reads failed, or it hadn't said) waits until its end
/// and the grace, then says no answer came, with Ask again, and the countdown stops: never
/// "0:00 left" with Cancel for good.
#[test]
fn an_open_ask_past_its_end_and_the_grace_says_no_answer() {
    let at = |s: &str| {
        chrono::DateTime::parse_from_rfc3339(s)
            .unwrap()
            .with_timezone(&chrono::Utc)
    };
    for status in [Status::Open, Status::NotKnown] {
        let ask = held(status, "Pixel 9");
        let waiting = shown(&ask_words(), Some(&ask), at("2026-12-15T17:04:41Z"));
        assert_eq!(
            waiting.wait.as_deref(),
            Some("Confirm it with your face or fingerprint. 0:00 left."),
            "{status:?}"
        );
        assert!(waiting.cancel, "{status:?}");
        for now in ["2026-12-15T17:04:42Z", "2026-12-15T18:00:00Z"] {
            let s = shown(&ask_words(), Some(&ask), at(now));
            assert_eq!(
                s.line.as_deref(),
                Some("No answer from Pixel 9. Nothing was approved."),
                "{status:?} {now}"
            );
            assert!(
                s.ask_again && s.wait.is_none() && !s.cancel,
                "{status:?} {now}"
            );
        }
    }
    // An end that isn't a time is never past: it waits on KIFF's word.
    let HeldAsk::Asked(mut odd) = held(Status::Open, "Pixel 9") else {
        unreachable!()
    };
    odd.expires_at = "soon".into();
    assert!(!past_grace(&odd, at("2027-01-01T00:00:00Z")));
    // An end more than 5 minutes ahead counts as 5 minutes from now, as the countdown does.
    odd.expires_at = "2026-12-15T23:00:00Z".into();
    assert!(!past_grace(&odd, at("2026-12-15T17:00:00Z")));
}

#[test]
fn coachs_tools_step_is_asked_at_the_gateway_only_as_the_control_servers_tools() {
    let batch = r#"{"connections":[{"name":"coach_read","control":true,"url":"https://cloud.tafs.kiff.dev/mcp"}]}"#;
    let ask =
        Ask::of("POST", "/v1/connections/batch", batch.as_bytes()).expect("the batch is askable");
    let r: serde_json::Value = serde_json::from_slice(ask.body()).unwrap();
    assert_eq!(r["url"], "https://mcp.kiff.dev/v1/connections/batch");
    assert_eq!(r["body"], batch);
    for bad in [
        "",
        "{}",
        "[]",
        r#"{"connections":[]}"#,
        r#"{"connections":[{"name":"a"}]}"#,
        r#"{"connections":[{"name":"a","control":false}]}"#,
        r#"{"connections":[{"name":"a","control":true},{"name":"stripe","url":"https://mcp.vendor.example"}]}"#,
        r#"{"connections":[{"name":"a","control":"true"}]}"#,
        r#"{"connections":[{"name":"b"}],"connections":[{"name":"a","control":true}]}"#,
        r#"{"connections":[{"name":"a","control":false,"control":true}]}"#,
        r#"{"connections":[{"name":"a","control":true}]} {}"#,
    ] {
        assert!(
            Ask::of("POST", "/v1/connections/batch", bad.as_bytes()).is_none(),
            "{bad}"
        );
    }
}

const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const PROFILE: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const WORDS: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const GRANT: &str = "/v1/accounts/t1/grants/grt_AbCd-_0123456789/approve";

/// A Coach connection's approval at planque, asked of the phone (KIFF's `GrantApproveAskable`):
/// on planque's host, one of the account's grants by planque's id shape, its body the approve this
/// computer showed in its JCS bytes, hashes only.
#[test]
fn a_grants_approve_is_asked_at_planque_as_its_jcs_bytes() {
    let plain = grant_approve_body(DIGEST, None).unwrap();
    assert_eq!(plain, format!(r#"{{"digest":"{DIGEST}"}}"#).into_bytes());
    // A profile is asked by its own hash alone: its words' hash is in the phone's language, the
    // phone's to add when it signs.
    let profiled = grant_approve_body(DIGEST, Some(PROFILE)).unwrap();
    assert_eq!(
        profiled,
        format!(r#"{{"digest":"{DIGEST}","kiff_profile":{{"profile_sha256":"{PROFILE}"}}}}"#)
            .into_bytes()
    );
    for body in [&plain, &profiled] {
        assert!(grant_approve_askable(GRANT, "t1", body));
        let ask = Ask::of("POST", GRANT, body).unwrap();
        let v: serde_json::Value = serde_json::from_slice(ask.body()).unwrap();
        assert_eq!(v["url"], format!("https://planque.kiff.dev{GRANT}"));
        assert_eq!(v["body"], std::str::from_utf8(body).unwrap());
    }
}

#[test]
fn a_grants_approve_in_any_other_form_or_for_another_grant_is_never_asked() {
    let bad = [
        String::new(),
        "{}".into(),
        "null".into(),
        "[]".into(),
        format!(r#"{{ "digest":"{DIGEST}"}}"#),
        format!(r#"{{"digest":"{}"}}"#, DIGEST.to_uppercase()),
        format!(r#"{{"digest":"{}"}}"#, &DIGEST[..63]),
        format!(r#"{{"digest":"{DIGEST}","scope":"all"}}"#),
        format!(r#"{{"digest":"{DIGEST}","digest":"{DIGEST}"}}"#),
        format!(r#"{{"digest":"{DIGEST}"}} {{}}"#),
        // The same values, not in JCS order: the bytes KIFF closes on would differ.
        format!(r#"{{"kiff_profile":{{"profile_sha256":"{PROFILE}"}},"digest":"{DIGEST}"}}"#),
        // A words hash or language: the phone's to add, never this computer's.
        format!(
            r#"{{"digest":"{DIGEST}","kiff_profile":{{"profile_sha256":"{PROFILE}","words_sha256":"{WORDS}"}}}}"#
        ),
        format!(
            r#"{{"digest":"{DIGEST}","kiff_profile":{{"profile_sha256":"{PROFILE}","words_lang":"fr"}}}}"#
        ),
        format!(r#"{{"digest":"{DIGEST}","kiff_profile":{{}}}}"#),
        format!(
            r#"{{"digest":"{DIGEST}","kiff_profile":{{"profile_sha256":"{}"}}}}"#,
            "A".repeat(64)
        ),
        format!(
            r#"{{"digest":"{DIGEST}","kiff_profile":{{"profile_sha256":"{PROFILE}","words_sha256":"{WORDS}","words_lang":"fr"}}}}"#
        ),
        format!(
            r#"{{"digest":"{DIGEST}","kiff_profile":{{"profile_sha256":"{PROFILE}","words_lang":"","words_sha256":"{WORDS}"}}}}"#
        ),
        format!(
            r#"{{"digest":"{DIGEST}","kiff_profile":{{"lines":[],"profile_sha256":"{PROFILE}","words_sha256":"{WORDS}"}}}}"#
        ),
    ];
    for b in &bad {
        assert!(!grant_approve_askable(GRANT, "t1", b.as_bytes()), "{b}");
        assert!(Ask::of("POST", GRANT, b.as_bytes()).is_none(), "{b}");
    }
    let body = grant_approve_body(DIGEST, None).unwrap();
    // Another account's grant, or an id that isn't planque's shape, is never asked.
    assert!(!grant_approve_askable(GRANT, "t2", &body));
    assert!(!grant_approve_askable(GRANT, "", &body));
    for id in [
        "grt_short",
        "grt_AbCd-_01234567890",
        "gr_AbCd-_0123456789x",
        "grt_AbCd-_012345678.",
        "grt_AbCd-_012345678~",
    ] {
        let path = format!("/v1/accounts/t1/grants/{id}/approve");
        assert!(!grant_approve_askable(&path, "t1", &body), "{id}");
        assert!(Ask::of("POST", &path, &body).is_none(), "{id}");
    }
    // planque's other grant routes are never asked: the phone's own approve covers a site change,
    // scope or Setup's kinds. A fresh sign-in is asked only with its list's hash, and the yes over the
    // account it landed on only with that account's hash (below), never with an approve's body.
    for route in [
        "connect-fresh",
        "connect-landed",
        "confirm",
        "picking",
        "picked",
        "watch",
        "revoke",
    ] {
        let path = format!("/v1/accounts/t1/grants/grt_AbCd-_0123456789/{route}");
        assert!(Ask::of("POST", &path, &body).is_none(), "{route}");
    }
    assert!(grant_approve_body(&DIGEST.to_uppercase(), None).is_none());
    assert!(grant_approve_body(DIGEST, Some(&PROFILE[..63])).is_none());
}

#[test]
fn a_grants_approve_is_asked_only_for_the_sessions_own_account() {
    let w = words();
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::Phone, Some("t1"), &key.to_kept());
    let body = grant_approve_body(DIGEST, None).unwrap();
    let mut other = Fake::answering(vec![]);
    let path = "/v1/accounts/t2/grants/grt_AbCd-_0123456789/approve";
    assert_eq!(
        ask_grant(&w, &kept, path, &body, None, &mut other),
        Sent::NotAsked
    );
    assert!(other.sent.is_empty());
    let mut kiff = Fake::answering(vec![Ok((201, open()))]);
    assert!(matches!(
        ask_grant(&w, &kept, GRANT, &body, None, &mut kiff),
        Sent::Asked(_)
    ));
    assert_eq!(kiff.sent.len(), 1);
    let v: serde_json::Value = serde_json::from_slice(kiff.sent[0].body()).unwrap();
    assert_eq!(v["url"], format!("https://planque.kiff.dev{GRANT}"));
}

#[test]
fn five_stale_asks_this_hour_are_kiffs_own_refusal() {
    let w = words();
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::Phone, Some("t1"), &key.to_kept());
    let body = grant_approve_body(DIGEST, None).unwrap();
    let mut kiff = Fake::answering(vec![Ok((
        429,
        json!({"error": "asks_stale", "detail": "x"}),
    ))]);
    assert_eq!(
        ask_grant(&w, &kept, GRANT, &body, None, &mut kiff),
        Sent::Refused(Refused::StaleCapped, String::new())
    );
}

#[test]
fn a_grants_approve_path_names_the_account_and_the_grant() {
    assert_eq!(grant_approve_path("t1", "grt_AbCd-_0123456789"), GRANT);
    let body = grant_approve_body(DIGEST, Some(PROFILE)).unwrap();
    assert!(grant_approve_askable(
        &grant_approve_path("t1", "grt_AbCd-_0123456789"),
        "t1",
        &body
    ));
    // Another account's path is never the session's, whoever built it.
    assert!(!grant_approve_askable(
        &grant_approve_path("t2", "grt_AbCd-_0123456789"),
        "t1",
        &body
    ));
}

#[test]
fn every_ask_holds_a_grants_approve_to_the_sessions_own_account() {
    // ask_grant, the only caller that names a grant, and the one send path under every ask: a path
    // that isn't a grant's approve is no grant ask, and another account's is refused unsigned.
    let w = words();
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::Phone, Some("t1"), &key.to_kept());
    let body = grant_approve_body(DIGEST, None).unwrap();
    let mut kiff = Fake::answering(vec![]);
    assert_eq!(
        ask_grant(&w, &kept, "/v1/connections/batch", &body, None, &mut kiff),
        Sent::NotAsked
    );
    let other = session(ApprovalMode::Phone, Some("t2"), &key.to_kept());
    assert_eq!(
        ask_grant(&w, &other, GRANT, &body, None, &mut kiff),
        Sent::NotAsked
    );
    assert!(kiff.sent.is_empty());
}

/// Attack: a computer is told that an act is done on the phone and still offers to ask for it, or says only that something
/// went wrong.
#[test]
fn an_act_that_isnt_asked_for_says_where_its_done_and_never_asks_again() {
    use crate::go_on::GoOn;
    let w = words();
    let device = Act::SignOutDevice { device: "d".into() };
    let now = chrono::Utc::now();
    let refused = |r| HeldAsk::Refused(r, String::new());
    for (r, line) in [
        (
            Refused::GoesOn(GoOn::OnPhone),
            "This is done on your phone, in Devices.",
        ),
        (
            Refused::GoesOn(GoOn::NotYet),
            "Your phone's tafs app can't show this one yet. Do it on your phone, in Devices.",
        ),
        (
            Refused::GoesOn(GoOn::Sign),
            "This device can't approve. Approve on another device signed in to your account.",
        ),
        (
            Refused::NotAskable,
            "This device can't approve. Approve on another device signed in to your account.",
        ),
    ] {
        let shown = shown_act(&w, Some(&refused(r)), now, &device);
        assert_eq!(shown.line.as_deref(), Some(line), "{r:?}");
        assert!(!shown.asks && !shown.ask_again && !shown.cancel, "{r:?}");
    }
    // One that didn't get there may be asked again.
    assert!(shown_act(&w, Some(&HeldAsk::Failed("Offline.".into())), now, &device).asks);
}

/// Attack: a request written by hand goes to the phone in an act's place. Two have no act here, each in its own form; every
/// other ask is made from its act.
#[test]
fn a_request_with_no_act_of_its_own_is_the_tools_batch_or_a_grants_approve() {
    for (method, path) in [
        ("POST", "/v1/me/agent-drafts"),
        ("POST", "/v1/me/agent-drafts/d1/confirm"),
        ("POST", "/v1/me/mandates"),
        ("POST", "/v1/me/devices/x/lift-ask-pause"),
        ("POST", "/v1/connections"),
        ("POST", "/v1/connections/coach"),
        ("DELETE", "/v1/connections/batch"),
        ("POST", "/v1/me/asks"),
    ] {
        assert!(Ask::of(method, path, b"{}").is_none(), "{method} {path}");
        assert!(Ask::of(method, path, b"").is_none(), "{method} {path}");
    }
}

/// A phone-mode computer's plain act, and one that the phone signs.
fn plain_act() -> Act {
    Act::CreateGroup {
        name: "Workshop".into(),
    }
}

#[test]
fn an_act_is_signed_here_only_on_kiffs_own_sign_and_once() {
    let w = words();
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::Phone, Some("t_acme"), &key.to_kept());
    let sign = || Ok((400, json!({"error": "not_askable", "go_on": "sign"})));
    let act = plain_act();
    let (method, path, body) = request_of(&act).unwrap();

    let mut kiff = Fake::answering(vec![sign(), Ok((201, json!({"id": "grp_1"})))]);
    assert_eq!(press(&w, &kept, &act, None, &mut kiff), Sent::DoneHere);
    assert_eq!(kiff.sent.len(), 1, "asked first");
    let [(m, p, b, header)] = &kiff.here[..] else {
        panic!("sent {} times", kiff.here.len());
    };
    assert_eq!((m.as_str(), p, b), (method, &path, &body));
    // The device key's own signature, over this request and no other.
    let message = crate::passkey::request_v1("t_acme", method, &path, &body, AT);
    let signature = header.strip_prefix(&format!("t={AT},v1=")).unwrap();
    use base64::Engine;
    use p256::ecdsa::signature::Verifier;
    use p256::pkcs8::DecodePublicKey;
    let signature = base64::engine::general_purpose::STANDARD
        .decode(signature)
        .unwrap();
    let signature = p256::ecdsa::DerSignature::try_from(&signature[..]).unwrap();
    p256::ecdsa::VerifyingKey::from_public_key_der(&key.public_spki_der())
        .unwrap()
        .verify(&message, &signature)
        .unwrap();

    // Asked, kept on the phone, shut, or not said: never signed here.
    for (status, body) in [
        (201, open()),
        (400, json!({"error": "not_askable", "go_on": "ask"})),
        (400, json!({"error": "not_askable", "go_on": "on_phone"})),
        (400, json!({"error": "not_askable", "go_on": "not_yet"})),
        (400, json!({"error": "not_askable", "go_on": "add_phone"})),
        (400, json!({"error": "not_askable", "go_on": "Sign"})),
        (400, json!({"error": "not_askable"})),
        (403, json!({"error": "asks_paused", "go_on": "sign"})),
        (403, json!({"error": "view_only", "go_on": "sign"})),
        (409, json!({"error": "ask_open", "go_on": "sign"})),
        (401, json!({"go_on": "sign"})),
        (503, json!({"go_on": "sign"})),
    ] {
        let mut kiff = Fake::answering(vec![Ok((status, body.clone()))]);
        press(&w, &kept, &act, None, &mut kiff);
        assert!(kiff.here.is_empty(), "{status} {body}");
    }
    // tafs cloud takes no device key for its own acts, whatever was said.
    let mut kiff = Fake::answering(vec![sign()]);
    let at_cloud = Act::RemoveTaf {
        taf: "taf_1".into(),
    };
    assert!(at_cloud.at_cloud());
    press(&w, &kept, &at_cloud, None, &mut kiff);
    assert!(kiff.here.is_empty());
}

#[test]
fn a_signature_kiff_does_not_take_says_why_and_is_not_sent_again() {
    let w = words();
    let key = DeviceKey::generate().to_kept();
    let kept = session(ApprovalMode::Phone, Some("t_acme"), &key);
    for (answer, want) in [
        (Ok((401, json!({}))), Sent::SignedOut),
        (
            Ok((403, json!({"error": "view_only", "go_on": "on_phone"}))),
            Sent::Refused(Refused::GoesOn(GoOn::OnPhone), String::new()),
        ),
        (
            Ok((403, json!({"error": "view_only", "go_on": "add_phone"}))),
            Sent::Refused(Refused::NoPhone, String::new()),
        ),
        (
            Err("no way there".into()),
            Sent::Failed("no way there".into()),
        ),
    ] {
        let mut kiff = Fake::answering(vec![
            Ok((400, json!({"error": "not_askable", "go_on": "sign"}))),
            answer,
        ]);
        assert_eq!(press(&w, &kept, &plain_act(), None, &mut kiff), want);
        assert_eq!(kiff.here.len(), 1);
    }
    let mut kiff = Fake::answering(vec![
        Ok((400, json!({"error": "not_askable", "go_on": "sign"}))),
        Ok((403, json!({"error": "signature_required", "go_on": "sign"}))),
    ]);
    let Sent::Failed(why) = press(&w, &kept, &plain_act(), None, &mut kiff) else {
        panic!("said as done");
    };
    assert!(!why.is_empty());
    assert_eq!(kiff.here.len(), 1);
}

/// Attack: a computer that nobody paired asks again right after a decline. KIFF says when it may (`429 asks_wait`), and the card
/// said only that it didn't go through, with a button that fails for ten minutes.
#[test]
fn asked_again_too_soon_says_when_it_can() {
    let read = |body: Value| Refused::read(429, &serde_json::to_vec(&body).unwrap());
    let until = "2026-12-15T17:10:00Z";
    let at = chrono::DateTime::parse_from_rfc3339(until)
        .unwrap()
        .to_utc();
    let refused = read(json!({"error": "asks_wait", "retry_at": until, "detail": "x"}));
    assert_eq!(refused, Refused::TooSoon(at.timestamp()));
    // Between two minutes it's the later one: at the minute that's said, KIFF takes it.
    for (said, minutes) in [
        ("17:09:00Z", 9),
        ("17:09:00.5Z", 10),
        ("17:09:01Z", 10),
        ("17:09:59.9Z", 10),
        ("17:10:00+00:00", 10),
    ] {
        let read = read(json!({"error": "asks_wait", "retry_at": format!("2026-12-15T{said}")}));
        let hour = chrono::DateTime::parse_from_rfc3339("2026-12-15T17:00:00Z")
            .unwrap()
            .timestamp();
        assert_eq!(read, Refused::TooSoon(hour + minutes * 60), "{said}");
    }
    // No time, or none that can be read: nothing is promised.
    for body in [
        json!({"error": "asks_wait"}),
        json!({"error": "asks_wait", "retry_at": "soon"}),
        json!({"error": "asks_wait", "retry_at": 7}),
    ] {
        assert_eq!(read(body), Refused::Other);
    }
    let w = ask_words();
    let ask = HeldAsk::Refused(refused, String::new());
    let time = crate::account_time::short_time("en", &at);
    let s = shown_at(Some(&ask));
    assert_eq!(
        s.line,
        Some(format!(
            "Your phone was asked a moment ago. You can ask again at {time}."
        ))
    );
    assert!(s.in_place && s.ask_again && s.decline && !s.asks && !s.approved && !s.cancel);
    assert_eq!(
        shown_card(&w, Some(&ask), at - chrono::Duration::minutes(3), None),
        s
    );
}

/// Attack: nobody answered in time, a yes on the card in the phone's own chat still counts, and the computer says that nothing was
/// approved. Said of a card in Coach's chat alone: what a computer asks by itself ends with its ask.
#[test]
fn a_card_in_the_chat_can_still_be_answered_there() {
    let w = ask_words();
    let end = chrono::DateTime::parse_from_rfc3339("2026-12-15T17:04:12Z")
        .unwrap()
        .to_utc();
    for (phone, line) in [
        ("Pixel 9", "No answer from Pixel 9 yet. The card is still in the chat there, and you can answer it."),
        ("", "No answer from your phone yet. The card is still in the chat there, and you can answer it."),
    ] {
        for (status, now) in [(Status::Expired, end), (Status::Open, end + chrono::Duration::seconds(GRACE_SECONDS))] {
            let ask = held(status, phone);
            let (card, act) = (shown_card(&w, Some(&ask), now, None), shown_for(&w, Some(&ask), now, None));
            assert_eq!(card.line.as_deref(), Some(line));
            assert!(act.line.as_deref().unwrap().ends_with("Nothing was approved."));
            assert_eq!(card, Shown { line: card.line.clone(), ..act }, "the line alone");
        }
        // Any other end, and one that's still open, reads as everywhere.
        for status in [Status::Open, Status::Declined, Status::Stale, Status::Done, Status::NotDone, Status::Unsure, Status::Finishing] {
            let ask = held(status, phone);
            let now = end - chrono::Duration::minutes(1);
            assert_eq!(shown_card(&w, Some(&ask), now, None), shown_for(&w, Some(&ask), now, None), "{status:?}");
        }
    }
    assert_eq!(
        shown_card(&w, None, end, None),
        shown_for(&w, None, end, None)
    );
}

fn at(time: &str) -> chrono::DateTime<chrono::Utc> {
    time.parse().unwrap()
}

/// Attack: a request that ran out goes to the next phone changed, so that a yes there signs something else.
#[test]
fn it_goes_on_to_another_phone_as_the_very_same_request() {
    let w = words();
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::Key, Some("t_acme"), &key.to_kept());
    let on = OnTo {
        ask: "ask_1".into(),
        phone: "dev_2".into(),
    };
    let act = confirm();
    let mut kiff = Fake::answering(vec![Ok((201, open())), Ok((201, open()))]);
    ask(&w, &kept, &act, None, &mut kiff);
    ask(&w, &kept, &act, Some(&on), &mut kiff);
    let read =
        |n: usize| -> serde_json::Value { serde_json::from_slice(kiff.sent[n].body()).unwrap() };
    let (first, mut then) = (read(0), read(1));
    assert_eq!(first.get("other_phone"), None);
    assert_eq!(
        then.as_object_mut().unwrap().remove("other_phone").unwrap(),
        json!({"ask": "ask_1", "phone": "dev_2"})
    );
    assert_eq!(first, then);
    // Signed over what goes, the phone in it: nobody on the way picks another.
    assert_ne!(kiff.sent[0].header(), kiff.sent[1].header());
}

/// Attack: phones are listed for a request that still waits or got a No, one is left unmarked that KIFF calls new, or a phone with no id
/// can be tapped.
#[test]
fn the_other_phones_are_kiffs_and_only_once_it_ran_out() {
    let w = words();
    let now = at("2026-12-15T01:20:00Z");
    let asked = |status: &str| {
        Asked::read(
            &serde_json::to_vec(&json!({"id": "ask_1", "status": status, "expires_at": "2026-12-15T01:10:00Z", "phone_name": "Old",
                "other_phones": [{"id": "d2", "name": "Work", "added_at": "2026-12-14T09:00:00Z", "new": true},
                    {"id": "d1", "name": "Home", "added_at": "2026-10-01T09:00:00Z"}, {"name": "No id"}]}))
            .unwrap(),
        )
        .unwrap()
    };
    let listed = |status| {
        shown(&w, Some(&HeldAsk::Asked(asked(status))), now)
            .others
            .iter()
            .map(|p| (p.id.clone(), p.new))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        listed("expired"),
        [("d2".to_string(), true), ("d1".to_string(), false)]
    );
    for status in ["declined", "done", "cancelled", "ended"] {
        assert!(listed(status).is_empty(), "{status}");
    }
    // A KIFF that lists none: no such button.
    let none = Asked::read(br#"{"id":"a","status":"expired","expires_at":"2026-12-15T01:10:00Z"}"#)
        .unwrap();
    assert!(shown(&w, Some(&HeldAsk::Asked(none)), now)
        .others
        .is_empty());
}

/// Attack: it says "Sent to" a phone that took no alert, or takes that phone to be out of reach, though the request stands on
/// it and can be answered there; or says so where nobody knows.
#[test]
fn no_phone_told_is_said_as_it_is() {
    let w = words();
    let read = |status: &str, told: serde_json::Value| {
        let mut v = json!({"id": "ask_1", "status": status, "expires_at": "2026-12-15T01:10:00Z", "phone_name": "Pixel"});
        if !told.is_null() {
            v["told"] = told;
        }
        HeldAsk::Asked(Asked::read(&serde_json::to_vec(&v).unwrap()).unwrap())
    };
    let nobody = w.line("approval.no_phone_told").unwrap();
    let (before, after) = (at("2026-12-15T01:08:00Z"), at("2026-12-15T01:20:00Z"));
    let open = shown(&w, Some(&read("open", json!(false))), before);
    assert_eq!(open.line, w.line("approval.no_alert_open_there").ok());
    assert_ne!(open.line.as_ref(), Some(&nobody), "it isn't over yet");
    assert!(
        open.wait.is_some() && open.cancel,
        "it can still be answered"
    );
    for card in [shown, |w: &WordBook, a: Option<&HeldAsk>, n| {
        shown_card(w, a, n, None)
    }] {
        assert_eq!(
            card(&w, Some(&read("expired", json!(false))), after)
                .line
                .as_ref(),
            Some(&nobody)
        );
        for told in [json!(true), json!(null), json!("no")] {
            assert_ne!(
                card(&w, Some(&read("expired", told)), after).line.as_ref(),
                Some(&nobody)
            );
        }
    }
    let unknown = shown(&w, Some(&read("open", json!(null))), before);
    assert!(unknown.line.unwrap().contains("Pixel") && unknown.wait.is_some());
}

const FRESH: &str = "/v1/accounts/t1/grants/grt_AbCd-_0123456789/connect-fresh";
const LIST: &str = "a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4a1b2c3d4";

/// A fresh sign-in of a connection that signed out, asked of the phone (KIFF's `GrantApproveAskable`
/// with `freshSignIn`): planque's `connect-fresh` on the account's own grant, its body the approve's and
/// the hash of the list it brings back, in JCS bytes.
#[test]
fn a_fresh_sign_in_is_asked_at_planque_with_its_lists_hash() {
    let plain = grant_fresh_body(DIGEST, None, LIST).unwrap();
    assert_eq!(
        plain,
        format!(r#"{{"digest":"{DIGEST}","with_sha256":"{LIST}"}}"#).into_bytes()
    );
    let profiled = grant_fresh_body(DIGEST, Some(PROFILE), LIST).unwrap();
    assert_eq!(
        profiled,
        format!(
            r#"{{"digest":"{DIGEST}","kiff_profile":{{"profile_sha256":"{PROFILE}"}},"with_sha256":"{LIST}"}}"#
        )
        .into_bytes()
    );
    assert_eq!(grant_fresh_path("t1", "grt_AbCd-_0123456789"), FRESH);
    assert!(is_grant_fresh("POST", FRESH) && is_grant_approve("POST", FRESH));
    assert!(!is_grant_fresh("POST", GRANT) && !is_grant_fresh("GET", FRESH));
    for body in [&plain, &profiled] {
        assert!(grant_approve_askable(FRESH, "t1", body));
        let ask = Ask::of("POST", FRESH, body).unwrap();
        let v: serde_json::Value = serde_json::from_slice(ask.body()).unwrap();
        assert_eq!(v["url"], format!("https://planque.kiff.dev{FRESH}"));
        assert_eq!(v["body"], std::str::from_utf8(body).unwrap());
    }
}

/// Attack: a fresh sign-in's list hash rides on an approve, or a fresh sign-in goes with none, another
/// account's, an upper-case hash or a key of its own. Each is refused, as KIFF refuses it.
#[test]
fn a_fresh_sign_in_in_any_other_form_is_never_asked_and_no_approve_carries_a_list() {
    assert!(grant_fresh_body(DIGEST, None, &LIST.to_uppercase()).is_none());
    assert!(grant_fresh_body(DIGEST, None, &LIST[..63]).is_none());
    let with = format!(r#"{{"digest":"{DIGEST}","with_sha256":"{LIST}"}}"#);
    // An approve with a list: no.
    assert!(!grant_approve_askable(GRANT, "t1", with.as_bytes()));
    assert!(Ask::of("POST", GRANT, with.as_bytes()).is_none());
    let bad: Vec<String> = vec![
        // A fresh sign-in with no list, or one that isn't a hash.
        format!(r#"{{"digest":"{DIGEST}"}}"#),
        format!(r#"{{"digest":"{DIGEST}","with_sha256":null}}"#),
        format!(r#"{{"digest":"{DIGEST}","with_sha256":7}}"#),
        format!(
            r#"{{"digest":"{DIGEST}","with_sha256":"{}"}}"#,
            LIST.to_uppercase()
        ),
        format!(r#"{{"digest":"{DIGEST}","with_sha256":"{}"}}"#, &LIST[..63]),
        // Out of JCS order, twice, or with a key of its own.
        format!(r#"{{"with_sha256":"{LIST}","digest":"{DIGEST}"}}"#),
        format!(r#"{{"digest":"{DIGEST}","with_sha256":"{LIST}","with_sha256":"{LIST}"}}"#),
        format!(r#"{{"digest":"{DIGEST}","with_sha256":"{LIST}","moves":[]}}"#),
        format!(r#"{{"digest":"{DIGEST}","with_sha256":"{LIST}","fresh_moves_sha256":"{LIST}"}}"#),
    ];
    for b in &bad {
        assert!(!grant_approve_askable(FRESH, "t1", b.as_bytes()), "{b}");
        assert!(Ask::of("POST", FRESH, b.as_bytes()).is_none(), "{b}");
    }
    let body = grant_fresh_body(DIGEST, None, LIST).unwrap();
    // Another account's grant, none, or an id that isn't planque's shape, is never asked.
    assert!(!grant_approve_askable(FRESH, "t2", &body));
    assert!(!grant_approve_askable(FRESH, "", &body));
    let other = "/v1/accounts/t1/grants/grt_short/connect-fresh";
    assert!(!grant_approve_askable(other, "t1", &body));
    assert!(Ask::of("POST", other, &body).is_none());
    // Another route with the same body, or another method: no.
    for route in ["connect-freshly", "fresh", "connect-fresh/x"] {
        let path = format!("/v1/accounts/t1/grants/grt_AbCd-_0123456789/{route}");
        assert!(Ask::of("POST", &path, &body).is_none(), "{route}");
    }
    assert!(Ask::of("PUT", FRESH, &body).is_none());
}

#[test]
fn a_fresh_sign_in_is_asked_only_for_the_sessions_own_account() {
    let w = words();
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::Phone, Some("t1"), &key.to_kept());
    let body = grant_fresh_body(DIGEST, None, LIST).unwrap();
    let mut other = Fake::answering(vec![]);
    let path = "/v1/accounts/t2/grants/grt_AbCd-_0123456789/connect-fresh";
    assert_eq!(
        ask_grant(&w, &kept, path, &body, None, &mut other),
        Sent::NotAsked
    );
    assert!(other.sent.is_empty());
    let mut kiff = Fake::answering(vec![Ok((201, open()))]);
    assert!(matches!(
        ask_grant(&w, &kept, FRESH, &body, None, &mut kiff),
        Sent::Asked(_)
    ));
    let v: serde_json::Value = serde_json::from_slice(kiff.sent[0].body()).unwrap();
    assert_eq!(v["url"], format!("https://planque.kiff.dev{FRESH}"));
}

const LANDED: &str = "/v1/accounts/t1/grants/grt_AbCd-_0123456789/connect-landed";
const ACCOUNT: &str = "0f1e2d3c0f1e2d3c0f1e2d3c0f1e2d3c0f1e2d3c0f1e2d3c0f1e2d3c0f1e2d3c";

/// The yes over the account a fresh sign-in landed on, asked of the phone (KIFF's `GrantApproveAskable`, its
/// `drawnHash`): planque's `connect-landed` on the account's own grant, its body the approve's and the hash of the
/// account, its mode and the list, in JCS bytes.
#[test]
fn the_yes_over_the_account_a_sign_in_landed_on_is_asked_at_planque_with_its_hash() {
    let plain = grant_landed_body(DIGEST, None, ACCOUNT).unwrap();
    assert_eq!(
        plain,
        format!(r#"{{"digest":"{DIGEST}","landed_sha256":"{ACCOUNT}"}}"#).into_bytes()
    );
    let profiled = grant_landed_body(DIGEST, Some(PROFILE), ACCOUNT).unwrap();
    assert_eq!(
        profiled,
        format!(
            r#"{{"digest":"{DIGEST}","kiff_profile":{{"profile_sha256":"{PROFILE}"}},"landed_sha256":"{ACCOUNT}"}}"#
        )
        .into_bytes()
    );
    assert_eq!(grant_landed_path("t1", "grt_AbCd-_0123456789"), LANDED);
    assert!(is_grant_landed("POST", LANDED) && is_grant_approve("POST", LANDED));
    assert!(!is_grant_fresh("POST", LANDED) && !is_grant_landed("POST", FRESH));
    assert!(!is_grant_landed("POST", GRANT) && !is_grant_landed("GET", LANDED));
    for body in [&plain, &profiled] {
        assert!(grant_approve_askable(LANDED, "t1", body));
        let ask = Ask::of("POST", LANDED, body).unwrap();
        let v: serde_json::Value = serde_json::from_slice(ask.body()).unwrap();
        assert_eq!(v["url"], format!("https://planque.kiff.dev{LANDED}"));
        assert_eq!(v["body"], std::str::from_utf8(body).unwrap());
    }
}

/// Attack: the landed account's hash rides on an approve or a fresh sign-in, a fresh sign-in's list hash rides on the
/// landed yes, or the landed yes goes with none, another account's, an upper-case hash or a key of its own. Each is
/// refused, as KIFF refuses it.
#[test]
fn the_landed_yes_in_any_other_form_is_never_asked_and_no_other_route_carries_its_hash() {
    assert!(grant_landed_body(DIGEST, None, &ACCOUNT.to_uppercase()).is_none());
    assert!(grant_landed_body(DIGEST, None, &ACCOUNT[..63]).is_none());
    let landed = format!(r#"{{"digest":"{DIGEST}","landed_sha256":"{ACCOUNT}"}}"#);
    // An approve, or a fresh sign-in, with the landed hash: no.
    for path in [GRANT, FRESH] {
        assert!(
            !grant_approve_askable(path, "t1", landed.as_bytes()),
            "{path}"
        );
        assert!(Ask::of("POST", path, landed.as_bytes()).is_none(), "{path}");
    }
    let both =
        format!(r#"{{"digest":"{DIGEST}","landed_sha256":"{ACCOUNT}","with_sha256":"{LIST}"}}"#);
    assert!(!grant_approve_askable(FRESH, "t1", both.as_bytes()));
    let bad: Vec<String> = vec![
        // The landed yes with no hash, a fresh sign-in's list in its place, or one that isn't a hash.
        format!(r#"{{"digest":"{DIGEST}"}}"#),
        format!(r#"{{"digest":"{DIGEST}","with_sha256":"{LIST}"}}"#),
        both.clone(),
        format!(r#"{{"digest":"{DIGEST}","landed_sha256":null}}"#),
        format!(r#"{{"digest":"{DIGEST}","landed_sha256":7}}"#),
        format!(
            r#"{{"digest":"{DIGEST}","landed_sha256":"{}"}}"#,
            ACCOUNT.to_uppercase()
        ),
        format!(
            r#"{{"digest":"{DIGEST}","landed_sha256":"{}"}}"#,
            &ACCOUNT[..63]
        ),
        // Out of JCS order, twice, or with a key of its own: the account's name or id never goes in the ask.
        format!(r#"{{"landed_sha256":"{ACCOUNT}","digest":"{DIGEST}"}}"#),
        format!(
            r#"{{"digest":"{DIGEST}","landed_sha256":"{ACCOUNT}","landed_sha256":"{ACCOUNT}"}}"#
        ),
        format!(r#"{{"digest":"{DIGEST}","landed_sha256":"{ACCOUNT}","vendor_account":"acct_1"}}"#),
        format!(r#"{{"digest":"{DIGEST}","landed_sha256":"{ACCOUNT}","mode":"test"}}"#),
    ];
    for b in &bad {
        assert!(!grant_approve_askable(LANDED, "t1", b.as_bytes()), "{b}");
        assert!(Ask::of("POST", LANDED, b.as_bytes()).is_none(), "{b}");
    }
    let body = grant_landed_body(DIGEST, None, ACCOUNT).unwrap();
    // Another account's grant, none, or an id that isn't planque's shape, is never asked.
    assert!(!grant_approve_askable(LANDED, "t2", &body));
    assert!(!grant_approve_askable(LANDED, "", &body));
    let other = "/v1/accounts/t1/grants/grt_short/connect-landed";
    assert!(!grant_approve_askable(other, "t1", &body));
    assert!(Ask::of("POST", other, &body).is_none());
    // Another route with the same body, or another method: no.
    for route in ["connect-landedly", "landed", "connect-landed/x"] {
        let path = format!("/v1/accounts/t1/grants/grt_AbCd-_0123456789/{route}");
        assert!(Ask::of("POST", &path, &body).is_none(), "{route}");
    }
    assert!(Ask::of("PUT", LANDED, &body).is_none());
}

#[test]
fn the_landed_yes_is_asked_only_for_the_sessions_own_account() {
    let w = words();
    let key = DeviceKey::generate();
    let kept = session(ApprovalMode::Phone, Some("t1"), &key.to_kept());
    let body = grant_landed_body(DIGEST, None, ACCOUNT).unwrap();
    let mut other = Fake::answering(vec![]);
    let path = "/v1/accounts/t2/grants/grt_AbCd-_0123456789/connect-landed";
    assert_eq!(
        ask_grant(&w, &kept, path, &body, None, &mut other),
        Sent::NotAsked
    );
    assert!(other.sent.is_empty());
    let mut kiff = Fake::answering(vec![Ok((201, open()))]);
    assert!(matches!(
        ask_grant(&w, &kept, LANDED, &body, None, &mut kiff),
        Sent::Asked(_)
    ));
    let v: serde_json::Value = serde_json::from_slice(kiff.sent[0].body()).unwrap();
    assert_eq!(v["url"], format!("https://planque.kiff.dev{LANDED}"));
}
