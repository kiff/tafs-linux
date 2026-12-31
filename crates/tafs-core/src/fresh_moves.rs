//! What a new sign-in of a connection that signed out brings back (`fresh_moves` on a grant read
//! alone), and the hash a fresh sign-in's yes names of it (`with_sha256`), as the Mac's
//! `FreshMoves` and every phone work it out. planque works the same out of the list it would move,
//! and refuses a yes over another (`fresh_list_changed`); the shared cases are
//! `vectors/fresh-moves.json`.

use serde_json::Value;

/// One connection a new sign-in brings back: its id, and its taf's name ("" for none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshMove {
    pub id: String,
    pub taf: String,
}

/// The list as planque serves it, read leniently: an entry that isn't an object, or has no id,
/// is no connection, and the list is then not whole (`whole` false), since its hash would name
/// another list than planque's. A taf's name that isn't text is "". None where there's no list.
pub fn read(v: Option<&Value>) -> Option<(Vec<FreshMove>, bool)> {
    let served = v?.as_array()?;
    let moves: Vec<FreshMove> = served
        .iter()
        .filter_map(|e| {
            let id = e.get("id").and_then(Value::as_str).unwrap_or_default();
            (!id.is_empty()).then(|| FreshMove {
                id: id.to_owned(),
                taf: e
                    .get("taf")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
            })
        })
        .collect();
    let whole = moves.len() == served.len();
    Some((moves, whole))
}

/// SHA-256, lowercase hex, of each connection's id, a tab, its taf's name and a line break, in
/// the list's order, as UTF-8.
pub fn sha256(moves: &[FreshMove]) -> String {
    let text: String = moves
        .iter()
        .map(|m| format!("{}\t{}\n", m.id, m.taf))
        .collect();
    crate::attach::sha256(text.as_bytes())
}

/// Sign in again on a connection planque marks `reconnect: "fresh"`, handed to the phone: the ask, and the other
/// connections the person reads before it, from the grant read alone. The phone reads the grant itself and signs over
/// its own read; this computer shows the list and asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ready {
    /// planque's `connect-fresh` on the account's own grant (`asks::grant_fresh_path`).
    pub path: String,
    /// Its body: the grant's digest, its profile's hash where it has one, and the list's hash as this computer drew it.
    pub body: Vec<u8>,
    /// The other connections it brings back, each by its taf's name, in planque's order: this one left out.
    pub others: Vec<FreshMove>,
}

/// None where nothing may be asked: no grant, or one planque doesn't mark fresh; an id that isn't planque's, or a digest
/// that doesn't match what it covers; no list, an empty one, or one not read whole. The list's hash is worked out here
/// from the list shown, never taken from planque's answer.
pub fn ready(grant: Option<&crate::connections::Grant>, tenant: &str) -> Option<Ready> {
    let g = grant?;
    if !g.reconnects_fresh() || !g.digest_matches || !g.fresh_moves_whole || tenant.is_empty() {
        return None;
    }
    let moves = g.fresh_moves.as_ref().filter(|m| !m.is_empty())?;
    let profile = match &g.profile {
        Some(p) => Some(crate::jcs::digest(p).ok()?),
        None => None,
    };
    let body = crate::asks::grant_fresh_body(&g.digest, profile.as_deref(), &sha256(moves))?;
    let path = crate::asks::grant_fresh_path(tenant, &g.id);
    crate::asks::grant_approve_askable(&path, tenant, &body).then(|| Ready {
        path,
        body,
        others: moves.iter().filter(|m| m.id != g.id).cloned().collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn vectors() -> Value {
        let path = format!(
            "{}/../../shared/vectors/fresh-moves.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    #[test]
    fn hashes_each_shared_case_as_every_app_does() {
        let v = vectors();
        let cases = v["cases"].as_array().unwrap();
        assert!(cases.len() >= 2, "the shared cases");
        for c in cases {
            let (moves, whole) = read(c.get("moves")).unwrap();
            assert!(whole, "{}", c["name"]);
            assert_eq!(
                sha256(&moves),
                c["sha256"].as_str().unwrap(),
                "{}",
                c["name"]
            );
        }
    }

    #[test]
    fn reads_a_list_with_an_entry_that_has_no_id_as_not_whole() {
        let (moves, whole) = read(Some(&json!([
            {"id": "grt_a1", "taf": "Refunds"},
            {"taf": "no id"},
            {"id": "", "taf": "empty id"},
            "not an entry",
            {"id": "grt_b2", "taf": 7}
        ])))
        .unwrap();
        assert!(!whole);
        assert_eq!(
            moves,
            vec![
                FreshMove {
                    id: "grt_a1".into(),
                    taf: "Refunds".into()
                },
                FreshMove {
                    id: "grt_b2".into(),
                    taf: String::new()
                },
            ]
        );
        assert_eq!(read(None), None);
        assert_eq!(read(Some(&json!({"id": "grt_a1"}))), None);
        assert_eq!(read(Some(&json!([]))), Some((vec![], true)));
    }

    /// planque's grant read alone, marked fresh, with its digest over what it covers, as `Grant::read_all` checks it.
    fn fresh(moves: Value) -> Vec<u8> {
        let mut g = json!({
            "id": "grt_AbCd-_0123456789", "status": "needs_reconnect", "text": "Stripe", "vendor": "Stripe",
            "request": {"server": "mcp.stripe.example", "agent": "refunds", "tools": []},
            "events": [], "reconnect": "fresh", "fresh_moves": moves
        });
        let covered = crate::connections::digest_covers(&g).unwrap();
        g["digest"] = json!(crate::jcs::digest(&covered).unwrap());
        serde_json::to_vec(&g).unwrap()
    }

    const ID: &str = "grt_AbCd-_0123456789";

    #[test]
    fn asks_the_new_sign_in_over_the_list_it_brings_back_by_its_hash() {
        let two = json!([{"id": ID, "taf": "Refunds"}, {"id": "grt_b2", "taf": "Invoices"}]);
        let g = crate::connections::Grant::read_one(&fresh(two.clone()), ID).unwrap();
        assert!(g.digest_matches && g.reconnects_fresh() && g.fresh_moves_whole);
        let r = ready(Some(&g), "t1").unwrap();
        assert_eq!(r.path, format!("/v1/accounts/t1/grants/{ID}/connect-fresh"));
        let (moves, _) = read(Some(&two)).unwrap();
        let body: Value = serde_json::from_slice(&r.body).unwrap();
        assert_eq!(body["with_sha256"], sha256(&moves));
        assert_eq!(body["digest"], g.digest.as_str());
        // The person reads the others, this one left out.
        assert_eq!(
            r.others,
            vec![FreshMove {
                id: "grt_b2".into(),
                taf: "Invoices".into()
            }]
        );
        // Another grant's answer reads as none.
        assert!(
            crate::connections::Grant::read_one(&fresh(two), "grt_Other-_0123456789").is_none()
        );
    }

    #[test]
    fn asks_nothing_over_a_list_not_whole_a_digest_that_doesnt_match_or_a_grant_not_marked_fresh() {
        let whole = json!([{"id": ID, "taf": "Refunds"}]);
        let read_one = |b: &[u8]| crate::connections::Grant::read_one(b, ID);
        assert!(ready(None, "t1").is_none());
        assert!(
            ready(read_one(&fresh(whole.clone())).as_ref(), "").is_none(),
            "no account"
        );
        // An entry with no id: read, and not whole.
        let holed = read_one(&fresh(
            json!([{"id": ID, "taf": "Refunds"}, {"taf": "no id"}]),
        ))
        .unwrap();
        assert!(!holed.fresh_moves_whole);
        assert!(ready(Some(&holed), "t1").is_none());
        assert!(
            ready(read_one(&fresh(json!([]))).as_ref(), "t1").is_none(),
            "an empty list"
        );
        // A digest that doesn't cover what was sent: the request changed after it.
        let mut v: Value = serde_json::from_slice(&fresh(whole.clone())).unwrap();
        v["request"]["agent"] = json!("someone-else");
        let changed = read_one(&serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(!changed.digest_matches);
        assert!(ready(Some(&changed), "t1").is_none());
        // Not marked fresh, or no list served.
        let mut plain: Value = serde_json::from_slice(&fresh(whole)).unwrap();
        plain.as_object_mut().unwrap().remove("reconnect");
        let plain = read_one(&serde_json::to_vec(&plain).unwrap()).unwrap();
        assert!(ready(Some(&plain), "t1").is_none());
        let mut none: Value = serde_json::from_slice(&fresh(json!([]))).unwrap();
        none.as_object_mut().unwrap().remove("fresh_moves");
        assert!(ready(read_one(&serde_json::to_vec(&none).unwrap()).as_ref(), "t1").is_none());
    }
}
