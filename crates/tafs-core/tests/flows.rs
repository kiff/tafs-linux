//! The shared flow files at the pin (`shared/contracts/flows`): cases every app runs from its own
//! tests, so two apps that draw a line differently fail CI instead of waiting for someone to read
//! both. A case the file adds fails here until this app does as it says.

mod common;

use std::path::PathBuf;

use common::{reads_all, reads_only};
use serde_json::Value;
use tafs_core::locale::{ends_paragraph, in_layout, right_to_left, RIGHT_TO_LEFT_MARK};

fn flow(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../shared/contracts/flows")
        .join(name);
    serde_json::from_slice(&std::fs::read(&path).expect("run tools/sync.sh first")).unwrap()
}

/// The text with every direction mark taken out: a case only lets the app add or drop marks.
fn unmarked(text: &str) -> String {
    text.chars()
        .filter(|c| !matches!(c, '\u{200e}' | '\u{200f}' | '\u{61c}'))
        .collect()
}

/// For each paragraph (split at bidi class B), whether it starts with U+200F.
fn marks(text: &str) -> Vec<bool> {
    text.split(ends_paragraph)
        .map(|p| p.starts_with(RIGHT_TO_LEFT_MARK))
        .collect()
}

/// The cases this app doesn't draw as the file says yet, each with why. Each must still fail
/// here, so the change that closes one also takes it off this list.
const GAPS: &[(&str, &str)] = &[];

#[test]
fn right_to_left_lines_are_marked_per_paragraph_as_the_file_says() {
    let file = flow("rtl-lines.json");
    assert_eq!(file["flow"], "rtl-lines");
    reads_only(
        &file,
        &["flow", "about", "rule", "cases", "open", "align"],
        "rtl-lines.json",
    );
    let cases = file["cases"].as_array().expect("cases");
    let mut ids: Vec<&str> = cases
        .iter()
        .chain(file["open"].as_array().expect("open"))
        .map(|c| c["id"].as_str().expect("id"))
        .collect();
    let all = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all, "every case has an id of its own");
    for (gap, _) in GAPS {
        assert!(
            ids.contains(gap),
            "{gap} is listed as a gap but the file has no such case"
        );
    }

    let mut failed = Vec::new();
    for case in cases {
        let id = case["id"].as_str().unwrap();
        // `found` is where the line was seen drawn wrong: for the person reading a failure.
        reads_only(case, &["id", "lang", "line", "marks", "found", "why"], id);
        let line = case["line"].as_str().expect("line");
        let rtl = right_to_left(case["lang"].as_str().expect("lang"));
        let want: Vec<bool> = case["marks"]
            .as_array()
            .expect("marks")
            .iter()
            .map(|m| m.as_bool().expect("a mark is true or false"))
            .collect();
        let drawn = in_layout(line, rtl);
        let meets = marks(&drawn) == want
            && unmarked(&drawn) == unmarked(line)
            && in_layout(&drawn, rtl) == drawn;
        let gap = GAPS.iter().any(|(g, _)| *g == id);
        if meets == gap {
            failed.push(if gap {
                format!("{id}: this gap is closed, take it off GAPS")
            } else {
                format!(
                    "{id}: drawn as {drawn:?}, marks {:?}, the file says {want:?}",
                    marks(&drawn)
                )
            });
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn the_open_right_to_left_cases_each_name_their_question() {
    let file = flow("rtl-lines.json");
    for case in file["open"].as_array().expect("open") {
        reads_only(
            case,
            &["id", "lang", "line", "question"],
            "rtl-lines.json open",
        );
        assert!(
            !case["question"].as_str().unwrap_or_default().is_empty(),
            "{}",
            case["id"]
        );
    }
}

/// Which side a line sits on (`align`): the screen's language alone decides it. The app makes
/// every widget's direction `locale::right_to_left` of that language (main.rs, before the first
/// window), so a line laid out at its start sits at the right in a right-to-left language whatever
/// its own letters. The line is read here only to be sure each case has one.
#[test]
fn a_line_sits_on_the_side_the_screen_language_says() {
    let file = flow("rtl-lines.json");
    let align = &file["align"];
    reads_only(align, &["about", "rule", "cases"], "rtl-lines.json align");
    let mut sides = (0, 0);
    for case in align["cases"].as_array().expect("align cases") {
        let id = case["id"].as_str().expect("id");
        reads_only(case, &["id", "lang", "line", "side", "found"], id);
        assert!(case["line"].as_str().is_some_and(|l| !l.is_empty()), "{id}");
        let right = match case["side"].as_str() {
            Some("right") => true,
            Some("left") => false,
            other => panic!("{id}: a side this runner doesn't know: {other:?}"),
        };
        if right {
            sides.0 += 1;
        } else {
            sides.1 += 1;
        }
        assert_eq!(
            right_to_left(case["lang"].as_str().expect("lang")),
            right,
            "{id}: the screen's language puts the line on the other side"
        );
    }
    assert!(
        sides.0 > 0 && sides.1 > 0,
        "the file puts lines on both sides: {sides:?}"
    );
}

/// KIFF's answer to a sign-out as this app's client reads it: 2xx is done, 401 is `Unauthorized`,
/// another status a refusal, and `offline` one that didn't reach KIFF.
fn kiff_answer(kiff: &Value) -> Result<(), tafs_core::signin::KiffError> {
    use tafs_core::signin::{refusal, Answer, KiffError};
    // A status KIFF refuses with becomes a `KiffError` the way the app's sign-out makes it, through `refusal`.
    match (kiff.as_u64(), kiff.as_str()) {
        (Some(s), _) if (200..300).contains(&s) => Ok(()),
        (Some(s), _) => Err(refusal(
            &Answer {
                status: u16::try_from(s).expect("an HTTP status"),
                body: Vec::new(),
            },
            None,
        )),
        (_, Some("offline")) => Err(KiffError::Offline),
        _ => panic!("KIFF's answer is a status or \"offline\": {kiff}"),
    }
}

/// Linux registers no alerts with tafs cloud, so it runs the cases with `alerts: none`: KIFF is
/// asked, and its answer alone says whether the device is signed out, and says why when it isn't.
/// The other cases take alerts back first; they're read only to be sure that what they add
/// (`anyway`, `asks`, `alerts_registered_again`) belongs to a device with alerts.
#[test]
fn sign_out_follows_the_file_where_there_are_no_alerts_to_take_back() {
    let file = flow("sign-out.json");
    assert_eq!(file["flow"], "sign-out");
    reads_only(&file, &["flow", "about", "rule", "cases"], "sign-out.json");
    let words = tafs_core::words::WordBook::load(&tafs_core::words::WordBook::default_root(), "en")
        .expect("the words at the pin");
    let mut ran = 0;
    for case in file["cases"].as_array().expect("cases") {
        let id = case["id"].as_str().unwrap();
        reads_all(
            case,
            &["id", "given", "kiff", "expect"],
            &["alerts", "anyway"],
            &[
                "signed_out",
                "kiff_asked",
                "says_why",
                "asks",
                "alerts_registered_again",
            ],
        );
        match case["given"]["alerts"].as_str() {
            Some("none") => {}
            Some("taken_back" | "not_taken_back") => continue,
            other => panic!("{id}: alerts this runner doesn't know: {other:?}"),
        }
        for alerts_only in [
            &case["given"]["anyway"],
            &case["expect"]["asks"],
            &case["expect"]["alerts_registered_again"],
        ] {
            assert!(alerts_only.is_null(), "{id}: a case with no alerts");
        }
        assert_eq!(case["expect"]["kiff_asked"], true, "{id}");
        let out = tafs_core::account::signed_out(kiff_answer(&case["kiff"]));
        assert_eq!(
            Value::Bool(out.is_ok()),
            case["expect"]["signed_out"],
            "{id}: {out:?}"
        );
        // A device left signed in says why, in the line the app shows (main.rs, `not_signed_out`).
        let why = out
            .as_ref()
            .err()
            .map(|e| tafs_core::account::not_signed_out(&words, e).expect("the why line"));
        assert_eq!(
            why.as_ref().is_some_and(|l| !l.trim().is_empty()),
            case["expect"]["says_why"].as_bool().unwrap_or(false),
            "{id}: says why: {why:?}"
        );
        ran += 1;
    }
    assert!(ran >= 5, "the file's cases without alerts: {ran}");
}

/// tafs cloud's answer to the welcome's read as the app gets it: a status and body, "offline"
/// when it wasn't reached, and "late" as no read at all, once `first_welcome::WAIT` has passed.
fn welcome_read(
    answer: &Value,
) -> Option<Result<tafs_core::signin::Answer, tafs_core::signin::KiffError>> {
    match answer {
        Value::Object(a) => Some(Ok(tafs_core::signin::Answer {
            status: a["status"].as_u64().expect("status") as u16,
            body: serde_json::to_vec(&a["body"]).unwrap(),
        })),
        Value::String(s) if s == "offline" => Some(Err(tafs_core::signin::KiffError::Offline)),
        Value::String(s) if s == "late" => None,
        other => panic!("welcome.json: an answer this runner doesn't know: {other}"),
    }
}

#[test]
fn the_welcome_follows_the_file() {
    use tafs_core::first_welcome::{decide, yes_shows, Next, PATH, SEEN_BODY, YES_READ_BODY};
    let file = flow("welcome.json");
    assert_eq!(file["flow"], "welcome");
    reads_only(
        &file,
        &[
            "flow",
            "about",
            "rule",
            "pages",
            "reads",
            "lets_go",
            "starts",
            "decided_within_ms",
            "first_card",
            "yes",
            "open",
        ],
        "welcome.json",
    );

    let mut reads = 0;
    for c in file["reads"]
        .as_array()
        .unwrap()
        .iter()
        .chain(file["starts"].as_array().unwrap())
    {
        let id = c["id"].as_str().unwrap();
        reads_all(
            c,
            &["id", "given", "expect"],
            &["answer", "same_session", "account_load"],
            &["next", "decided_before_account_load"],
        );
        // A start this app knows: the account's own load held while the read answers. The read
        // starts before `open_account` (main.rs `connected`), so it never waits on that load.
        if let Some(load) = c["given"].get("account_load") {
            assert_eq!(load, "held", "{id}");
        }
        if let Some(first) = c["expect"].get("decided_before_account_load") {
            assert_eq!(first, true, "{id}");
        }
        let read = welcome_read(&c["given"]["answer"]);
        let same = c["given"]["same_session"].as_bool().expect("same_session");
        let want = match c["expect"]["next"].as_str().unwrap() {
            "celebrate" => Next::Celebrate,
            "app" => Next::App,
            "nothing" => Next::Nothing,
            other => panic!("{id}: a next this runner doesn't know: {other}"),
        };
        assert_eq!(decide(read.as_ref(), same), want, "{id}");
        reads += 1;
    }
    assert!(reads >= 11, "the file's reads and starts: {reads}");

    let mut lets_go = 0;
    for c in file["lets_go"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        // `given.answer` is listed but not read on purpose: Let's go closes the sheet whatever
        // tafs cloud answers (main.rs `connected` never reads the POST's answer).
        reads_all(
            c,
            &["id", "given", "expect"],
            &["answer"],
            &["sends", "sheet_closes"],
        );
        let sends = &c["expect"]["sends"];
        assert_eq!(
            sends.as_object().unwrap().len(),
            3,
            "{id}: sends is method, path and body"
        );
        assert_eq!(sends["method"], "POST", "{id}");
        assert_eq!(sends["path"], PATH, "{id}");
        assert_eq!(
            sends["body"],
            serde_json::from_slice::<Value>(SEEN_BODY).unwrap(),
            "{id}"
        );
        assert_eq!(c["expect"]["sheet_closes"], true, "{id}");
        lets_go += 1;
    }
    assert!(lets_go >= 3, "the file's Let's go cases: {lets_go}");

    // Every app has decided by then, so nobody waits longer here.
    assert_eq!(
        tafs_core::first_welcome::WAIT.as_millis(),
        u128::from(file["decided_within_ms"].as_u64().unwrap())
    );

    // `pages` is read whole by `first_pages`, whose tests hold its order and where each button leads.
    let (mut shown, mut tapped) = (0, 0);
    for c in file["first_card"].as_array().unwrap() {
        let (id, given) = (c["id"].as_str().unwrap(), &c["given"]);
        let (shows, goes) = tafs_core::first_pages::card(
            given["tafs_approved"].as_u64().unwrap() as usize,
            given["yes_read"].as_bool().unwrap(),
            given["no_card"].as_bool().unwrap_or(false),
        );
        assert_eq!(shows, c["expect"]["shows"].as_bool().unwrap(), "{id}");
        let to = c["expect"]["goes_to"].as_str();
        assert_eq!(goes.cloned(), to.map(|t| t.to_string().into()), "{id}");
    }
    for c in file["yes"].as_array().unwrap() {
        let id = c["id"].as_str().unwrap();
        reads_all(
            c,
            &["id", "given", "expect"],
            &["answer", "tapped"],
            &["shows", "sends", "goes_on"],
        );
        if let Some(answer) = c["given"].get("answer") {
            let want = c["expect"]["shows"].as_bool().expect("shows");
            assert_eq!(yes_shows(welcome_read(answer).as_ref()), want, "{id}");
            shown += 1;
            continue;
        }
        // Its button alone sends that it was read, and goes on; Not now and Why? send nothing.
        let goes_on = c["expect"]["goes_on"].as_bool().expect("goes_on");
        assert_eq!(c["given"]["tapped"] == "go", goes_on, "{id}");
        let sends = &c["expect"]["sends"];
        if goes_on {
            assert_eq!(sends["method"], "POST", "{id}");
            assert_eq!(sends["path"], PATH, "{id}");
            assert_eq!(
                sends["body"],
                serde_json::from_slice::<Value>(YES_READ_BODY).unwrap(),
                "{id}"
            );
        } else {
            assert!(sends.is_null(), "{id}");
        }
        tapped += 1;
    }
    assert!(
        shown >= 6 && tapped >= 3,
        "the file's yes: {shown}, {tapped}"
    );

    for q in file["open"].as_array().unwrap() {
        reads_only(q, &["id", "question"], "welcome.json open");
        assert!(
            q["question"].as_str().is_some_and(|s| !s.trim().is_empty()),
            "{q}"
        );
    }
}
