//! The shared flow files at the pin (`shared/contracts/flows`): cases every app runs from its own
//! tests, so two apps that draw a line differently fail CI instead of waiting for someone to read
//! both. A case the file adds fails here until this app does as it says.

use std::path::PathBuf;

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
        assert!(
            !case["question"].as_str().unwrap_or_default().is_empty(),
            "{}",
            case["id"]
        );
    }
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
/// asked, and its answer alone says whether the device is signed out.
#[test]
fn sign_out_follows_the_file_where_there_are_no_alerts_to_take_back() {
    let file = flow("sign-out.json");
    assert_eq!(file["flow"], "sign-out");
    let mut ran = 0;
    for case in file["cases"].as_array().expect("cases") {
        if case["given"]["alerts"] != "none" {
            continue;
        }
        let id = case["id"].as_str().unwrap();
        assert_eq!(case["expect"]["kiff_asked"], true, "{id}");
        let out = tafs_core::account::signed_out(kiff_answer(&case["kiff"]));
        assert_eq!(
            Value::Bool(out.is_ok()),
            case["expect"]["signed_out"],
            "{id}: {out:?}"
        );
        ran += 1;
    }
    assert!(ran >= 5, "the file's cases without alerts: {ran}");
}
