//! The public text check queues only what's needed: a push, an open or a reopen cancels the run of the head it
//! replaced, and an edit's or a review's run is never cancelled, since a cancelled run at the current head reads as
//! not green. The AppImage check cancels only its own older head's run, and a run by hand never.

use std::path::PathBuf;

fn concurrency_of(workflow: &str) -> (String, String) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../.github/workflows")
        .join(workflow);
    let text = std::fs::read_to_string(&path).expect("the workflow reads");
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == "concurrency:")
        .unwrap_or_else(|| panic!("{workflow} has no top-level concurrency"));
    let (mut group, mut cancel) = (String::new(), String::new());
    for line in lines[at + 1..].iter().take_while(|l| l.starts_with("  ")) {
        if let Some((k, v)) = line.split_once(':') {
            match k.trim() {
                "group" => group = v.trim().to_string(),
                "cancel-in-progress" => cancel = v.trim().to_string(),
                _ => {}
            }
        }
    }
    (group, cancel)
}

#[test]
fn public_text_cancels_only_a_replaced_heads_run_never_an_edits_or_a_reviews() {
    let (group, cancel) = concurrency_of("public-text-pr.yml");
    assert_eq!(
        cancel,
        "${{ github.event_name == 'pull_request' && github.event.action != 'edited' }}"
    );
    for part in [
        "github.event_name == 'pull_request' && github.event.action != 'edited'",
        "github.event.pull_request.number",
        "github.run_id",
    ] {
        assert!(group.contains(part), "the group {group} has no {part}");
    }
}

#[test]
fn the_appimage_check_cancels_only_its_own_older_head_and_a_run_by_hand_never() {
    let (group, cancel) = concurrency_of("appimage.yml");
    assert_eq!(cancel, "${{ github.event_name == 'pull_request' }}");
    for part in [
        "github.event_name == 'pull_request'",
        "github.event.pull_request.number",
        "github.run_id",
    ] {
        assert!(group.contains(part), "the group {group} has no {part}");
    }
}
