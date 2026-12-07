//! The shared approval flow at the pin (`shared/contracts/flows/approval.json`): a phone taps only
//! on `takes: "tap"`, and a computer never taps. Every card in the file is put through what this
//! app does with tafs cloud's ask: only the Card's step (`cards`) is ever signed here, always on
//! the security key (`key_approval::approve` in the app), whatever `takes` says; every other step
//! signs nothing on this computer. The card's `takes` is crate-private to tafs-core
//! (`coach::Signs`), so the compiler keeps the app from choosing how to approve by it.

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
