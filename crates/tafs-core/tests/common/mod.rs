//! What the shared flow runners have in common: each one names every key it reads, so a key the
//! file adds fails the runner until someone decides what this app does with it, instead of being
//! skipped.

use serde_json::Value;

/// Fails with `what` when `v` has a key that isn't in `known`. A value that isn't an object has
/// no keys to read.
pub fn reads_only(v: &Value, known: &[&str], what: &str) {
    let unread: Vec<&String> = v
        .as_object()
        .map(|o| o.keys().filter(|k| !known.contains(&k.as_str())).collect())
        .unwrap_or_default();
    assert!(
        unread.is_empty(),
        "{what}: keys this runner doesn't read: {unread:?}"
    );
}

/// A case's own keys (`top`), and its `given` and `expect` keys, must be ones the runner reads.
pub fn reads_all(case: &Value, top: &[&str], given: &[&str], expect: &[&str]) {
    let id = case["id"].as_str().unwrap_or("?");
    reads_only(case, top, id);
    reads_only(&case["given"], given, &format!("{id} given"));
    reads_only(&case["expect"], expect, &format!("{id} expect"));
}
