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
}
