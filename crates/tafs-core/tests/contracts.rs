//! tafs cloud's answers at the pin (`shared/contracts`), read with this app's own types: a field
//! the iPad requires and an answer lacks fails here, on the pin's move, before any screen.

use std::path::PathBuf;

use chrono::{Local, TimeZone};
use serde_json::Value;
use tafs_core::home::{self, Home};
use tafs_core::overview;
use tafs_core::sidebar::Tone;
use tafs_core::words::WordBook;

fn contract(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../shared/contracts")
        .join(name);
    let file: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("run tools/sync.sh first")).unwrap();
    serde_json::to_vec(&file["answer"]).unwrap()
}

fn en() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

#[test]
fn home_reads_as_the_ipad_reads_it() {
    let w = en();
    let h = Home::read(&contract("home.json")).expect("home.json reads");
    assert_eq!(h.tafs.len(), 1);
    assert_eq!(h.needs_you.as_ref().map(|n| n.count), Some(0));
    assert_eq!(h.headline_words().as_deref(), Some("0 tafs working."));
    let rae = home::taf(&w, &h.tafs[0]).unwrap();
    assert_eq!(rae.name, "Rae");
    // tafs cloud's words for its next run, where it would say Running.
    assert_eq!(rae.now, "Next run Fri 16 Oct 12:30");
    // tafs cloud flags what went wrong: the sidebar says it, in red, since its health is failing.
    assert_eq!(
        rae.health_now.as_deref(),
        Some("Its last 2 checks found work too big for one run, so nothing ran")
    );
    let row = home::row(&rae);
    assert_eq!(
        row.now,
        "Its last 2 checks found work too big for one run, so nothing ran"
    );
    assert_eq!(row.tone, Tone::No);
    // The Card in front: €800 left of its €1,000 today.
    let line = rae.card.as_ref().unwrap().line(&w).unwrap();
    assert_eq!(line.as_deref(), Some("€800 left today of €1,000"));
    // tafs cloud flags Rae's work (`work.attention`), so the Overview says what went wrong in
    // place of its next run; its last result is when it last ran, else nothing yet.
    let o = overview::lines(
        &w,
        &[home::overview_taf(&rae)],
        &[],
        0,
        "",
        chrono::Local::now(),
    )
    .unwrap();
    assert_eq!(
        o.rows[0].now,
        "Its last 2 checks found work too big for one run, so nothing ran"
    );
    assert_eq!(o.rows[0].last_result, "Nothing yet");
    // tafs cloud says it isn't relevant now (`relevant_now: false`): not in Your tafs, whatever
    // this computer's clock says, since the apps never work the rule out themselves.
    assert_eq!(rae.relevant_now, Some(false));
    let now = Local.with_ymd_and_hms(2026, 11, 15, 12, 0, 0).unwrap();
    assert!(!home::relevant(&rae, false, now));
    let then = Local.with_ymd_and_hms(2026, 10, 15, 20, 0, 0).unwrap();
    assert!(!home::relevant(&rae, true, then));
    // Only from a tafs cloud that doesn't send it: the old rule. It changed on 15 Oct, so it's
    // relevant that evening and not a month on.
    let older = home::Taf {
        relevant_now: None,
        ..rae.clone()
    };
    assert!(!home::relevant(&older, false, now));
    assert!(home::relevant(&older, false, then));
    // Its flag true: listed.
    let flagged = home::Taf {
        relevant_now: Some(true),
        ..rae.clone()
    };
    assert!(home::relevant(&flagged, false, now));
}

#[test]
fn a_paused_taf_reads_paused() {
    let w = en();
    let h = Home::read(&contract("home-paused.json")).expect("home-paused.json reads");
    let rae = home::taf(&w, &h.tafs[0]).unwrap();
    assert_eq!(rae.now, "Paused");
    // Its work isn't flagged and isn't idle: nothing said in place of Paused.
    assert_eq!(rae.health_now, None);
    assert_eq!(home::row(&rae).tone, Tone::Dim);
}

#[test]
fn a_field_the_ipad_requires_fails_the_read() {
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    answer["tafs"][0].as_object_mut().unwrap().remove("color");
    assert!(Home::read(&serde_json::to_vec(&answer).unwrap()).is_none());
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    answer["tafs"][0]["next_run"] = Value::String("Friday".into());
    assert!(Home::read(&serde_json::to_vec(&answer).unwrap()).is_none());
    // What the iPad reads leniently never fails it.
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    answer["tafs"][0]["health"] = Value::String("odd".into());
    answer["tafs"][0]["work"] = Value::Bool(true);
    answer["tafs"][0]["last_change"] = Value::from(12);
    answer["headline"] = Value::from(3);
    let h = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("lenient parts never fail");
    assert_eq!(h.headline_words(), None);
    assert_eq!(home::taf(&en(), &h.tafs[0]).unwrap().health_now, None);
}

#[test]
fn tafs_being_set_up_read_as_the_ipad_reads_them() {
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    // The contract sends `setting_up`, so `others` isn't drawn.
    assert!(Home::read(&serde_json::to_vec(&answer).unwrap())
        .unwrap()
        .other_agents()
        .is_empty());
    answer["setting_up"] = serde_json::json!([
        {"name": "Invoice chaser", "kiff_agent": "ic", "color": 3,
         "finish": {"taf": "coach", "session": "s1", "words": " Finish it "},
         "discard": {"words": {"button": "Discard", "yes": "Discard", "no": 4}, "cards": ["c1"]}},
        {"name": "Half", "finish": {"taf": "coach", "words": "No session"},
         "discard": {"words": {"button": "Discard"}}},
        {"kiff_agent": "nameless"},
        "not an item",
        {"name": 7}
    ]);
    let h = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("never fails Home");
    let s = h.setting_up();
    assert_eq!(
        s.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        ["Invoice chaser", "Half"]
    );
    assert_eq!(s[0].finish.as_deref(), Some("Finish it"));
    assert_eq!(
        s[0].discard
            .as_ref()
            .map(|d| (d.button.as_str(), d.no.as_str())),
        Some(("Discard", ""))
    );
    assert_eq!(s[0].row().key, "agent:ic");
    assert_eq!((s[1].finish.clone(), s[1].discard.clone()), (None, None));
    assert_eq!(s[1].row().key, "setting-up:Half");
    assert_eq!(s[1].row().now, "");
    // Without `setting_up`, every other agent is drawn.
    answer.as_object_mut().unwrap().remove("setting_up");
    answer["others"] = answer["tafs"].clone();
    let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
    assert!(h.setting_up().is_empty());
    assert_eq!(h.other_agents().len(), 1);
}

#[test]
fn each_state_in_the_apps_words() {
    let w = en();
    let base: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    let mut t = base["tafs"][0].clone();
    for (state, unscheduled, words, expect) in [
        ("waiting", false, Value::Null, "Waiting for you"),
        ("halted", false, Value::Null, "Halted · resume it from Halt"),
        ("working", true, Value::Null, "Works from its chat"),
        ("working", false, Value::Null, "Next run 12:30"),
        ("idle", false, Value::Null, "Acting under KIFF"),
        ("stopped", false, Value::Null, "Card not active"),
    ] {
        t["state"] = state.into();
        t["unscheduled"] = unscheduled.into();
        t["next_run_words"] = words;
        t["next_run"] = Local
            .with_ymd_and_hms(2026, 11, 15, 12, 30, 0)
            .unwrap()
            .to_rfc3339()
            .into();
        let h: home::HomeTaf = serde_json::from_value(t.clone()).unwrap();
        assert_eq!(home::taf(&w, &h).unwrap().now, expect, "{state}");
    }
    // A setup that stopped partway says tafs cloud's words in place of what it's doing.
    t["finish"] =
        serde_json::json!({ "taf": "t", "session": "s", "words": "Finish setting up Rae" });
    let h: home::HomeTaf = serde_json::from_value(t.clone()).unwrap();
    assert_eq!(home::taf(&w, &h).unwrap().now, "Finish setting up Rae");
}

#[test]
fn a_held_call_from_kiff_reads_as_the_ipad_shows_it() {
    use tafs_core::held::{held, read_held};
    use tafs_core::needs_you::{lines, Answers, Holder};
    let w = en();
    let body = br#"{"exceptions":[{"id":"exc_1","subject":"rae","action":"stripe_create_refund","entity_id":"tc_9","status":"held",
        "breaches":[{"outcome":"per_action_exceeded","reason":"over","limit":10000,"quantity":"sum(amount)","unit":"EUR","scale":2}],
        "parameters":{"amount":15000},"parameter_units":{"amount":{"unit":"EUR","scale":2}},"reason":null,"units_unavailable":false,
        "next_steps":[],"created_at":"2026-11-15T12:00:00Z","expires_at":"2026-11-15T12:10:00.000Z","accounting_version":3,
        "title":"Refund a payment","arguments":{"amount":15000,"payment_intent":"pi_123","kiff_about":"Order 1042"},
        "taf_about":"Order 1042","taf_reason":"Box arrived\ncrushed","can_approve_once":true}]}"#;
    let calls = read_held(body).expect("KIFF's held calls read");
    let call = held(&w, &calls[0], "taf-rae").unwrap();
    assert_eq!(call.summary, "Refund a payment");
    assert_eq!(call.amount.as_ref().unwrap().formatted(&w).unwrap(), "€150");
    // Why it's held is KIFF's own words: with no `reason_text`, the breach's outcome in words, never
    // its reason code as sent ("over").
    assert_eq!(call.reason, "Over the Card's limit for one action");
    // KIFF's `reason_text`, when it's there, as served.
    let served = String::from_utf8(body.to_vec()).unwrap().replace(
        r#""reason":null"#,
        r#""reason":null,"reason_text":"€150 is over the €100 limit for one call""#,
    );
    let with_text = read_held(served.as_bytes()).unwrap();
    assert_eq!(
        held(&w, &with_text[0], "taf-rae").unwrap().reason,
        "€150 is over the €100 limit for one call"
    );
    // With no `reason_text` the owner can't read why, so it's read only in part: Refuse only, as on
    // the iPhone. The rest of this card reads the served hold.
    assert!(call.partly_read && !call.approvable_once);
    let call = held(&w, &with_text[0], "taf-rae").unwrap();
    // Every argument KIFF keeps is written under Details, the one it also lists as a parameter
    // too (contracts/held-arguments.json): the amount line is its own, and no app leaves a figure
    // out on its own reading. KIFF's own `kiff_about` is left out.
    assert_eq!(call.details, ["amount: 15000", "payment_intent: pi_123"]);
    assert_eq!(call.taf_reason.as_deref(), Some("Box arrived crushed"));
    let rae = [Holder {
        key: "taf-rae",
        name: "Rae",
        initial: "R",
        color: 0,
    }];
    let n = lines(
        &w,
        std::slice::from_ref(&call),
        &rae,
        &tafs_core::needs_you::MayAnswer::Yes,
        true,
        false,
        call.expires_at - chrono::Duration::seconds(577),
    )
    .unwrap();
    assert_eq!(n.cards[0].remaining, "9:37 left");
    assert_eq!(n.cards[0].holder, "Rae");
    match &n.cards[0].answers {
        Answers::InKiff { page, button, .. } => {
            assert_eq!(page, "https://app.kiff.dev/needs-you/exc_1?lang=en");
            assert_eq!(button, "Answer in KIFF");
        }
        other => panic!("{other:?}"),
    }
    // Approve once passes it, so no Extra room; the hold's version is kept to sign.
    assert!(n.cards[0].approvable_once && !n.cards[0].extra_room);
    assert_eq!(n.cards[0].accounting_version, Some(3));
    // Over a total the Card keeps across calls: Extra room, only for someone who may answer and
    // manages Cards.
    let mut over = call.clone();
    over.approvable_once = false;
    let at = call.expires_at - chrono::Duration::seconds(60);
    let room = |may_answer, manages| {
        lines(
            &w,
            std::slice::from_ref(&over),
            &rae,
            may_answer,
            manages,
            false,
            at,
        )
        .unwrap()
        .cards[0]
            .extra_room
    };
    assert!(room(&tafs_core::needs_you::MayAnswer::Yes, true));
    assert!(!room(&tafs_core::needs_you::MayAnswer::Yes, false));
    assert!(!room(&tafs_core::needs_you::MayAnswer::No, true));
    // Lapsed: words, not buttons that can't work.
    let late = lines(
        &w,
        std::slice::from_ref(&call),
        &rae,
        &tafs_core::needs_you::MayAnswer::Yes,
        true,
        false,
        call.expires_at,
    )
    .unwrap();
    assert!(matches!(late.cards[0].answers, Answers::Expired(_)));
    assert_eq!(late.cards[0].remaining, "expired");
    // A held call missing a field the iPad requires is left out and counted, never the list.
    let one = tafs_core::held::read_held_each(br#"{"exceptions":[{"id":"x"}]}"#).unwrap();
    assert!(one.calls.is_empty());
    assert_eq!(one.unread, 1);
    // A body that isn't KIFF's list still fails the read: it's never taken for "nothing held".
    assert!(read_held(br#"{"held":[]}"#).is_none());
    assert!(read_held(b"not json").is_none());
}

/// KIFF's held list read each call on its own (`heldRead`): a call of a shape this app doesn't
/// read is left out and counted, and the others show, in KIFF's order.
#[test]
fn one_held_call_that_doesnt_read_leaves_the_others_in_needs_you() {
    use tafs_core::held::read_held_each;
    let daily = r#"{"id":"exc_day","subject":"rae","action":"send_email","entity_id":"e1","status":"held",
        "breaches":[{"outcome":"limit_reached","reason":null,"limit":20,"quantity":"count","unit":null,"scale":null,"used":20,"draw":1,"window":"calendar_day"}],
        "parameters":null,"reason":null,"parameter_units":null,"units_unavailable":null,"next_steps":null,
        "created_at":"2026-12-05T09:00:00Z","expires_at":null,"accounting_version":null}"#;
    let each = r#"{"id":"exc_each","subject":"rae","action":"send_email","entity_id":"e1","status":"held",
        "breaches":[{"outcome":"needs_approval","reason":"owner_ask","limit":null,"quantity":null,"unit":null,"scale":null,"used":null,"draw":null,"window":null}],
        "parameters":null,"reason":"owner_ask","parameter_units":null,"units_unavailable":null,"next_steps":null,
        "created_at":"2026-12-05T09:05:00Z","expires_at":"2026-12-05T09:20:00Z","accounting_version":null}"#;
    // A limit of the wrong type, and a call with no id.
    let wrong = daily
        .replace(r#""id":"exc_day""#, r#""id":"exc_bad""#)
        .replace(r#""limit":20"#, r#""limit":"twenty""#);
    let no_id = each.replace(r#""id":"exc_each","#, "");
    let body = format!(r#"{{"exceptions":[{daily},{wrong},{each},{no_id}]}}"#);
    let read = read_held_each(body.as_bytes()).expect("KIFF's list reads");
    let ids: Vec<_> = read.calls.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(ids, ["exc_day", "exc_each"]);
    assert_eq!(read.unread, 2);
    // The each-call hold keeps its approval window.
    assert_eq!(
        read.calls[1].expires_at.map(|t| t.to_rfc3339()),
        Some("2026-12-05T09:20:00+00:00".to_string())
    );
    // A list where none reads is empty, never a failed read.
    let none = read_held_each(format!(r#"{{"exceptions":[{wrong},{no_id}]}}"#).as_bytes()).unwrap();
    assert!(none.calls.is_empty());
    assert_eq!(none.unread, 2);
    // A body that isn't the list still fails.
    assert!(read_held_each(br#"{"exceptions":{}}"#).is_none());
}

#[test]
fn a_count_over_its_limit_reads_in_kiffs_words() {
    use tafs_core::held::{held, read_held};
    let w = en();
    let body = br#"{"exceptions":[{"id":"exc_2","subject":"rae","action":"send_email","entity_id":"e1","status":"held",
        "breaches":[{"outcome":"limit_reached","reason":null,"limit":20,"quantity":"count","unit":null,"scale":null,"used":20,"draw":1,"window":"calendar_day"}],
        "parameters":null,"reason":null,"parameter_units":null,"units_unavailable":null,"next_steps":null,
        "created_at":"2026-11-15T12:00:00Z","expires_at":null,"accounting_version":null}]}"#;
    let calls = read_held(body).unwrap();
    let call = held(&w, &calls[0], "taf-rae").unwrap();
    // No words of KIFF's for it: what the outcome means, never a count worded here.
    assert_eq!(call.reason, "Over the Card's total");
    assert_eq!(call.summary, "send email e1");
    assert_eq!(
        call.expires_at,
        calls[0].created_at.with_timezone(&Local) + chrono::Duration::minutes(10)
    );
}

/// A Card's money total: what's left is KIFF's `remaining` as served, €500 here, never the limit
/// minus the use (€1,000 − €200 = €800).
#[test]
fn a_cards_money_left_is_kiffs_remaining_on_home() {
    let w = en();
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    let total = &mut answer["tafs"][0]["card"]["cards"][0]["total"];
    total["limit"]["minor"] = 100000.into();
    total["used"]["minor"] = 20000.into();
    total["remaining"] = serde_json::json!({"minor": 50000, "unit": "EUR", "scale": 2});
    let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
    let line = home::taf(&w, &h.tafs[0])
        .unwrap()
        .card
        .unwrap()
        .line(&w)
        .unwrap()
        .unwrap();
    assert!(
        line.starts_with("€500 ") && !line.contains("€800"),
        "{line}"
    );
}

/// A Card's count of calls: what's left is KIFF's `remaining` as served, never the limit minus
/// the use; with none served, the limit and "use unavailable".
#[test]
fn a_cards_calls_left_are_kiffs_remaining_on_home() {
    let w = en();
    let line = |calls: Value| {
        let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
        let card = &mut answer["tafs"][0]["card"]["cards"][0];
        card.as_object_mut().unwrap().remove("total");
        card["calls"] = calls;
        let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
        home::taf(&w, &h.tafs[0])
            .unwrap()
            .card
            .unwrap()
            .line(&w)
            .unwrap()
            .unwrap()
    };
    // KIFF's 5, not 40 − 12.
    assert_eq!(
        line(
            serde_json::json!({"limit": 40, "used": 12, "remaining": 5, "window": "calendar_day"})
        ),
        "5 calls left today of 40"
    );
    let none = line(serde_json::json!({"limit": 40, "used": 12, "window": "calendar_day"}));
    assert!(none.starts_with("40 ") && !none.contains("28"), "{none}");
}

#[test]
fn a_scale_past_eighteen_is_unreadable_on_home_and_held_calls() {
    use tafs_core::held::{held, read_held};
    let w = en();
    for scale in [19, 64] {
        // Home: the Card's limit can't be read, so no figure, and nothing panics.
        let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
        answer["tafs"][0]["card"]["cards"][0]["total"]["limit"]["scale"] = scale.into();
        answer["tafs"][0]["card"]["cards"][0]["total"]["used"]["scale"] = scale.into();
        let h = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("still reads");
        let rae = home::taf(&w, &h.tafs[0]).unwrap();
        let line = rae.card.as_ref().unwrap().line(&w).unwrap();
        assert!(
            line.as_deref().is_none_or(|l| !l.contains('€')),
            "{scale}: {line:?}"
        );
        // What's left alone unreadable: use unavailable, never a figure from it or from the use.
        let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
        answer["tafs"][0]["card"]["cards"][0]["total"]["remaining"]["scale"] = scale.into();
        let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
        let line = home::taf(&w, &h.tafs[0])
            .unwrap()
            .card
            .unwrap()
            .line(&w)
            .unwrap()
            .unwrap();
        assert_eq!(line, "€1,000 a day · use unavailable");
        // A held call: no amount, and the reason doesn't use it.
        let body = format!(
            r#"{{"exceptions":[{{"id":"x","subject":"rae","action":"refund","entity_id":"e","status":"held",
            "breaches":[{{"outcome":"per_action_exceeded","reason":"over","limit":100,"quantity":"sum(amount)","unit":"EUR","scale":{scale}}}],
            "parameters":{{"amount":150}},"parameter_units":{{"amount":{{"unit":"EUR","scale":{scale}}}}},"reason":null,
            "units_unavailable":false,"next_steps":[],"created_at":"2026-11-15T12:00:00Z","expires_at":null,"accounting_version":1}}]}}"#
        );
        let calls = read_held(body.as_bytes()).unwrap();
        let call = held(&w, &calls[0], "rae").unwrap();
        assert_eq!(call.amount, None);
        assert_eq!(call.reason, "Over the Card's limit for one action");
    }
}

#[test]
fn a_tafs_cloud_tafs_activity_reads_as_sent() {
    use tafs_core::activity::{foot, ActivityPage, Foot};
    let page = ActivityPage::read(&contract("taf-activity.json")).expect("taf-activity.json reads");
    assert_eq!(
        page.filters
            .iter()
            .map(|f| f.title.as_str())
            .collect::<Vec<_>>(),
        ["All", "Done", "Held", "Refused"]
    );
    assert_eq!(page.groups[0].title, "Today");
    let e = &page.groups[0].entries[0];
    assert_eq!(
        (e.title.as_str(), e.detail.as_str(), e.time.as_str()),
        ("Read a case", "Done, within its Card", "12:00")
    );
    assert!(!e.call.held, "absent, read as not held");
    assert_eq!(
        foot(std::slice::from_ref(&page), None),
        Foot::End("Nothing older in this view".into())
    );
    assert_eq!(
        foot(&[], Some("It didn't reach the server.")),
        Foot::Error("It didn't reach the server.".into())
    );
    // A field tafs cloud's page requires and an answer lacks fails the read.
    let mut answer: Value = serde_json::from_slice(&contract("taf-activity.json")).unwrap();
    answer.as_object_mut().unwrap().remove("revision");
    assert!(ActivityPage::read(&serde_json::to_vec(&answer).unwrap()).is_none());
}

#[test]
fn a_tafs_runs_and_its_report_read_as_the_ipad_reads_them() {
    use tafs_core::access::{latest_session, read_report, read_runs};
    let runs = read_runs(&contract("taf-runs.json")).expect("taf-runs.json reads");
    assert_eq!(runs.len(), 2);
    assert_eq!(latest_session(&runs), Ok("sess3".into()));
    assert_eq!(
        runs[1].error.as_deref(),
        Some("The taf stopped before it finished: the app didn't answer.")
    );
    let report = read_report(&contract("taf-run-report.json")).expect("the report reads");
    assert_eq!(report.status, "idle");
    assert_eq!(
        report.counted.as_deref(),
        Some("From the Record — done: 5 · waiting for you: 1 · refused: 2")
    );
    let text = report.text;
    // The Overview's last result is the report's first line.
    let cloud = overview::CloudRun {
        report: Some(text),
        error: None,
        last_run: None,
    };
    assert_eq!(
        overview::last_result(&en(), Some(&cloud), &chrono::Utc::now()).unwrap(),
        "Evidence went on the disputes; one waits for you."
    );
}

/// The contract's run that stopped on an error, newest: its report is terminated with no answer,
/// so its card says why it stopped (tafs cloud's words), not only when it last ran.
#[test]
fn a_run_that_stopped_on_an_error_says_why_on_its_card() {
    use tafs_core::access::{latest_session, read_report, read_runs, reported};
    let runs = read_runs(&contract("taf-runs.json")).expect("taf-runs.json reads");
    let stopped = &runs[1..];
    assert_eq!(latest_session(stopped), Ok("sess1".into()));
    let stopped_report =
        read_report(&contract("taf-run-report-terminated.json")).expect("the report reads");
    assert_eq!(
        (
            stopped_report.status.as_str(),
            stopped_report.text.as_str(),
            stopped_report.counted.as_deref()
        ),
        (
            "terminated",
            "",
            Some("From the Record — done: 1 · refused: 1 · failed: 1")
        )
    );
    let report = reported(stopped, stopped_report.text);
    let why = "The taf stopped before it finished: the app didn't answer.";
    assert_eq!(report.error.as_deref(), Some(why));
    let cloud = overview::CloudRun {
        report: Some(report.text),
        error: report.error,
        last_run: Some(chrono::Utc::now()),
    };
    assert_eq!(
        overview::last_result(&en(), Some(&cloud), &chrono::Utc::now()).unwrap(),
        why
    );
    // The newest that started ended with no error: none, and its answer stands.
    let answer = read_report(&contract("taf-run-report.json"))
        .expect("the report reads")
        .text;
    let fine = reported(&runs, answer);
    assert_eq!(fine.error, None);
    assert_eq!(
        fine.text,
        "Evidence went on the disputes; one waits for you."
    );
}

/// A run with an answer shows its answer, even where tafs cloud also gave an error.
#[test]
fn its_answer_comes_before_its_error() {
    let cloud = overview::CloudRun {
        report: Some("Done: 3 refunds".into()),
        error: Some("Stopped".into()),
        last_run: Some(chrono::Utc::now()),
    };
    assert_eq!(
        overview::last_result(&en(), Some(&cloud), &chrono::Utc::now()).unwrap(),
        "Done: 3 refunds"
    );
}

#[test]
fn home_with_steps_and_coachs_waits() {
    use tafs_core::needs_you::{with_waits, NeedsYouLines};
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    answer["your_steps"] = serde_json::json!([{"handoff": "h1", "what": "Upload the receipt"}]);
    answer["coach_waiting"] = serde_json::json!([
        {"session": "c1", "words": {"line": "Coach waits", "open": "Open Coach"}},
        {"session": "c2", "words": {"line": "Coach asks", "open": "Open Coach"}},
        {"session": "", "words": {"line": "no chat", "open": "Open Coach"}},
        "not even an object"
    ]);
    answer["coach_waiting_clear"] = serde_json::json!({"words": {"button": "Set all aside", "title": "Set 2 aside?", "yes": "Set aside"}});
    let home = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("Home reads");
    let empty = NeedsYouLines {
        order: vec![],
        title: String::new(),
        cards: vec![],
        steps: vec![],
        coach: vec![],
        set_all_aside: None,
        opens_coach: false,
        sign_ins: vec![],
        reconnects: vec![],
        held_sends: vec![],
        your_turns: vec![],
        refusals: vec![],
        questions: vec![],
        happened: vec![],
        card_units: vec![],
        replies: vec![],
        held_unread: None,
        reading: false,
        empty: Some(("Nothing is waiting.".into(), String::new())),
    };
    let lines = with_waits(empty, &home, false, &|_| false);
    assert_eq!(lines.steps.len(), 1);
    // Coach's waits that can't be drawn are left out, and never fail Home.
    assert_eq!(lines.coach.len(), 2);
    assert!(lines.set_all_aside.is_some());
    assert_eq!(lines.empty, None);
    // A step without its handoff fails Home, as the iPad's decoder does.
    answer["your_steps"] = serde_json::json!([{"what": "no handoff"}]);
    assert!(Home::read(&serde_json::to_vec(&answer).unwrap()).is_none());
}

#[test]
fn home_with_hand_overs_in_planques_hosted_browser() {
    use tafs_core::needs_you::{with_waits, NeedsYouLines};
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    let words = serde_json::json!({"title": "Send this to shop.example?", "line": "Nothing has left yet.",
        "until": "Waiting until 14:32", "open": "Open", "not_now": "Not now"});
    answer["held_sends"] = serde_json::json!([
        {"kind": "send", "grant": "grt_1", "hand": "hh_1", "to": "shop.example", "since": "2026-12-16T13:22:00Z",
         "expires": "2026-12-16T13:32:00Z", "taf": {"id": "taf_1", "name": "Address updates"}, "words": words},
        {"kind": "send", "grant": "grt_1", "hand": "hh_2", "to": "https://shop.example/x", "since": "s",
         "expires": "e", "taf": {"id": "taf_1"}, "words": words},
        "not even an object"
    ]);
    answer["your_turns"] = serde_json::json!([
        {"grant": "grt_2", "hand": "hh_3", "site": "mail.example", "since": "2026-12-16T13:20:00Z",
         "taf": {"id": "taf_2", "name": "Inbox summaries"},
         "words": {"title": "Your turn on mail.example", "ask": "Accept the cookie choice", "open": "Open", "not_now": "Not now"}}
    ]);
    let home = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("Home reads");
    assert_eq!(
        home.held_sends.len(),
        1,
        "one that doesn't read is left out, never Home"
    );
    assert_eq!(home.your_turns.len(), 1);
    let empty = NeedsYouLines {
        order: vec![],
        title: String::new(),
        cards: vec![],
        steps: vec![],
        coach: vec![],
        set_all_aside: None,
        opens_coach: false,
        sign_ins: vec![],
        reconnects: vec![],
        held_sends: vec![],
        your_turns: vec![],
        refusals: vec![],
        questions: vec![],
        happened: vec![],
        card_units: vec![],
        replies: vec![],
        held_unread: None,
        reading: false,
        empty: Some(("Nothing is waiting.".into(), String::new())),
    };
    let lines = with_waits(empty.clone(), &home, false, &|_| false);
    assert_eq!(lines.held_sends[0].hand, "hh_1");
    assert_eq!(lines.your_turns[0].hand, "hh_3");
    assert_eq!(
        lines.empty, None,
        "a hand-over waiting is never \"Nothing is waiting\""
    );
    // A held send alone, or a turn alone, is still something waiting.
    for key in ["held_sends", "your_turns"] {
        let mut one = answer.clone();
        one[if key == "held_sends" {
            "your_turns"
        } else {
            "held_sends"
        }] = serde_json::json!([]);
        let home = Home::read(&serde_json::to_vec(&one).unwrap()).unwrap();
        assert_eq!(
            with_waits(empty.clone(), &home, false, &|_| false).empty,
            None,
            "{key}"
        );
    }
    // Neither: as before.
    answer["held_sends"] = Value::Null;
    answer["your_turns"] = serde_json::json!("nope");
    let home = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("Home reads");
    assert!(home.held_sends.is_empty() && home.your_turns.is_empty());
}

#[test]
fn did_this_happen_beside_the_rest() {
    use tafs_core::needs_you::{with_unproven, NeedsYouLines};
    use tafs_core::unproven::read_unproven;
    let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
    let empty = || NeedsYouLines {
        order: vec![],
        title: String::new(),
        cards: vec![],
        steps: vec![],
        coach: vec![],
        set_all_aside: None,
        opens_coach: false,
        sign_ins: vec![],
        reconnects: vec![],
        held_sends: vec![],
        your_turns: vec![],
        refusals: vec![],
        questions: vec![],
        happened: vec![],
        card_units: vec![],
        replies: vec![],
        held_unread: None,
        reading: false,
        empty: Some(("Nothing is waiting.".into(), String::new())),
    };
    // A call KIFF can't prove waits too: "Nothing is waiting." goes.
    let calls =
        read_unproven(br#"{"calls":[{"proposal":"p_1","title":"Refund a payment"}]}"#).unwrap();
    let lines = with_unproven(empty(), &w, &calls).unwrap();
    assert_eq!(lines.happened.len(), 1);
    assert_eq!(lines.happened[0].headline, "Refund a payment");
    assert_eq!(lines.empty, None);
    // None waiting: nothing drawn, and "Nothing is waiting." stays.
    let lines = with_unproven(empty(), &w, &[]).unwrap();
    assert!(lines.happened.is_empty());
    assert!(lines.empty.is_some());
}

#[test]
fn card_unit_requests_from_home() {
    use tafs_core::needs_you::{with_waits, NeedsYouLines};
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    let ask = serde_json::json!({
        "id": "exc-1", "kind": "card_unit", "taf": "taf-aaaa0000000000000000", "name": "Rae",
        "title": "Rae needs a USD limit", "words": "Its Card only allows EUR.",
        "history": "Tried 4 times", "action_title": "Add a USD limit", "dismiss_title": "Dismiss",
        "can_approve_once": false, "coach_text": "Add a USD limit for Rae."
    });
    answer["card_unit_exceptions"] = serde_json::json!([ask]);
    let home = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("Home reads");
    let empty = || NeedsYouLines {
        order: vec![],
        title: String::new(),
        cards: vec![],
        steps: vec![],
        coach: vec![],
        set_all_aside: None,
        opens_coach: false,
        sign_ins: vec![],
        reconnects: vec![],
        held_sends: vec![],
        your_turns: vec![],
        refusals: vec![],
        questions: vec![],
        happened: vec![],
        card_units: vec![],
        replies: vec![],
        held_unread: None,
        reading: false,
        empty: Some(("Nothing is waiting.".into(), String::new())),
    };
    // Someone who may use Coach and manages the taf: its Coach button; and "Nothing is waiting." goes.
    let lines = with_waits(empty(), &home, true, &|taf| {
        taf == "taf-aaaa0000000000000000"
    });
    assert_eq!(lines.card_units.len(), 1);
    let unit = &lines.card_units[0];
    assert_eq!(unit.title, "Rae needs a USD limit");
    assert_eq!(unit.words, "Its Card only allows EUR.");
    assert_eq!(unit.history, "Tried 4 times");
    assert_eq!(unit.discuss.as_deref(), Some("Add a USD limit"));
    // Discuss opens Coach on the request's taf.
    assert_eq!(
        unit.coach,
        Some(("taf-aaaa0000000000000000".into(), "Rae".into()))
    );
    assert_eq!(unit.dismiss, "Dismiss");
    assert_eq!(lines.empty, None);
    // Not managing it, or not using Coach: no Coach button, and no taf for Coach to open on.
    let lines = with_waits(empty(), &home, true, &|_| false);
    assert_eq!(lines.card_units[0].discuss, None);
    assert_eq!(lines.card_units[0].coach, None);
    let lines = with_waits(empty(), &home, false, &|_| true);
    assert_eq!(lines.card_units[0].discuss, None);
    assert_eq!(lines.card_units[0].coach, None);
    // Each field is the iPad's `let`: one missing fails Home, as its synthesized decoder does.
    let mut broken = ask.clone();
    broken.as_object_mut().unwrap().remove("history");
    answer["card_unit_exceptions"] = serde_json::json!([broken]);
    assert!(Home::read(&serde_json::to_vec(&answer).unwrap()).is_none());
}

/// Attack: a taf wrote a reply and waits for its person to send it, and Needs you says nothing of it, while it lists somebody
/// who knocked and waits on nobody; or "Set aside" takes another door's reply than the line says. Seen by hand: 25 counted, nine
/// rows, and twenty replies with none.
#[test]
fn a_reply_that_waits_has_its_row_and_a_knock_has_none() {
    use tafs_core::needs_you::{reply_path, with_held_replies, Named, NeedsYouLines};
    let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    // What's missing or of another kind reads as nothing to show.
    answer["tafs"][0]["doors"] = serde_json::json!([
        {"app": "slack", "open": true, "knocks": 2, "replies": 3, "reply_line": "Rae wrote to Ana Lima.",
         "reply_case": "c-1", "reply_run": "run_1", "reply_set_aside": "Set aside"},
        {"app": "email", "knocks": 1, "resting": "not a bool", "replies": 2, "reply_line": "Rae wrote to Ben."},
        {"knocks": "three", "replies": 0, "reply_line": "Sent already."},
        {"replies": "one", "reply_line": 4}
    ]);
    let read = |a: &Value| Home::read(&serde_json::to_vec(a).unwrap());
    let home = read(&answer).expect("Home reads");
    let doors = home.tafs[0].doors.clone().unwrap();
    assert!(doors[0].open && !doors[1].resting);
    assert_eq!((doors[2].knocks, doors[3].replies), (0, 0));
    let key = home.tafs[0].key();
    let newest = &home.held_replies()[&key];
    assert_eq!(newest.line, "Rae wrote to Ben.");
    assert_eq!(
        (&newest.case, &newest.aside),
        (&None, &None),
        "that door's own, or none"
    );
    // A knock made the taf relevant now, with nothing else, by the old rule: only for a tafs
    // cloud that doesn't say `relevant_now` itself.
    let mut taf = home::taf(&w, &home.tafs[0]).unwrap();
    assert!(taf.knocked);
    taf.relevant_now = None;
    let long_ago = Local.with_ymd_and_hms(2030, 1, 1, 12, 0, 0).unwrap();
    assert!(home::relevant(&taf, false, long_ago));

    answer["tafs"][0]["doors"].as_array_mut().unwrap().remove(1);
    let home_one = read(&answer).unwrap();
    let one = &home_one.held_replies()[&key];
    assert_eq!(one.line, "Rae wrote to Ana Lima.");
    assert_eq!(one.case.as_deref(), Some("c-1"));
    assert_eq!(one.aside, Some(("run_1".into(), "Set aside".into())));
    assert_eq!(
        reply_path("t a", "r/1"),
        "/v1/tafs/t%20a/doors/replies/r%2F1"
    );

    let empty = || NeedsYouLines {
        order: vec![],
        title: String::new(),
        cards: vec![],
        steps: vec![],
        coach: vec![],
        set_all_aside: None,
        opens_coach: false,
        sign_ins: vec![],
        reconnects: vec![],
        held_sends: vec![],
        your_turns: vec![],
        refusals: vec![],
        questions: vec![],
        happened: vec![],
        card_units: vec![],
        replies: vec![],
        held_unread: None,
        reading: false,
        empty: Some(("Nothing is waiting.".into(), String::new())),
    };
    let tafs = [
        Named {
            key: "t-other",
            name: "Sam",
            initial: "S",
            color: 2,
        },
        Named {
            key: &key,
            name: "Rae",
            initial: "R",
            color: 1,
        },
    ];
    let lines = with_held_replies(empty(), &w, &tafs, &home_one.held_replies()).unwrap();
    assert_eq!(lines.replies.len(), 1);
    assert_eq!(lines.replies[0].name, "Rae");
    assert_eq!(lines.replies[0].hint, "Opens Rae, where you answer it");
    assert_eq!(lines.empty, None);
    // Knocks alone: nothing waits.
    answer["tafs"][0]["doors"] = serde_json::json!([{"app": "slack", "open": true, "knocks": 20}]);
    let knocked = read(&answer).unwrap();
    let lines = with_held_replies(empty(), &w, &tafs, &knocked.held_replies()).unwrap();
    assert!(lines.replies.is_empty() && lines.empty.is_some());
    // A door that isn't an object fails Home, as the iPad's keyed decoder does.
    answer["tafs"][0]["doors"] = serde_json::json!(["slack"]);
    assert!(read(&answer).is_none());
}

#[test]
fn recipes_for_home_with_no_taf() {
    use tafs_core::recipes::{Recipes, Tint};
    // The pinned answer is Home's part, the recipes left out: it reads, and lists nothing.
    let mut answer: Value = serde_json::from_slice(&contract("recipes-home.json")).unwrap();
    let r = Recipes::read(&serde_json::to_vec(&answer).unwrap()).expect("the contract reads");
    assert_eq!(r.home_words(), Some("Pick a job for your first taf."));
    assert_eq!(
        r.home_own_words().unwrap().title,
        "Say it in your own words"
    );
    assert_eq!(r.hand_words(), Some("Hand it to Coach"));
    assert!(!r.home_lists_recipes());

    answer["categories"] = serde_json::json!([
        {"id": "money", "title": "Money", "color": {"light": "#B45309", "dark": "#F59E0B"}},
        {"id": "support", "title": "Support", "color": {"light": "orange", "dark": "#000000"}},
        {"id": "empty", "title": "Nothing in it"}
    ]);
    answer["recipes"] = serde_json::json!([
        {"id": "r1", "title": "Refunds", "category": "money", "headline": "Refunds wait days",
         "line": "Refunds within the Card.", "say": "Set up refunds",
         "card": {"allows": ["Refund up to €50"], "holds": ["Refunds over €50"], "never": [1]},
         "apps": [{"name": "Stripe", "logo": "/v1/logos/stripe"}, {"logo": "/v1/logos/x"}, {"name": "Gmail"}]},
        {"id": "r2", "title": "Inbox", "category": "support", "headline": "  ", "proved": "  Proved.  "}
    ]);
    let r = Recipes::read(&serde_json::to_vec(&answer).unwrap()).expect("reads");
    assert!(r.home_lists_recipes());
    // A colour either half of which isn't #RRGGBB is none.
    assert_eq!(
        r.categories[0].color,
        Some(Tint {
            light: 0xB45309,
            dark: 0xF59E0B
        })
    );
    assert_eq!(r.categories[1].color, None);
    // A category with no recipe isn't listed; tafs cloud's order otherwise.
    let groups = r.by_category();
    assert_eq!(
        groups
            .iter()
            .map(|(c, _)| c.id.as_str())
            .collect::<Vec<_>>(),
        ["money", "support"]
    );
    // Picked narrows; a pick no longer listed narrows nothing.
    assert_eq!(r.groups(Some("support")).len(), 1);
    assert_eq!(r.groups(Some("gone")).len(), 2);
    let refunds = &r.recipes[0];
    assert_eq!(refunds.lead(), "Refunds wait days");
    // An app without its name is left out; a zone the Card leaves empty, or can't read, isn't one.
    assert_eq!(
        refunds
            .apps
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>(),
        ["Stripe", "Gmail"]
    );
    let zones = r.zones(refunds);
    assert_eq!(
        zones.iter().map(|z| z.id).collect::<Vec<_>>(),
        ["allows", "holds"]
    );
    assert_eq!(zones[0].title, "Does on its own");
    // A blank headline leads with the title; words are trimmed.
    assert_eq!(r.recipes[1].lead(), "Inbox");
    assert_eq!(r.recipes[1].proved, "Proved.");

    // What the iPad requires, this requires: a recipe without its title, or a `line` that isn't
    // words, fails the read.
    let mut broken = answer.clone();
    broken["recipes"][0]
        .as_object_mut()
        .unwrap()
        .remove("title");
    assert!(Recipes::read(&serde_json::to_vec(&broken).unwrap()).is_none());
    let mut broken = answer.clone();
    broken["recipes"][1]["line"] = serde_json::json!(3);
    assert!(Recipes::read(&serde_json::to_vec(&broken).unwrap()).is_none());
    // What it forgives, this forgives: `home` or `labels` that can't be read are none.
    let mut odd = answer.clone();
    odd["labels"] = serde_json::json!("labels");
    let r = Recipes::read(&serde_json::to_vec(&odd).unwrap()).unwrap();
    assert!(r.labels.is_none());
    assert!(!r.home_lists_recipes());
}

#[test]
fn the_jobs_gallery() {
    use tafs_core::recipes::{Gallery, Labels};
    let answer = serde_json::json!({
        "categories": [
            {"id": "money", "title": "Money"},
            {"title": "no id"},
            "not even an object"
        ],
        "recipes": [
            {"id": "r1", "title": "Refunds", "category": "money", "headline": "Refunds wait days"},
            {"id": "r2", "title": "Chargebacks", "category": "money"},
            {"id": "r3", "category": "money"},
            {"id": "r4", "title": "Bad line", "category": "money", "line": 4}
        ],
        "strip": {"shown": true, "title": "Jobs to try", "ids": ["r2", "gone", "r1"]},
        "words": {"title": "New taf", "all": "All jobs", "own_words": "Say it in your own words",
                  "explore": "  Explore jobs  ", "see_all": "", "try": "Try it with Coach",
                  "sample": "What it reported"},
        "labels": {"allows": "Does on its own", "hand": "Hand it to Coach"}
    });
    let g = Gallery::read(&serde_json::to_vec(&answer).unwrap()).expect("reads");
    // A category or a recipe that can't be read is left out on its own; the rest stay.
    assert_eq!(g.categories.len(), 1);
    assert_eq!(
        g.recipes.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
        ["r1", "r2"]
    );
    // The strip in tafs cloud's order, an id the gallery doesn't list skipped.
    assert_eq!(
        g.strip_recipes()
            .iter()
            .map(|r| r.id.as_str())
            .collect::<Vec<_>>(),
        ["r2", "r1"]
    );
    // The strip shows every job: no "See all".
    assert_eq!(g.see_all(), None);
    assert_eq!(g.explore(), Some("Explore jobs"));
    assert_eq!(g.title(true), "Explore jobs");
    assert_eq!(g.title(false), "New taf");
    assert_eq!(
        g.hand_words(true, g.labels.as_ref()),
        Some("Try it with Coach")
    );
    assert_eq!(
        g.hand_words(false, g.labels.as_ref()),
        Some("Hand it to Coach")
    );
    assert_eq!(g.sample_label(), Some("What it reported"));
    assert_eq!(g.category_of(&g.recipes[0]).unwrap().title, "Money");
    // As recipes: its own labels, else the fallback's.
    let fallback = Labels {
        hand: "Fallback".into(),
        ..Default::default()
    };
    assert_eq!(
        g.as_recipes(Some(&fallback)).hand_words(),
        Some("Hand it to Coach")
    );
    let mut no_labels = g.clone();
    no_labels.labels = None;
    assert_eq!(
        no_labels.as_recipes(Some(&fallback)).hand_words(),
        Some("Fallback")
    );

    // A strip that hides, or shows fewer than all: "See all jobs", else "All jobs".
    let mut fewer = answer.clone();
    fewer["strip"]["ids"] = serde_json::json!(["r1"]);
    let g = Gallery::read(&serde_json::to_vec(&fewer).unwrap()).unwrap();
    assert_eq!(g.see_all(), Some("All jobs"));
    fewer["words"]["see_all"] = serde_json::json!("See all jobs");
    let g = Gallery::read(&serde_json::to_vec(&fewer).unwrap()).unwrap();
    assert_eq!(g.see_all(), Some("See all jobs"));
    fewer["strip"]["shown"] = serde_json::json!(false);
    let g = Gallery::read(&serde_json::to_vec(&fewer).unwrap()).unwrap();
    assert!(g.strip_recipes().is_empty());

    // Everything forgiven: words and strip that can't be read are empty; no jobs, no Explore row.
    let g = Gallery::read(br#"{"words": 3, "strip": "x", "recipes": "x"}"#).unwrap();
    assert_eq!(g.words.title, "");
    assert!(!g.strip.shown);
    assert_eq!(g.explore(), None);
    assert!(Gallery::read(b"[]").is_none());
}

/// Halt all's ⓘ sheet and Resume's line, beside the halt as tafs cloud's English serves them
/// (`GET /v1/halt`'s `sheet` and `held_line`): each read only when whole or words, and either
/// one wrong takes nothing of the halt with it.
#[test]
fn halt_all_s_sheet_and_resume_s_line_beside_the_halt() {
    use tafs_core::halt::{self, State};
    let halted = serde_json::json!({"state": "halted", "runtime": true, "kiff": true,
        "planque": true, "account": false});
    let read = |v: serde_json::Value| halt::read(&serde_json::to_vec(&v).unwrap()).expect("reads");
    let h = read(serde_json::json!({"halt": halted, "held_count": 3,
        "sheet": {"title": "Halt all", "sections": [
            {"heading": "What it does", "text": "Stops every taf at once, Coach included: nothing runs and nothing is sent until you resume."},
            {"heading": "What waits", "text": "Mail to their doors and app events wait, up to 48 hours. When you resume, they run on their own, oldest first. To keep a door's mail from running, close its door before you resume."},
            {"heading": "When to use it", "text": "When a taf does what it shouldn't and everything has to stop now. To stop one taf starting on its own, use Pause every start."}]},
        "held_line": "3 messages wait: they run as soon as you resume, oldest first."}));
    assert_eq!(h.state, State::Halted);
    let sheet = h.sheet.expect("the sheet, whole");
    assert_eq!(sheet.title, "Halt all");
    assert_eq!(
        sheet
            .sections
            .iter()
            .map(|s| s.heading.as_str())
            .collect::<Vec<_>>(),
        ["What it does", "What waits", "When to use it"]
    );
    assert_eq!(
        h.held_line.as_deref(),
        Some("3 messages wait: they run as soon as you resume, oldest first.")
    );
    // None served (a taf's own halt, nothing waiting, a language without the words): none.
    let plain = read(serde_json::json!({"halt": halted, "held_count": 0}));
    assert_eq!((plain.sheet, plain.held_line), (None, None));
    // Half a sheet, or a line that isn't words: none, and the halt is read all the same.
    for (sheet, line) in [
        (
            serde_json::json!({"title": "Halt all", "sections": [{"heading": "What it does", "text": " "}]}),
            serde_json::json!("  "),
        ),
        (
            serde_json::json!({"title": "", "sections": [{"heading": "a", "text": "b"}]}),
            serde_json::json!(3),
        ),
        (serde_json::json!("Halt all"), serde_json::json!(["x"])),
        (serde_json::json!([1]), serde_json::json!(null)),
    ] {
        let h = read(serde_json::json!({"halt": halted, "sheet": sheet, "held_line": line}));
        assert_eq!(h.state, State::Halted, "{sheet} {line}");
        assert_eq!((h.sheet, h.held_line), (None, None), "{sheet} {line}");
    }
}

/// The Halt all screens' fixture (`halt-all-held.json`) reads as tafs cloud answers it: halted,
/// with the sheet whole and Resume's line.
#[test]
fn the_halt_all_screens_fixture_reads_with_its_sheet_and_line() {
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../tafs-app/fixtures/halt-all-held.json")).unwrap();
    let h = tafs_core::halt::read(&serde_json::to_vec(&v["answer"]).unwrap()).expect("reads");
    assert_eq!(h.state, tafs_core::halt::State::Halted);
    assert_eq!(
        h.sheet.map(|s| (s.title, s.sections.len())),
        Some(("Halt all".to_string(), 3))
    );
    assert_eq!(
        h.held_line.as_deref(),
        Some("3 messages wait: they run as soon as you resume, oldest first.")
    );
}

#[test]
fn a_halt_as_tafs_cloud_answers_it() {
    use tafs_core::halt::{self, Action, State};
    let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
    let read = |v: serde_json::Value| halt::read(&serde_json::to_vec(&v).unwrap());
    // Halting: the parts that hold it, and Halt again.
    let h = read(
        serde_json::json!({"halt": {"state": "halting", "runtime": true, "kiff": true,
        "planque": false, "account": false}}),
    )
    .expect("reads");
    assert_eq!(h.state, State::Halting);
    let l = halt::lines(&w, &h, Some("Rae")).unwrap();
    assert_eq!(l.title, "Halt");
    assert_eq!(l.name, "Rae");
    assert_eq!(l.headline, "Halting…");
    let (who, parts) = l.parts.unwrap();
    assert_eq!(who, "Who holds the halt");
    assert_eq!(
        parts
            .iter()
            .map(|p| (p.held, p.status.as_str()))
            .collect::<Vec<_>>(),
        [(true, "Done"), (true, "Done"), (false, "Waiting")]
    );
    assert!(matches!(l.action, Action::Halting { .. }));

    // Running: no parts, and one tap to halt; the account's says "all".
    let running = halt::Halt::running();
    let l = halt::lines(&w, &running, None).unwrap();
    assert_eq!(l.title, "Halt all");
    assert_eq!(l.name, "All your tafs");
    assert_eq!(
        l.explanation,
        "Halting stops your tafs until you resume. A call already sent may still arrive."
    );
    assert_eq!(l.parts, None);
    assert_eq!(l.action, Action::Halt("Halt all now".into()));
    assert_eq!(
        halt::row(&w, &running, false).unwrap(),
        ("Halt".into(), "Stop it until you resume".into(), false)
    );

    // Halted: resuming is signed, so this computer says why; halted with the account, nothing.
    let halted = read(
        serde_json::json!({"halt": {"state": "halted", "halted_at": "2026-11-16T09:30:00Z",
        "runtime": true, "kiff": true, "planque": true, "account": false, "stopped": 2}}),
    )
    .unwrap();
    assert_eq!(halted.stopped, Some(2));
    let l = halt::lines(&w, &halted, Some("Rae")).unwrap();
    assert_eq!(l.headline, "Halted");
    assert!(l.explanation.starts_with("Since "));
    assert_eq!(
        l.action,
        Action::Resume {
            button: "Resume Rae".into(),
            why: "This device can't approve. Approve on another device signed in to your account."
                .into()
        }
    );
    let mut with_all = halted.clone();
    with_all.account = true;
    let l = halt::lines(&w, &with_all, Some("Rae")).unwrap();
    assert_eq!(l.action, Action::None);
    assert_eq!(
        l.with_all.as_deref(),
        Some("Halted with all your tafs. Resume them all to let it run.")
    );
    assert!(halt::row(&w, &halted, true).unwrap().2);

    // Read as the iPad's synthesized decoder: a state it doesn't know, a missing part, or a time
    // that isn't one fails the read.
    for bad in [
        serde_json::json!({"halt": {"state": "paused", "runtime": true, "kiff": true, "planque": true, "account": false}}),
        serde_json::json!({"halt": {"state": "halted", "runtime": true, "kiff": true, "account": false}}),
        serde_json::json!({"halt": {"state": "halted", "halted_at": "yesterday", "runtime": true, "kiff": true, "planque": true, "account": false}}),
        serde_json::json!({"state": "halted"}),
    ] {
        assert!(read(bad.clone()).is_none(), "{bad}");
    }
    // The paths, a taf's id as one segment.
    assert_eq!(halt::path(None), "/v1/halt");
    assert_eq!(halt::path(Some("taf-1")), "/v1/tafs/taf-1/halt");
    assert_eq!(halt::path(Some("a/b c")), "/v1/tafs/a%2Fb%20c/halt");
    assert_eq!(
        halt::not_halted(&w, false, "KIFF answered 503").unwrap(),
        "tafs couldn't halt it. KIFF answered 503"
    );
}

#[test]
fn the_record_searched() {
    use tafs_core::record_search::{self, RecordCase, Search, SearchPage};
    let activity: Value = serde_json::from_slice(&contract("taf-activity.json")).unwrap();
    let entry = activity["entries"]
        .get(0)
        .cloned()
        .unwrap_or_else(|| activity["groups"][0]["entries"][0].clone());
    let mut found = entry.clone();
    found["taf"] = serde_json::json!({"id": "taf-1", "name": "Rae"});
    found["about"] = serde_json::json!("Order #1042");
    let mut blank_about = found.clone();
    blank_about["about"] = serde_json::json!("  ");
    let page = SearchPage::read(
        &serde_json::to_vec(&serde_json::json!({
            "q": "1042", "hint": "Search an order, an invoice, an amount",
            "entries": [found, blank_about], "next_cursor": "c2", "none_words": "Nothing matched."
        }))
        .unwrap(),
    )
    .expect("reads");
    assert_eq!(page.hint, "Search an order, an invoice, an amount");
    assert_eq!(page.entries[0].taf_id, "taf-1");
    assert_eq!(page.entries[0].taf_name, "Rae");
    assert_eq!(page.entries[0].about.as_deref(), Some("Order #1042"));
    // A blank about opens no case.
    assert_eq!(page.entries[1].about, None);
    // No groups: every entry as one, untitled.
    let shown = page.shown_groups();
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].title, "");
    assert_eq!(shown[0].entries.len(), 2);
    // More follows: no end words yet; nothing matched only when every page is empty.
    let s = Search {
        q: "1042".into(),
        pages: vec![page],
        loading: false,
        error: None,
    };
    assert_eq!(s.next_cursor(), Some("c2"));
    assert_eq!(s.end_words(), None);
    assert_eq!(s.none_words(), None);
    let empty =
        SearchPage::read(br#"{"none_words": "Nothing matched.", "end_words": "That's all."}"#)
            .unwrap();
    let s = Search {
        q: "x".into(),
        pages: vec![empty],
        loading: false,
        error: None,
    };
    assert_eq!(s.none_words(), Some("Nothing matched."));
    assert_eq!(s.end_words(), Some("That's all."));

    // Read as the iPad's decoder: a hit without its taf's id, or entries that aren't a list, fail.
    let mut no_taf = entry.clone();
    no_taf["taf"] = serde_json::json!({"name": "Rae"});
    assert!(SearchPage::read(
        &serde_json::to_vec(&serde_json::json!({"entries": [no_taf]})).unwrap()
    )
    .is_none());
    assert!(SearchPage::read(br#"{"entries": "x"}"#).is_none());
    // The words are forgiven.
    assert_eq!(SearchPage::read(br#"{"hint": 3}"#).unwrap().hint, "");

    // A case: about required, failed forgiven, its words only when there are some.
    let mut step = entry.clone();
    step["taf"] = serde_json::json!({"id": "taf-1"});
    let case = RecordCase::read(
        &serde_json::to_vec(&serde_json::json!({
            "about": "Order #1042", "steps": [step],
            "failed": {"id": "e1", "words": "The refund didn't go through.",
                       "next": {"kind": "try_later", "words": "Try again later"}}
        }))
        .unwrap(),
    )
    .unwrap();
    assert_eq!(case.steps[0].taf_name, "");
    assert_eq!(case.failed_words(), Some("The refund didn't go through."));
    assert_eq!(case.failed.unwrap().next.unwrap().kind, "try_later");
    let case = RecordCase::read(br#"{"about": "x", "failed": "not an object"}"#).unwrap();
    assert_eq!(case.failed, None);
    assert!(RecordCase::read(br#"{"steps": []}"#).is_none());

    // The paths: what's typed encoded but its letters and digits; the case's about as one segment.
    assert_eq!(
        record_search::search_path("€40 #1042", None, None),
        "/v1/record?q=%E2%82%AC40%20%231042"
    );
    assert_eq!(
        record_search::search_path("a", Some("c/2"), Some(1)),
        "/v1/record?q=a&cursor=c%2F2&limit=1"
    );
    assert_eq!(
        record_search::case_path("Order #1042/x"),
        "/v1/record/cases/Order%20%231042%2Fx"
    );
    // A dot segment stays a segment: never `/v1/record/cases/..`.
    assert_eq!(record_search::case_path(".."), "/v1/record/cases/%2E%2E");
    assert_eq!(record_search::case_path("."), "/v1/record/cases/%2E");
    assert_eq!(record_search::case_path("v1.2"), "/v1/record/cases/v1%2E2");
    assert_eq!(record_search::asked("  1042 "), Some("1042".into()));
    assert_eq!(record_search::asked("   "), None);
}

/// A Card's lines in tafs cloud's and KIFF's own words (`TafCard`): each item's totals (none
/// blank), how it's counted, what's pending (money then calls; shown only for a live, active
/// Card) and why its total has no currency. The contract's `home.json` sends none of them, so
/// they're added to its Card here; its time zone line is the contract's own.
#[test]
fn a_card_s_own_lines_come_from_home_as_sent() {
    let w = en();
    let mut answer: serde_json::Value = serde_json::from_slice(&contract("home.json")).unwrap();
    assert_eq!(
        tafs_core::home::Home::read(&serde_json::to_vec(&answer).unwrap())
            .unwrap()
            .tafs[0]
            .time_zone_words
            .as_deref(),
        Some("Times in UTC")
    );
    let card = &mut answer["tafs"][0]["card"]["cards"][0];
    card["each_item"] = serde_json::json!(["1 call in any 7 days for each invoice id", "  "]);
    card["counted"] = serde_json::json!([{"tool": "stripe.refund", "title": "Create refund", "lines": ["Counted in EUR, by its amount"]}]);
    card["total"]["pending_text"] = serde_json::json!("€40 refused by Stripe still counts");
    card["total"]["unit_words"] =
        serde_json::json!("Its currency comes from Stripe, which isn't connected.");
    let home = tafs_core::home::Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
    let cards = tafs_core::home::full_cards(&w, &home.tafs[0], "en").unwrap();
    let c = &cards[0];
    assert_eq!(
        c.extra.each_item,
        ["1 call in any 7 days for each invoice id"]
    );
    assert_eq!(c.extra.counted[0].title, "Create refund");
    assert_eq!(c.extra.counted[0].lines, ["Counted in EUR, by its amount"]);
    assert_eq!(c.extra.pending, ["€40 refused by Stripe still counts"]);
    assert_eq!(
        c.extra.unit_words.as_deref(),
        Some("Its currency comes from Stripe, which isn't connected.")
    );
    assert_eq!(c.pending_shown().len(), usize::from(c.live && c.active));
}

#[test]
fn every_ai_consent_answer_reads_as_the_ipad_reads_it() {
    use tafs_core::ai_consent::read_consent;
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/contracts/ai-consent.json");
    let file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let cases = file["cases"].as_array().unwrap();
    assert!(!cases.is_empty());
    for case in cases {
        let body = serde_json::to_vec(&case["body"]).unwrap();
        let c = read_consent(&body).unwrap_or_else(|| panic!("{} reads", case["name"]));
        assert!(c.drawable(), "{}", case["name"]);
        // Given only where tafs cloud says so, with the moment it was given.
        assert_eq!(c.given, c.at.is_some(), "{}", case["name"]);
    }
}

/// A yes at an earlier version is asked again once (Android's and Windows' `upgradeDrawable`): only
/// tafs cloud's "an earlier yes, with what's new" puts up a screen; after Not now or at the current
/// version none does. Less than a whole screen is none, and an upgrade that can't be read leaves
/// the consent read as before.
#[test]
fn a_yes_at_an_earlier_version_is_asked_again_once_with_whats_new() {
    use tafs_core::ai_consent::{allow_body, read_consent, UPGRADE_SEEN_PATH};
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/contracts/ai-consent.json");
    let file: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    let mut earlier = None;
    for case in file["cases"].as_array().unwrap() {
        let c = read_consent(&serde_json::to_vec(&case["body"]).unwrap()).unwrap();
        let asks = case["name"] == "an earlier yes, with what's new";
        assert_eq!(c.upgrade_drawable().is_some(), asks, "{}", case["name"]);
        if asks {
            let u = c.upgrade_drawable().unwrap();
            assert_eq!(u.whats_new, case["body"]["consent"]["upgrade"]["whats_new"]);
            assert!(c.given);
            assert_ne!(c.given_version.as_deref(), Some(c.version.as_str()));
            earlier = Some(case["body"].clone());
        }
    }
    let earlier = earlier.expect("tafs cloud's contract has an earlier yes");
    let drawn = |edit: &dyn Fn(&mut Value)| {
        let mut b = earlier.clone();
        edit(&mut b["consent"]);
        read_consent(&serde_json::to_vec(&b).unwrap()).map(|c| c.upgrade_drawable().is_some())
    };
    assert_eq!(drawn(&|_| {}), Some(true));
    assert_eq!(
        drawn(&|c| c["upgrade"]["whats_new"] = " ".into()),
        Some(false)
    );
    assert_eq!(
        drawn(&|c| c["upgrade"]["lines"] = serde_json::json!([])),
        Some(false)
    );
    assert_eq!(drawn(&|c| c["words"]["not_now"] = "".into()), Some(false));
    assert_eq!(
        drawn(&|c| c["given_version"] = c["version"].clone()),
        Some(false)
    );
    assert_eq!(drawn(&|c| c["given"] = false.into()), Some(false));
    // An upgrade of another shape is none, and the consent still reads.
    assert_eq!(drawn(&|c| c["upgrade"] = "new".into()), Some(false));
    // Not now's answer is the current version, at its own route.
    assert_eq!(UPGRADE_SEEN_PATH, "/v1/me/ai-consent/upgrade-seen");
    let version = earlier["consent"]["version"].as_str().unwrap();
    let sent: Value = serde_json::from_slice(&allow_body(version)).unwrap();
    assert_eq!(sent, serde_json::json!({ "version": version }));
}

#[test]
fn the_setup_tab_reads_as_the_ipad_reads_it() {
    use tafs_core::setup::read;
    for name in [
        "taf-setup.json",
        "taf-setup-connected.json",
        "taf-setup-reconnect.json",
    ] {
        let s = read(&contract(name)).unwrap_or_else(|| panic!("{name} reads"));
        assert!(!s.memory.title.is_empty(), "{name}");
    }
    let s = read(&contract("taf-setup.json")).unwrap();
    assert_eq!(s.card_unit_exceptions.as_ref().map(Vec::len), Some(1));
    assert!(s.connections_error.is_some());
    // A connection without what the iPad needs fails the read.
    let mut answer: Value = serde_json::from_slice(&contract("taf-setup-connected.json")).unwrap();
    if let Some(first) = answer["connections"].get_mut(0) {
        first.as_object_mut().unwrap().remove("stats");
        assert!(read(&serde_json::to_vec(&answer).unwrap()).is_none());
    }
}

/// Home's labels as tafs cloud sends them (docs/labels.md), read from the screenshots' Home: in
/// order, each taf's by id, Home's word for All; the chips over the Overview's grid and on each
/// line, two then "+N". The contract's Home sends none: no chips, and the list as before. A
/// label or a field of another shape is left out, never Home.
#[test]
fn homes_labels_on_the_overview() {
    let w = en();
    let none = Home::read(&contract("home.json")).unwrap();
    assert!(none.labels().is_empty());
    assert_eq!(none.labels_all(), None);
    let rae = home::taf(&w, &none.tafs[0]).unwrap();
    assert!(rae.labels.is_empty(), "missing is none");
    let o = overview::lines(
        &w,
        &[home::overview_taf(&rae)],
        &[],
        0,
        "",
        chrono::Local::now(),
    )
    .unwrap();
    let o = overview::with_labels(&w, o, none.labels(), None, None).unwrap();
    assert!(o.labels.is_empty() && o.rows[0].labels.is_empty());
    assert_eq!(o.labels_all, w.line("home.labels_all").unwrap());

    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../tafs-app/fixtures/home-missions.json");
    let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let h = Home::read(&serde_json::to_vec(&file["answer"]).unwrap()).expect("reads");
    let ids: Vec<_> = h.labels().iter().map(|l| l.id.clone()).collect();
    assert_eq!(ids, ["l_money", "l_clients", "l_ops"]);
    assert_eq!(h.labels()[0].waiting, 1);
    assert_eq!(
        h.labels()[0].headline.as_deref(),
        Some("2 tafs working · Money")
    );
    assert_eq!(h.labels_all().as_deref(), Some("All"));
    let tafs: Vec<_> = h
        .tafs
        .iter()
        .map(|t| home::overview_taf(&home::taf(&w, t).unwrap()))
        .collect();
    let o = overview::lines(&w, &tafs, &[], 0, "", chrono::Local::now()).unwrap();
    let o = overview::with_labels(&w, o, h.labels(), h.labels_all().as_deref(), None).unwrap();
    let chips: Vec<_> = o.rows.iter().map(|r| r.labels.join(" ")).collect();
    assert_eq!(
        chips,
        ["Money Clients +1", "Money", "Money Clients", "Clients Ops"]
    );
    let under = |label: &str| {
        o.rows
            .iter()
            .filter(|r| tafs_core::brief::listed(&o.labels, Some(label), &r.label_ids))
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        under("l_ops"),
        ["Rae", "Support desk"],
        "in the list's order"
    );

    // Another shape: none, and Home still reads.
    let mut odd: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    odd["labels"] = serde_json::json!({"id": "l1"});
    odd["labels_words"] = serde_json::json!("All");
    odd["tafs"][0]["labels"] = serde_json::json!("l1");
    let odd = Home::read(&serde_json::to_vec(&odd).unwrap()).expect("Home still reads");
    assert!(odd.labels().is_empty());
    assert_eq!(odd.labels_all(), None);
    assert!(home::taf(&w, &odd.tafs[0]).unwrap().labels.is_empty());
}

#[test]
fn a_fill_in_chrome_is_never_answered_with_this_computers_key() {
    use tafs_core::held::{held, needs_release, read_held};
    use tafs_core::needs_you::{lines, Holder};
    let w = en();
    let call = |browser: &str| {
        format!(
            r#"{{"exceptions":[{{"id":"exc_9","subject":"rae","action":"browse_act","entity_id":"e1","status":"held",
            "breaches":[],"parameters":null,"reason":null,"reason_text":"Held for you","parameter_units":null,"units_unavailable":null,"next_steps":null,
            "created_at":"2026-11-15T12:00:00Z","expires_at":"2099-01-01T00:00:00Z","accounting_version":3,
            "can_approve_once":true{browser}}}]}}"#
        )
    };
    // planque's sealed fill, a plain fill, a Chrome step with neither, a block that doesn't read,
    // and none at all.
    for (browser, release) in [
        (
            r#","browser":{"sealed_fill":{"chrome_id":"chr_1","origin":"https://shop.example"}}"#,
            true,
        ),
        (r#","browser":{"fill":{"field_ref":"f1"}}"#, true),
        (r#","browser":{"step":"s1","sealed_fill":null}"#, false),
        // A block this app can't read counts as a fill: never allowed here on a guess.
        (r#","browser":"sealed""#, true),
        (r#","browser":[1]"#, true),
        (r#","browser":null"#, false),
        ("", false),
    ] {
        let calls = read_held(call(browser).as_bytes()).expect("read");
        let h = held(&w, &calls[0], "taf-rae").unwrap();
        assert_eq!(h.needs_release, release, "{browser}");
        assert_eq!(needs_release(&calls[0].browser), release);
        // And at signing, whatever draws the button: no key answer for a fill.
        use tafs_core::signed::Act;
        let once = Act::ApproveOnce {
            call: "exc_9".into(),
            accounting_version: Some(3),
        };
        let room = Act::ExtraRoom {
            call: "exc_9".into(),
            accounting_version: Some(3),
        };
        assert_eq!(once.answer().is_none(), release, "{browser}");
        assert_eq!(room.answer().is_none(), release, "{browser}");
        let tafs = [Holder {
            key: "taf-rae",
            name: "Rae",
            initial: "R",
            color: 0,
        }];
        let now = chrono::Local::now();
        let card = &lines(
            &w,
            std::slice::from_ref(&h),
            &tafs,
            &tafs_core::needs_you::MayAnswer::Yes,
            true,
            false,
            now,
        )
        .unwrap()
        .cards[0];
        // Only the phone answers a fill, with its release: no Approve once, no Extra room here.
        assert_eq!(card.approvable_once, !release, "{browser}");
        assert!(!card.extra_room || !release);
        assert_eq!(card.needs_release, release);
    }
}

/// Approving Coach's held `version_install` is installing it (kiff/tafs#206): never approved once
/// or given extra room with this computer's key, whatever draws the button, and whatever its
/// arguments say. Its card says to install it from its card. Only arguments that read whole name
/// the taf and version an install elsewhere is matched on; another action is an ordinary call.
#[test]
fn coachs_held_install_is_never_approved_once_here() {
    use tafs_core::held::{held, install_held, read_held, VersionInstall};
    use tafs_core::needs_you::{lines, Holder};
    use tafs_core::signed::Act;
    let w = en();
    let call = |id: &str, action: &str, arguments: &str| {
        format!(
            r#"{{"exceptions":[{{"id":"{id}","subject":"setup-acme","action":"{action}","entity_id":"call_1","status":"held",
            "breaches":[{{"mandate_id":"coach-version-install","outcome":"limit_reached","quantity":"count","limit":0}}],
            "parameters":null,"reason":null,"reason_text":"Held for you","parameter_units":null,"units_unavailable":null,"next_steps":null,
            "created_at":"2026-12-05T12:00:00Z","expires_at":"2099-01-01T00:00:00Z","accounting_version":1,
            "can_approve_once":true,"arguments":{arguments}}}]}}"#
        )
    };
    let tafs = [Holder {
        key: "taf-rae",
        name: "Rae",
        initial: "R",
        color: 0,
    }];
    let now = chrono::Local::now();
    for (id, action, arguments, install) in [
        (
            "exc_inst_1",
            "version_install",
            r#"{"taf":"taf-aaaa","n":2,"tafs_op":"op_1"}"#,
            Some(VersionInstall {
                taf: "taf-aaaa".into(),
                n: 2,
            }),
        ),
        // Arguments that don't read whole: still an install, with nothing to match on.
        ("exc_inst_2", "version_install", r#"{"n":2}"#, None),
        ("exc_inst_3", "version_install", r#"{"taf":"","n":2}"#, None),
        (
            "exc_inst_4",
            "version_install",
            r#"{"taf":"taf-aaaa","n":0}"#,
            None,
        ),
        (
            "exc_inst_5",
            "version_install",
            r#"{"taf":"taf-aaaa","n":2.5}"#,
            None,
        ),
        (
            "exc_inst_6",
            "version_install",
            r#"{"taf":"taf-aaaa","n":"2"}"#,
            None,
        ),
        // Another action of the same shape is an ordinary call.
        (
            "exc_inst_7",
            "version_list",
            r#"{"taf":"taf-aaaa","n":2}"#,
            None,
        ),
    ] {
        let calls = read_held(call(id, action, arguments).as_bytes()).expect("read");
        let h = held(&w, &calls[0], "taf-rae").unwrap();
        assert_eq!(h.install, install, "{id}");
        // Keyed on the action, never on the arguments parsing.
        let refused = action == "version_install";
        assert_eq!(h.is_install(), refused, "{id}");
        assert_eq!(install_held(id), refused, "{id}");
        // At signing, whatever draws the button: no Approve once or Extra room for an install.
        let once = Act::ApproveOnce {
            call: id.into(),
            accounting_version: Some(1),
        };
        let room = Act::ExtraRoom {
            call: id.into(),
            accounting_version: Some(1),
        };
        assert_eq!(once.answer().is_none(), refused, "{id}");
        assert_eq!(room.answer().is_none(), refused, "{id}");
        // On its card: neither button, and the line that says where it's installed.
        let card = &lines(
            &w,
            std::slice::from_ref(&h),
            &tafs,
            &tafs_core::needs_you::MayAnswer::Yes,
            true,
            false,
            now,
        )
        .unwrap()
        .cards[0];
        assert_eq!(card.approvable_once, !refused, "{id}");
        assert_eq!(card.install, refused, "{id}");
        let mut over = h.clone();
        over.approvable_once = false;
        let card = &lines(
            &w,
            std::slice::from_ref(&over),
            &tafs,
            &tafs_core::needs_you::MayAnswer::Yes,
            true,
            false,
            now,
        )
        .unwrap()
        .cards[0];
        assert_eq!(card.extra_room, !refused, "{id}");
    }
}

/// Once a version is live from this computer, Coach's held install of that same version is
/// answered (Windows' `AnswerHeldInstallAsync`, Android's tafs#2867): matched on KIFF's record
/// only, this taf's id and this version exactly, and signed as Approve once only through
/// `ApproveInstalled`, which no other call is ever signed through.
#[test]
fn a_live_version_answers_coachs_held_install_of_it() {
    use tafs_core::held::{held, held_install_for, read_held};
    use tafs_core::signed::Act;
    let w = en();
    let held_as = |id: &str, action: &str, arguments: &str, browser: &str, once: bool| {
        let body = format!(
            r#"{{"exceptions":[{{"id":"{id}","subject":"setup-acme","action":"{action}","entity_id":"call_1","status":"held",
            "breaches":[{{"mandate_id":"coach-version-install","outcome":"limit_reached","quantity":"count","limit":0}}],
            "parameters":null,"reason":null,"reason_text":"Held for you","parameter_units":null,"units_unavailable":null,"next_steps":null,
            "created_at":"2026-12-05T12:00:00Z","expires_at":"2099-01-01T00:00:00Z","accounting_version":3,
            "can_approve_once":{once},"arguments":{arguments},"browser":{browser}}}]}}"#
        );
        let e = read_held(body.as_bytes()).expect("read");
        held(&w, &e[0], "").unwrap()
    };
    let call = |id: &str, action: &str, arguments: &str, browser: &str| {
        held_as(id, action, arguments, browser, true)
    };
    let calls = [
        call(
            "exc_fold_other",
            "version_install",
            r#"{"taf":"taf-bbbb","n":2}"#,
            "null",
        ),
        call(
            "exc_fold_older",
            "version_install",
            r#"{"taf":"taf-aaaa","n":1}"#,
            "null",
        ),
        call(
            "exc_fold_plain",
            "version_list",
            r#"{"taf":"taf-aaaa","n":2}"#,
            "null",
        ),
        call("exc_fold_unread", "version_install", r#"{"n":2}"#, "null"),
        call(
            "exc_fold_it",
            "version_install",
            r#"{"taf":"taf-aaaa","n":2}"#,
            "null",
        ),
    ];
    // This taf's version 2: only the install whose arguments name exactly that.
    let found = held_install_for(&calls, "setup-acme", "taf-aaaa", 2).expect("its hold");
    assert_eq!(found.kiff_id.as_deref(), Some("exc_fold_it"));
    // Another version, another taf, a name for an id, or none held: nothing is answered.
    assert!(held_install_for(&calls, "setup-acme", "taf-aaaa", 3).is_none());
    assert!(held_install_for(&calls, "setup-acme", "taf-cccc", 2).is_none());
    assert!(held_install_for(&calls, "setup-acme", "Acme", 2).is_none());
    assert!(held_install_for(&calls[..4], "setup-acme", "taf-aaaa", 2).is_none());
    // Answered as Approve once, the hold's own answer, with its accounting version.
    let act = Act::ApproveInstalled {
        call: found.kiff_id.clone().unwrap(),
        accounting_version: found.accounting_version,
    };
    assert_eq!(act.answer(), Some(("exc_fold_it", "approve-once", 3)));
    // Never through Approve once itself, and never for a call that isn't an install.
    let once = Act::ApproveOnce {
        call: "exc_fold_it".into(),
        accounting_version: Some(3),
    };
    assert_eq!(once.answer(), None);
    let plain = Act::ApproveInstalled {
        call: "exc_fold_plain".into(),
        accounting_version: Some(3),
    };
    assert_eq!(plain.answer(), None);
    // One that needs the phone's release is never matched, nor signed here.
    let fill = [call(
        "exc_fold_fill",
        "version_install",
        r#"{"taf":"taf-aaaa","n":2}"#,
        r#"{"fill":{"field":"password"}}"#,
    )];
    assert!(held_install_for(&fill, "setup-acme", "taf-aaaa", 2).is_none());
    let fill_act = Act::ApproveInstalled {
        call: "exc_fold_fill".into(),
        accounting_version: Some(3),
    };
    assert_eq!(fill_act.answer(), None);
    // One KIFF won't let be approved once is left in Needs you: the key never signs an answer
    // KIFF would refuse.
    let not_once = [held_as(
        "exc_fold_not_once",
        "version_install",
        r#"{"taf":"taf-aaaa","n":2}"#,
        "null",
        false,
    )];
    assert!(held_install_for(&not_once, "setup-acme", "taf-aaaa", 2).is_none());
    // Only Coach's: held for Coach's agent in KIFF (`setup.kiff_agent`). Another agent's held
    // install of the same version, or no Coach agent read, is left in Needs you.
    assert!(held_install_for(&calls, "ag_other", "taf-aaaa", 2).is_none());
    assert!(held_install_for(&calls, "", "taf-aaaa", 2).is_none());
    assert!(held_install_for(&calls, " ", "taf-aaaa", 2).is_none());
}

#[test]
fn a_taf_with_a_door_open_has_its_rim() {
    let w = en();
    // At the pin, Home's taf has no door: no rim.
    let h = Home::read(&contract("home.json")).unwrap();
    assert_eq!(home::taf(&w, &h.tafs[0]).unwrap().rim, None);
    // With tafs cloud's `avatar_rim`, the taf, its row and its Overview line carry it.
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    answer["tafs"][0]["avatar_rim"] =
        serde_json::json!({"visible": true, "tint": "resting", "length": 0.22});
    let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
    let t = home::taf(&w, &h.tafs[0]).unwrap();
    let rim = Some(tafs_core::rim::Rim {
        tint: tafs_core::rim::Tint::Resting,
        length: 220,
    });
    assert_eq!(t.rim, rim);
    assert_eq!(home::row(&t).rim, rim);
    assert_eq!(home::overview_taf(&t).rim, rim);
    // Another shape is no rim, and Home still reads.
    answer["tafs"][0]["avatar_rim"] = serde_json::json!("open");
    let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
    assert_eq!(home::taf(&w, &h.tafs[0]).unwrap().rim, None);
}

#[test]
fn an_open_trial_has_its_row_under_its_taf() {
    let w = en();
    // At the pin, Home's taf has no trial: no row.
    let h = Home::read(&contract("home.json")).unwrap();
    assert_eq!(
        home::trial_row(&w, &home::taf(&w, &h.tafs[0]).unwrap()).unwrap(),
        None
    );
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    answer["tafs"][0]["trial"] = serde_json::json!({
        "id": "tr_1", "n": 2, "draft": "drf_1", "session": null,
        "started": "2026-11-22T10:00:00Z", "used": "2026-11-22T11:00:00Z",
        "ends": "2026-11-29T11:00:00Z"
    });
    let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
    let t = home::taf(&w, &h.tafs[0]).unwrap();
    let r = home::trial_row(&w, &t).unwrap().expect("its trial's row");
    assert_eq!(r.name, format!("{} · v2", t.name));
    assert_eq!(r.badge.as_deref(), Some("Trial"));
    assert!(r.now.starts_with("Trying version 2 · ends "), "{}", r.now);
    assert!(r.now.ends_with(" if unused"), "{}", r.now);
    assert_eq!(r.key, t.key);
    // tafs cloud's own label and title, where it sends them.
    answer["tafs"][0]["trial"]["label"] = "Test run".into();
    answer["tafs"][0]["trial"]["title"] = "Trying the new refunds".into();
    answer["tafs"][0]["trial"]["ends"] = Value::Null;
    let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
    let r = home::trial_row(&w, &home::taf(&w, &h.tafs[0]).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(r.badge.as_deref(), Some("Test run"));
    assert_eq!(r.now, "Trying the new refunds");
    // Another shape is no trial, and Home still reads.
    answer["tafs"][0]["trial"] = serde_json::json!("open");
    let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
    assert_eq!(home::taf(&w, &h.tafs[0]).unwrap().trial, None);
}

#[test]
fn a_doors_case_reads_as_served_and_this_computer_signs_nothing() {
    use tafs_core::approval;
    use tafs_core::door_cases::{self, CaseView};

    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../shared/contracts/door-case.json");
    let file: Value =
        serde_json::from_slice(&std::fs::read(&path).expect("run tools/sync.sh first")).unwrap();
    let answer = &file["answer"];
    let case: CaseView = serde_json::from_value(answer["case"].clone()).unwrap();
    assert_eq!(case.who(), "Ben");
    assert_eq!(case.subject.as_deref(), Some("Order 4471"));
    assert_eq!(case.messages.len(), 1);
    assert!(case.messages[0].incoming());
    let reason = door_cases::reason_shown(case.proposal.as_ref()).expect("the taf's reason");
    assert_eq!(reason.label, "Note from Refunds");
    // The draft drawn is the one tafs cloud hashed.
    let draft = case
        .proposal
        .as_ref()
        .and_then(|p| p.draft.as_ref())
        .unwrap();
    assert!(door_cases::drawn_as_served(draft));
    // This computer can't sign: no Send, Edit or Reply myself as a button, and the thread says so.
    let here = door_cases::drawn(&case.actions, approval::THIS_COMPUTER.is_ready(), true);
    let ids: Vec<&str> = here.buttons.iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["close"]);
    assert!(here.signs_elsewhere);
    // Every text's hash, CRLF, a trailing space and non-ASCII included, as tafs cloud names it.
    let rows = answer["text_sha256"].as_array().unwrap();
    assert!(rows.len() >= 5);
    for row in rows {
        let text = row["text"].as_str().unwrap();
        assert_eq!(
            door_cases::text_sha256(text),
            row["text_sha256"].as_str().unwrap(),
            "{text:?}"
        );
    }
    // The taf's reason is drawn as given: each served text is already one plain line.
    let reasons: Value = serde_json::from_slice(&contract("door-case-reason.json")).unwrap();
    for row in reasons.as_array().unwrap() {
        let text = row["text"].as_str().unwrap();
        assert!(
            !text.contains('\n') && text.chars().count() <= 200,
            "{text:?}"
        );
    }
}

#[test]
fn a_doors_cases_list_and_cases_read_as_served_with_connect_an_app() {
    use tafs_core::approval;
    use tafs_core::door_cases;

    let answer: Value = serde_json::from_slice(&contract("door-cases.json")).unwrap();
    // The list's rows aren't cases (a proposal's kind, a message count, closed a record): each reads.
    let list = door_cases::read_list(&serde_json::to_vec(&answer["list"]).unwrap())
        .expect("the list reads whole");
    let rows: Vec<(&str, bool)> = list
        .cases
        .iter()
        .map(|c| (c.status.as_str(), c.waits_on_you()))
        .collect();
    assert_eq!(rows, [("waiting_on_you", true), ("closed", false)]);
    assert_eq!(list.cases[0].who(), "Cara");
    let cases: Vec<_> = answer["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| door_cases::read_case(&serde_json::to_vec(c).unwrap()).expect("a case reads"))
        .collect();
    // Ben's: archived, with the owner's reply sent (no message id of its own), and only Undo.
    let ben = &cases[0];
    assert_eq!(ben.messages.len(), 2);
    assert!(!ben.messages[1].incoming());
    let undo = door_cases::drawn(&ben.actions, approval::THIS_COMPUTER.is_ready(), true);
    assert_eq!(
        undo.buttons
            .iter()
            .map(|a| a.id.as_str())
            .collect::<Vec<_>>(),
        ["undo"]
    );
    // Cara's: the taf couldn't answer with no app. Connect an app first, where the page opens
    // Connect apps; this computer signs nothing, so Close beside it and the thread says so.
    let cara = &cases[1];
    let drawn = door_cases::drawn(&cara.actions, approval::THIS_COMPUTER.is_ready(), true);
    assert_eq!(
        drawn
            .buttons
            .iter()
            .map(|a| a.id.as_str())
            .collect::<Vec<_>>(),
        ["connect_app", "close"]
    );
    assert!(drawn.signs_elsewhere);
    let without = door_cases::drawn(&cara.actions, approval::THIS_COMPUTER.is_ready(), false);
    assert_eq!(
        without
            .buttons
            .iter()
            .map(|a| a.id.as_str())
            .collect::<Vec<_>>(),
        ["close"]
    );
    let draft = cara
        .proposal
        .as_ref()
        .and_then(|p| p.draft.as_ref())
        .unwrap();
    assert!(door_cases::drawn_as_served(draft));
}

/// A knock a case covers, as tafs cloud marks it (`doors-covered.json`): left to its thread once
/// this app drew that case, and shown otherwise, one on a case not drawn here included.
#[test]
fn a_knock_on_a_drawn_case_is_left_to_its_thread() {
    use tafs_core::doors;

    let answer: Value = serde_json::from_slice(&contract("doors-covered.json")).unwrap();
    let drawn: Vec<&str> = answer["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap())
        .collect();
    let marked = &answer["knocks"][0];
    let on = marked["case"].as_str().unwrap();
    assert!(drawn.contains(&on));

    // The contract's knock, with what a knock always has besides, then one with no case and one
    // on a case this app didn't draw.
    let knock = |id: &str, case: Option<&str>| {
        let mut k = marked.clone();
        for (key, v) in [
            ("id", id),
            ("door", "door_1"),
            ("app", "email"),
            ("at", "2026-12-06T14:00:00Z"),
            ("state", "open"),
        ] {
            k[key] = Value::from(v);
        }
        match case {
            Some(c) => k["case"] = Value::from(c),
            None => {
                k.as_object_mut().unwrap().remove("case");
            }
        }
        k
    };
    let body = serde_json::json!({
        "doors": [],
        "apps": [],
        "knocks": [knock("k1", None), knock("k9", Some(on)), knock("k10", Some("c-not-drawn-here"))],
    });
    let d = doors::read(&serde_json::to_vec(&body).unwrap()).expect("the doors read");
    assert_eq!(d.knocks[1].case.as_deref(), Some(on));
    assert_eq!(d.knocks[0].case, None);

    let ids = |d: &doors::Doors| {
        d.open_knocks()
            .iter()
            .map(|k| k.id.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&d.beside(drawn.iter().copied())), ["k1", "k10"]);
    assert_eq!(ids(&d.beside([])), ["k1", "k9", "k10"]);
    let (waiting, _) = doors::panel(&d.beside(drawn.iter().copied()));
    assert_eq!(
        waiting.iter().map(|k| k.id.as_str()).collect::<Vec<_>>(),
        ["k1", "k10"]
    );
}

/// Why tafs cloud held a draft, as `door-case-concerns.json` serves it in French and English: each
/// line drawn as served, above the draft and Send, whenever Send is drawn.
#[test]
fn a_held_drafts_concerns_are_drawn_above_send_in_each_language() {
    use tafs_core::door_cases;

    let answer: Value = serde_json::from_slice(&contract("door-case-concerns.json")).unwrap();
    for lang in ["fr", "en"] {
        let mut case = answer[lang].clone();
        for (k, v) in [
            ("id", "c1"),
            ("door", "door_1"),
            ("from", "ben@partner.example"),
            ("status", "waiting_on_you"),
        ] {
            case[k] = Value::from(v);
        }
        let view =
            door_cases::read_case(&serde_json::to_vec(&case).unwrap()).expect("the case reads");
        let served: Vec<String> = answer[lang]["proposal"]["concerns"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_str().unwrap().to_string())
            .collect();
        assert!(!served.is_empty());
        let p = view.proposal.as_ref().unwrap();
        assert_eq!(p.concerns(), (served.clone(), false));
        let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
        assert_eq!(door_cases::concerns_shown(&w, Some(p)), served);
        let drawn = door_cases::drawn(&view.actions, true, false);
        assert!(drawn.buttons.iter().any(|a| a.id == "send"), "{lang}");
    }
}

/// Home's `card.issued`: a taf that never had a Card (no ids, `active: false`, `issued: false`)
/// draws no Card and isn't revoked; an issued one that isn't active is revoked; and one from an
/// older tafs cloud, which leaves `issued` out, reads as issued, as before.
#[test]
fn a_taf_that_never_had_a_card_is_not_drawn_as_revoked() {
    let w = en();
    let base: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    assert_eq!(base["tafs"][0]["card"]["issued"], Value::Bool(true));
    let with = |issued: Option<bool>| {
        let mut answer = base.clone();
        let card = answer["tafs"][0]["card"].as_object_mut().unwrap();
        card.insert("ids".into(), serde_json::json!([]));
        card.insert("active".into(), Value::Bool(false));
        card.insert("cards".into(), serde_json::json!([]));
        match issued {
            Some(b) => card.insert("issued".into(), Value::Bool(b)),
            None => card.remove("issued"),
        };
        Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap()
    };

    let never = with(Some(false));
    let taf = home::taf(&w, &never.tafs[0]).unwrap();
    assert!(!taf.revoked, "a taf that never had a Card isn't revoked");
    assert!(taf.card.is_none(), "nor has a Card in front");
    assert!(home::full_cards(&w, &never.tafs[0], "en")
        .unwrap()
        .is_empty());

    for h in [with(Some(true)), with(None)] {
        let taf = home::taf(&w, &h.tafs[0]).unwrap();
        assert!(taf.revoked, "an issued Card that isn't active is revoked");
        let cards = home::full_cards(&w, &h.tafs[0], "en").unwrap();
        assert_eq!(cards.len(), 1);
        assert!(!cards[0].active);
    }

    // The contract's own taf has an issued, active Card: drawn, and not revoked.
    let h = Home::read(&contract("home.json")).unwrap();
    let rae = home::taf(&w, &h.tafs[0]).unwrap();
    assert!(!rae.revoked);
    assert!(rae.card.is_some());
}

/// Needs you's refusal cards from Home: tafs cloud's `contracts/home-refusals.json` (copied byte
/// for byte from tafs main at 05d2a46 into tests/fixtures/refusals/ until the pin holds it), on the
/// pinned Home. Only for someone who may use Coach, as its button opens Coach; the taf's name from
/// Home when the item doesn't give it; "Nothing is waiting." goes.
#[test]
fn needs_you_draws_refusals_for_someone_who_may_use_coach() {
    use tafs_core::needs_you::{with_waits, NeedsYouLines};
    let fixture: Value = serde_json::from_slice(
        &std::fs::read(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../tests/fixtures/refusals/home-refusals.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    answer["refusals"] = fixture["answer"]["refusals"].clone();
    let home = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("Home reads");
    assert_eq!(home.refusals.len(), 1);
    let empty = || NeedsYouLines {
        order: vec![],
        title: String::new(),
        cards: vec![],
        steps: vec![],
        coach: vec![],
        set_all_aside: None,
        opens_coach: false,
        sign_ins: vec![],
        reconnects: vec![],
        held_sends: vec![],
        your_turns: vec![],
        refusals: vec![],
        questions: vec![],
        happened: vec![],
        card_units: vec![],
        replies: vec![],
        held_unread: None,
        reading: false,
        empty: Some(("Nothing is waiting.".into(), String::new())),
    };
    let lines = with_waits(empty(), &home, true, &|_| false);
    assert_eq!(lines.refusals, home.refusals);
    assert_eq!(lines.refusals[0].taf_name.as_deref(), Some("Rae"));
    assert_eq!(lines.empty, None);

    // Never a button that does nothing: none for who may not use Coach.
    let lines = with_waits(empty(), &home, false, &|_| false);
    assert!(lines.refusals.is_empty());

    // With no name on the item, Home's taf of that id names it.
    let taf = home
        .tafs
        .iter()
        .find_map(|t| t.id.clone().map(|id| (id, t.name.clone())));
    if let Some((id, name)) = taf {
        let mut item = fixture["answer"]["refusals"][0].clone();
        item["ask"]["taf"] = Value::String(id.clone());
        item.as_object_mut().unwrap().remove("taf");
        answer["refusals"] = Value::Array(vec![item]);
        let home = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("Home reads");
        let lines = with_waits(empty(), &home, true, &|_| false);
        assert_eq!(lines.refusals[0].ask_taf, id);
        assert_eq!(lines.refusals[0].taf_name.as_deref(), Some(name.as_str()));
    } else {
        panic!("the pinned Home names no taf by id");
    }
}

#[test]
fn a_tafs_row_shows_the_mascot_for_its_state() {
    use tafs_core::mascot_motion::State;
    let w = en();
    // As the voice design's "Home, ten tafs" draws a taf in a list: Working while it runs, Needs
    // you while it waits, else Idle, in Your tafs and on the Overview alike.
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    // Unflagged first: each state's own face. Rae's work is flagged in the contract.
    answer["tafs"][0]["work"]["attention"] = false.into();
    for (state, face) in [
        ("working", State::Working),
        ("waiting", State::NeedsYou),
        ("idle", State::Idle),
        ("paused", State::Idle),
        ("halted", State::Idle),
    ] {
        answer["tafs"][0]["state"] = state.into();
        answer["tafs"][0]
            .as_object_mut()
            .unwrap()
            .remove("unscheduled");
        let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
        let t = home::taf(&w, &h.tafs[0]).unwrap();
        assert_eq!(home::row(&t).face, face, "{state}");
        let o = overview::lines(
            &w,
            &[home::overview_taf(&t)],
            &[],
            0,
            "",
            chrono::Local::now(),
        )
        .unwrap();
        assert_eq!(o.rows[0].face, face, "{state}");
    }
    // Flagged (`work.attention`): a working or idle taf has no state face of its own, and its
    // line is what went wrong; waiting keeps its own.
    answer["tafs"][0]["work"]["attention"] = true.into();
    let flagged_line = "Its last 2 checks found work too big for one run, so nothing ran";
    for (state, face, gives_way) in [
        ("working", State::Idle, true),
        ("idle", State::Idle, true),
        ("waiting", State::NeedsYou, false),
        ("paused", State::Idle, false),
        ("halted", State::Idle, false),
    ] {
        answer["tafs"][0]["state"] = state.into();
        let h = Home::read(&serde_json::to_vec(&answer).unwrap()).unwrap();
        let t = home::taf(&w, &h.tafs[0]).unwrap();
        assert_eq!(home::row(&t).face, face, "flagged {state}");
        // The sidebar's row too: only working and idle say the line in place of their own words.
        let side = home::row(&t);
        assert_eq!(
            side.now == flagged_line,
            gives_way,
            "flagged {state}'s sidebar: {}",
            side.now
        );
        assert_eq!(
            side.now == t.now,
            !gives_way,
            "flagged {state}'s sidebar keeps its words"
        );
        let o = overview::lines(
            &w,
            &[home::overview_taf(&t)],
            &[],
            0,
            "",
            chrono::Local::now(),
        )
        .unwrap();
        assert_eq!(o.rows[0].face, face, "flagged {state}");
        // Only working and idle give way to the line; the others keep their own words.
        assert_eq!(
            o.rows[0].now == flagged_line,
            gives_way,
            "flagged {state}: {}",
            o.rows[0].now
        );
        let runs = tafs_core::runs::next_line(&w, &h.tafs[0]).unwrap().0;
        assert_eq!(
            runs == flagged_line,
            gives_way,
            "flagged {state}'s runs line: {runs}"
        );
    }
}

#[test]
fn the_samples_rows_show_needs_you_only_for_the_tafs_that_wait() {
    use tafs_core::mascot_motion::State;
    let w = en();
    let now = Local.with_ymd_and_hms(2026, 11, 15, 12, 0, 0).unwrap();
    let model = tafs_core::sample::sidebar(&w, now, false).unwrap();
    let held: Vec<_> = tafs_core::sample::held(&w, now)
        .unwrap()
        .into_iter()
        .map(|h| h.taf)
        .collect();
    assert!(model.tafs.iter().any(|(r, _)| r.face == State::NeedsYou));
    for (row, _) in &model.tafs {
        let want = if held.contains(&row.key) {
            State::NeedsYou
        } else {
            State::Idle
        };
        assert_eq!(row.face, want, "{}", row.key);
    }
    // The Overview's lines carry the same faces.
    let faces: Vec<_> = tafs_core::sample::overview(&w, now)
        .unwrap()
        .into_iter()
        .map(|t| t.face)
        .collect();
    assert_eq!(
        faces,
        model.tafs.iter().map(|(r, _)| r.face).collect::<Vec<_>>()
    );
}

#[test]
fn a_call_s_turns_read_as_said_and_draw_under_the_voice_s_own_name() {
    use tafs_core::coach::From;
    use tafs_core::taf_chat::{lines, Line, TafChat, TafThread, Whose};
    // tafs cloud's voice-call-turns contract: the chat read with `?spoken_turns=1`.
    let t =
        TafThread::read(&contract("voice-call-turns.json")).expect("voice-call-turns.json reads");
    let read: Vec<_> = t
        .messages
        .iter()
        .map(|m| (m.from, m.text.as_str()))
        .collect();
    assert_eq!(
        read,
        [(From::OwnerSpoken, "Hello!"), (From::Voice, "Hi, I'm Rae.")]
    );
    let w = en();
    let mut c = TafChat::new("taf-1");
    let now = Local
        .with_ymd_and_hms(2026, 12, 6, 12, 0, 0)
        .unwrap()
        .with_timezone(&chrono::Utc);
    c.took(&w, t, now);
    assert!(!c.awaiting_reply());
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: true,
        },
        &[],
        now,
    )
    .unwrap();
    let said: Vec<_> = l
        .lines
        .iter()
        .filter_map(|x| match x {
            Line::Said { by, mark, .. } => Some((by.as_deref(), mark.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            (None, "Said in a call"),
            (Some("The voice"), "Said in a call")
        ]
    );
    // Neither is the taf's, nor the person's typed words.
    assert!(!l
        .lines
        .iter()
        .any(|x| matches!(x, Line::Taf { .. } | Line::Owner { .. })));
}

#[test]
fn a_held_call_s_answer_by_time_is_in_the_language_s_own_digits() {
    use tafs_core::held::{held, read_held};
    use tafs_core::needs_you::{lines, Holder};
    let bn = WordBook::load(&WordBook::default_root(), "bn").unwrap();
    let body = br#"{"exceptions":[{"id":"exc_1","subject":"rae","action":"stripe_create_refund","entity_id":"tc_9","status":"held",
        "breaches":[],"parameters":{},"reason":null,"units_unavailable":false,"next_steps":[],
        "created_at":"2026-11-15T12:00:00Z","expires_at":"2026-11-15T12:10:00.000Z","accounting_version":3,
        "title":"Refund a payment","arguments":{},"can_approve_once":true}]}"#;
    let calls = read_held(body).expect("KIFF's held calls read");
    let call = held(&bn, &calls[0], "taf-rae").unwrap();
    let theirs = tafs_core::account_time::short_time("bn", &call.expires_at);
    let latin = tafs_core::account_time::local(&call.expires_at)
        .format("%H:%M")
        .to_string();
    assert!(!theirs.chars().any(|c| c.is_ascii_digit()), "{theirs}");
    let rae = [Holder {
        key: "taf-rae",
        name: "Rae",
        initial: "R",
        color: 0,
    }];
    let n = lines(
        &bn,
        std::slice::from_ref(&call),
        &rae,
        &tafs_core::needs_you::MayAnswer::Yes,
        true,
        false,
        call.expires_at - chrono::Duration::seconds(577),
    )
    .unwrap();
    let sentence = &n.cards[0].sentence;
    assert!(
        sentence.contains(&theirs) && !sentence.contains(&latin),
        "{sentence}"
    );
    let h = Home::read(&contract("home.json")).expect("home.json reads");
    let mut rae = home::taf(&bn, &h.tafs[0]).unwrap();
    rae.key = "taf-rae".into();
    let o = overview::lines(
        &bn,
        &[home::overview_taf(&rae)],
        std::slice::from_ref(&call),
        1,
        "",
        call.expires_at.with_timezone(&chrono::Local) - chrono::Duration::seconds(577),
    )
    .unwrap();
    let by = &o.held[0].answer_by;
    assert!(by.contains(&theirs) && !by.contains(&latin), "{by}");
}

/// A run waiting on its taf's question (`replies_waiting`, tafs docs/api.md "A taf's question"): in
/// Needs you with its taf's row key, since Open goes to its page on Chat; one whose taf this
/// computer doesn't list isn't drawn; and one alone is still something waiting.
#[test]
fn a_taf_s_question_waits_in_needs_you_with_its_taf_s_row() {
    use tafs_core::home::Home;
    use tafs_core::needs_you::{with_waits, NeedsYouLines};
    // tafs cloud's Home contract, with its first taf's id the question's.
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    answer["tafs"][0]["id"] = serde_json::json!("taf-aaaa");
    answer["replies_waiting"] = serde_json::json!([
            {"taf": {"id": "taf-aaaa", "name": "Refunds"}, "run": "run_1", "session": "sess_1", "card": "q1",
             "question": "Which shop?", "choices": ["Decathlon"], "words": {"line": "Refunds asks: Which shop?", "open": "Open"}},
            {"taf": {"id": "taf-gone", "name": "Old"}, "run": "run_2", "session": "sess_2", "card": "q2",
             "question": "Which?", "words": {"line": "Old asks: Which?", "open": "Open"}}
    ]);
    let home = Home::read(&serde_json::to_vec(&answer).unwrap()).expect("Home reads");
    assert_eq!(home.replies_waiting.len(), 2);
    let empty = NeedsYouLines {
        order: vec![],
        title: "Needs you".into(),
        cards: vec![],
        steps: vec![],
        coach: vec![],
        set_all_aside: None,
        opens_coach: false,
        sign_ins: vec![],
        reconnects: vec![],
        held_sends: vec![],
        your_turns: vec![],
        refusals: vec![],
        questions: vec![],
        happened: vec![],
        card_units: vec![],
        replies: vec![],
        held_unread: None,
        reading: false,
        empty: Some(("Nothing is waiting.".into(), String::new())),
    };
    let lines = with_waits(empty, &home, false, &|_| false);
    assert_eq!(lines.questions.len(), 1);
    let q = &lines.questions[0];
    assert_eq!(q.run, "run_1");
    let listed = home
        .tafs
        .iter()
        .find(|t| t.id.as_deref() == Some("taf-aaaa"))
        .unwrap();
    assert_eq!(q.key, Some(listed.key()));
    assert_eq!(
        lines.empty, None,
        "a question waiting is never \"Nothing is waiting\""
    );
}

/// The runs panel's line: while tafs cloud flags a taf's work (`work.attention`), what went wrong,
/// never its next run; paused still says Paused; unflagged, its next run.
#[test]
fn a_flagged_tafs_runs_line_says_what_went_wrong_not_its_next_run() {
    let w = en();
    let mut answer: Value = serde_json::from_slice(&contract("home.json")).unwrap();
    answer["tafs"][0]
        .as_object_mut()
        .unwrap()
        .remove("unscheduled");
    let line = |answer: &Value| {
        let h = Home::read(&serde_json::to_vec(answer).unwrap()).unwrap();
        tafs_core::runs::next_line(&w, &h.tafs[0]).unwrap()
    };
    assert_eq!(
        line(&answer),
        (
            "Its last 2 checks found work too big for one run, so nothing ran".to_string(),
            true
        )
    );
    answer["tafs"][0]["work"]["line"] = "  ".into();
    assert_ne!(line(&answer).0.trim(), "", "a blank flag line is no flag");
    answer["tafs"][0]["work"]["line"] =
        "Its last 2 checks found work too big for one run, so nothing ran".into();
    answer["tafs"][0]["work"]["attention"] = false.into();
    assert_ne!(
        line(&answer).0,
        "Its last 2 checks found work too big for one run, so nothing ran"
    );
    answer["tafs"][0]["work"]["attention"] = true.into();
    answer["tafs"][0]["state"] = "paused".into();
    assert_eq!(line(&answer).0, w.line("taf.state.paused").unwrap());
}
