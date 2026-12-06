//! The shared approval flow at the pin (`shared/contracts/flows/approval.json`): a phone taps only
//! on `takes: "tap"`, and a computer never taps. Every card in the file is put through what this
//! app does with tafs cloud's ask: only the Card's step (`cards`) is ever signed here, always on
//! the security key (`key_approval::approve` in the app), whatever `takes` says; every other step
//! signs nothing on this computer.

use std::path::PathBuf;

use serde_json::{json, Value};
use tafs_core::setup_approval::{cards_message, signs_here, Decision};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn flow(name: &str) -> Value {
    let path = root().join("shared/contracts/flows").join(name);
    serde_json::from_slice(&std::fs::read(&path).expect("run tools/sync.sh first")).unwrap()
}

const TENANT: &str = "t_01";
const DRAFT: &str = "d_01";
const SHOWN: &str = "v3";

#[test]
fn no_card_in_the_shared_approval_flow_is_approved_with_a_tap() {
    let file = flow("approval.json");
    assert_eq!(file["flow"], "approval");
    let cards = file["cards"].as_array().expect("cards");
    assert!(
        cards.iter().any(|c| c["expect"]["takes"] == "tap"),
        "the file has a card a phone taps, so this reads that very mark"
    );
    for case in cards {
        let id = case["id"].as_str().expect("id");
        let step = case["given"]["step"].as_str().expect("step");
        // tafs cloud's ask for this card's step, with the message this computer would build, so
        // only the step can refuse it.
        let ask = json!({
            "outcome": "sign",
            "session": "s1",
            "ask": {
                "id": "ask_1",
                "step": step,
                "message": cards_message(TENANT, DRAFT, SHOWN),
                "reason": "r",
                "kiff": {"draft": DRAFT, "version": SHOWN},
            },
        });
        let Decision::Sign { ask, .. } = Decision::read(ask.to_string().as_bytes()) else {
            panic!("{id}: tafs cloud's ask isn't read");
        };
        assert_eq!(
            signs_here(&ask, DRAFT, SHOWN, TENANT),
            step == "cards",
            "{id}: only the Card's step is signed here, on the security key"
        );
    }
}

/// `Signs::tap` reads tafs cloud's mark for the phones; nothing in this app chooses how to approve
/// by it, so a card marked as a tap still goes to the security key.
#[test]
fn the_app_never_chooses_a_tap_by_the_card_s_mark() {
    let mut found = Vec::new();
    let mut dirs = vec![root().join("crates/tafs-app/src")];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).expect("the app's sources") {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                for (n, line) in text.lines().enumerate() {
                    if line.contains(".tap()") || line.contains("Signs::tap") {
                        found.push(format!("{}:{}", path.display(), n + 1));
                    }
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "the card's tap mark chooses a path at {found:?}"
    );
}
