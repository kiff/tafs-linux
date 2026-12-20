use super::*;
use serde_json::json;

/// tafs cloud's built body, in its own key order: never the bytes signed.
const BODY: &str = r#"{"label":"Refunds","agent_id":"refunds","cards":[{"subject":"refunds","id":"refunds-reads","domain":"gateway","grants":[{"action":"list_charges"}]}],"openings_digest":"od_1"}"#;

/// The same body as its canonical JSON (JCS): what this computer previews, signs and sends.
const CANONICAL: &str = r#"{"agent_id":"refunds","cards":[{"domain":"gateway","grants":[{"action":"list_charges"}],"id":"refunds-reads","subject":"refunds"}],"label":"Refunds","openings_digest":"od_1"}"#;

fn preview() -> Value {
    json!({"agent_id": "refunds", "card_title": "Refunds",
        "cards": [{"id": "refunds-reads", "title": "Reads", "lines": ["List charges: reads only"]}],
        "openings_digest": "od_1"})
}

fn why(body: &str, preview: Option<Value>, agent: &str) -> Option<&'static str> {
    check(body.as_bytes(), preview.as_ref(), agent, None)
        .err()
        .map(Refused::name)
}

/// Why the canonical body with `replaces` added is refused, for a card that shows `shown`.
fn why_replacing(replaces: Value, shown: Option<(&str, &str)>) -> Option<&'static str> {
    let body = with(|v| v["replaces"] = replaces);
    check(body.as_bytes(), Some(&preview()), "refunds", shown)
        .err()
        .map(Refused::name)
}

/// A body with `f` applied, as its canonical bytes.
fn with(f: impl FnOnce(&mut Value)) -> String {
    let mut v: Value = serde_json::from_str(CANONICAL).unwrap();
    f(&mut v);
    String::from_utf8(canonical(v.to_string().as_bytes()).unwrap()).unwrap()
}

fn preview_with(f: impl FnOnce(&mut Value)) -> Option<Value> {
    let mut p = preview();
    f(&mut p);
    Some(p)
}

#[test]
fn the_built_body_turns_into_its_canonical_bytes() {
    assert_eq!(canonical(BODY.as_bytes()).unwrap(), CANONICAL.as_bytes());
    // An integer past 2^53 has no canonical form: nothing is shown or signed.
    assert_eq!(canonical(br#"{"n": 9007199254740993}"#), None);
    assert_eq!(canonical(b"not json"), None);
}

#[test]
fn a_draft_kiff_words_for_these_bytes_is_signed_and_shown_in_kiffs_words() {
    let shown = check(CANONICAL.as_bytes(), Some(&preview()), "refunds", None).unwrap();
    assert_eq!(shown.body, CANONICAL.as_bytes());
    assert_eq!(shown.card_title.as_deref(), Some("Refunds"));
    // A title of only characters that draw nothing is none: the app shows nothing to sign.
    let unseen = preview_with(|p| p["card_title"] = json!("\u{200B}\u{2060}"));
    let shown = check(CANONICAL.as_bytes(), unseen.as_ref(), "refunds", None).unwrap();
    assert_eq!(shown.card_title, None);
    assert_eq!(
        shown.cards,
        [CardWords {
            title: "Reads".into(),
            lines: vec!["List charges: reads only".into()]
        }]
    );
}

#[test]
fn each_refusal_says_why_as_the_shared_rows_do() {
    let p = || Some(preview());
    // canonical: tafs cloud's own key order, spacing, a key written twice.
    assert_eq!(why(BODY, p(), "refunds"), Some("canonical"));
    assert_eq!(
        why(&format!("{CANONICAL} "), p(), "refunds"),
        Some("canonical")
    );
    let twice = CANONICAL.replacen(
        r#""label":"Refunds""#,
        r#""label":"Refunds","label":"Refunds""#,
        1,
    );
    assert_eq!(why(&twice, p(), "refunds"), Some("canonical"));
    // preview: none came, or not an object.
    assert_eq!(why(CANONICAL, None, "refunds"), Some("preview"));
    assert_eq!(why(CANONICAL, Some(json!([])), "refunds"), Some("preview"));
    // keys: a top-level key a draft doesn't carry.
    let extra = with(|v| v["grant_everything"] = json!(true));
    assert_eq!(why(&extra, p(), "refunds"), Some("keys"));
    assert_eq!(why("[]", p(), "refunds"), Some("keys"));
    // agent: no step agent; another on the draft, in KIFF's answer, or as a Card's subject.
    assert_eq!(why(CANONICAL, p(), " "), Some("agent"));
    assert_eq!(why(CANONICAL, p(), "other"), Some("agent"));
    assert_eq!(
        why(
            CANONICAL,
            preview_with(|p| p["agent_id"] = json!("other")),
            "refunds"
        ),
        Some("agent")
    );
    let subject = with(|v| v["cards"][0]["subject"] = json!("other"));
    assert_eq!(why(&subject, p(), "refunds"), Some("agent"));
    // digest: one side only, or another value.
    assert_eq!(
        why(
            CANONICAL,
            preview_with(|p| p["openings_digest"] = json!("od_2")),
            "refunds"
        ),
        Some("digest")
    );
    let none = with(|v| {
        v.as_object_mut().unwrap().remove("openings_digest");
    });
    assert_eq!(why(&none, p(), "refunds"), Some("digest"));
    assert_eq!(
        why(
            CANONICAL,
            preview_with(|p| {
                p.as_object_mut().unwrap().remove("openings_digest");
            }),
            "refunds"
        ),
        Some("digest")
    );
    let contract = with(|v| v["contract_digest"] = json!("cd_1"));
    assert_eq!(why(&contract, p(), "refunds"), Some("digest"));
    // unworded: a Card KIFF doesn't word, words twice, words with no line, or a count that differs.
    assert_eq!(
        why(
            CANONICAL,
            preview_with(|p| p["cards"][0]["id"] = json!("x")),
            "refunds"
        ),
        Some("unworded")
    );
    assert_eq!(
        why(
            CANONICAL,
            preview_with(|p| p["cards"][0]["lines"] = json!([" ", ""])),
            "refunds"
        ),
        Some("unworded")
    );
    // A Card worded only by characters that draw nothing is unworded (table B, B2g/B2h).
    assert_eq!(
        why(
            CANONICAL,
            preview_with(|p| p["cards"][0]["lines"] = json!(["\u{200B}"])),
            "refunds"
        ),
        Some("unworded")
    );
    let hidden_only = json!(["\u{2060}\u{FEFF} \u{00AD}\u{200E}"]);
    assert_eq!(
        why(
            CANONICAL,
            preview_with(|p| p["cards"][0]["lines"] = hidden_only),
            "refunds"
        ),
        Some("unworded")
    );
    assert_eq!(
        why(
            CANONICAL,
            preview_with(|p| p["cards"][0]["lines"] = json!(["a", 1])),
            "refunds"
        ),
        Some("unworded")
    );
    assert_eq!(
        why(
            CANONICAL,
            preview_with(|p| p["cards"] = json!([])),
            "refunds"
        ),
        Some("unworded")
    );
    let two = with(|v| {
        let c = v["cards"][0].clone();
        v["cards"].as_array_mut().unwrap().push(c);
    });
    let twice_worded = preview_with(|p| {
        let c = p["cards"][0].clone();
        p["cards"].as_array_mut().unwrap().push(c);
    });
    assert_eq!(why(&two, twice_worded, "refunds"), Some("unworded"));
    let empty = with(|v| v["cards"] = json!([]));
    assert_eq!(
        why(&empty, preview_with(|p| p["cards"] = json!([])), "refunds"),
        Some("unworded")
    );
}

#[test]
fn blank_lines_are_dropped_and_cards_are_drawn_in_the_drafts_order() {
    let two = with(|v| {
        let mut c = v["cards"][0].clone();
        c["id"] = json!("refunds-writes");
        v["cards"].as_array_mut().unwrap().push(c);
    });
    let p = preview_with(|p| {
        p["cards"] = json!([
            {"id": "refunds-writes", "title": "Writes", "lines": ["Refund: asks", " "]},
            {"id": "refunds-reads", "title": "Reads", "lines": ["", "List charges"]}
        ])
    });
    let shown = check(two.as_bytes(), p.as_ref(), "refunds", None).unwrap();
    assert_eq!(
        shown.cards,
        [
            CardWords {
                title: "Reads".into(),
                lines: vec!["List charges".into()]
            },
            CardWords {
                title: "Writes".into(),
                lines: vec!["Refund: asks".into()]
            },
        ]
    );
    // A draft with no Cards, said so (`no_tools`), words nothing and is signed.
    let none = with(|v| {
        v["cards"] = json!([]);
        v["no_tools"] = json!(true);
    });
    assert!(check(
        none.as_bytes(),
        preview_with(|p| p["cards"] = json!([])).as_ref(),
        "refunds",
        None
    )
    .is_ok());
}

/// A built draft that replaces the one the card shows is signed only when `replaces` is exactly
/// `{draft, version}`, both non-empty strings, naming the card's own draft at the version shown.
#[test]
fn a_replace_is_signed_only_as_the_cards_own_draft_at_the_version_shown() {
    let card = Some(("drf_coach", "v3"));
    let mine = json!({"draft": "drf_coach", "version": "v3"});
    assert_eq!(why_replacing(mine.clone(), card), None);
    for (r, shown) in [
        (json!({"draft": "drf_other", "version": "v3"}), card),
        (json!({"draft": "drf_coach", "version": "v2"}), card),
        (
            json!({"agent": "x", "draft": "drf_coach", "version": "v3"}),
            card,
        ),
        (json!({"draft": "drf_coach"}), card),
        (json!({"draft": "drf_coach", "version": 3}), card),
        (json!(["drf_coach", "v3"]), card),
        (json!({"draft": "", "version": ""}), Some(("", ""))),
        (mine.clone(), None),
        (mine, Some(("drf_coach", ""))),
    ] {
        let said = why_replacing(r.clone(), shown);
        assert_eq!(said, Some("replaces"), "{r} {shown:?}");
    }
    // Without a replace, the card's draft changes nothing.
    assert!(check(CANONICAL.as_bytes(), Some(&preview()), "refunds", card).is_ok());
}

/// Every row of the shared table every app's sign check reads (`shared/vectors/sign-check.json`)
/// comes out as it says: signed with KIFF's lines Card by Card in the draft's order, or refused
/// for the one reason it names.
#[test]
fn every_row_of_the_shared_sign_check_table_comes_out_as_it_says() {
    let path = format!(
        "{}/../../shared/vectors/sign-check.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let vector: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let rows = vector["rows"].as_array().unwrap();
    assert!(rows.len() >= 30);
    for row in rows {
        let name = row["name"].as_str().unwrap();
        let draft = row["draft"].as_str().unwrap().as_bytes();
        let preview = Some(&row["preview"]).filter(|p| !p.is_null());
        let agent = row["agent"].as_str().unwrap_or_default();
        let shown = row["card_draft"].as_str().zip(row["card_version"].as_str());
        let came = check(draft, preview, agent, shown);
        match (&row["out"]["sign"], &row["out"]["refuse"]) {
            (Value::Array(cards), _) => {
                let checked = came.unwrap_or_else(|why| panic!("{name}: refused {}", why.name()));
                let lines: Vec<Vec<String>> =
                    checked.cards.iter().map(|c| c.lines.clone()).collect();
                let want: Vec<Vec<String>> =
                    serde_json::from_value(Value::Array(cards.clone())).unwrap();
                assert_eq!(lines, want, "{name}");
                assert_eq!(checked.body, draft, "{name}: the exact bytes");
            }
            (_, Value::String(why)) => {
                assert_eq!(came.err().map(Refused::name), Some(why.as_str()), "{name}");
            }
            _ => panic!("{name}: a row says sign or refuse"),
        }
    }
}
