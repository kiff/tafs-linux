//! As Android's `ToolKindsTest`: rows from KIFF's drafted grants only, read leniently, in the
//! Cards' order; choices from the floor up, never into money; a pick only a row offers.

use super::*;
use crate::drafts::AgentDraft;

fn cards(grants: &str) -> Vec<DraftCard> {
    let body = format!(
        r#"{{"id":"d","agent_id":"a","status":"draft","version":"v1","cards":[{{"grants":[{grants}]}}]}}"#
    );
    AgentDraft::read(body.as_bytes())
        .expect("a draft")
        .cards
        .unwrap_or_default()
}

fn en() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

#[test]
fn rows_come_from_kiffs_classes_in_the_cards_order() {
    let rows = rows(&cards(concat!(
        r#"{"action":"stripe_list_charges","title":"Look up payments","tool_class":"read","kind_known":true},"#,
        r#"{"action":"gmail_add_label","title":"Add a label","tool_class":"delete","kind_floor":"irreversible"},"#,
        r#"{"action":"stripe_api_details","tool_class":"irreversible","kind_floor":"read","kind_unknown":true},"#,
        r#"{"action":"stripe_get_balance","tool_class":"irreversible","kind_floor":"read"},"#,
        r#"{"action":"stripe_create_refund","title":"Refund a payment","tool_class":"money"},"#,
        r#"{"action":"no_class_here","title":"Not drawn"}"#,
    )));
    let actions: Vec<_> = rows.iter().map(|r| r.action.as_str()).collect();
    assert_eq!(
        actions,
        [
            "stripe_list_charges",
            "gmail_add_label",
            "stripe_api_details",
            "stripe_get_balance",
            "stripe_create_refund"
        ]
    );
    assert_eq!(rows[0].sureness, Sureness::Known);
    assert_eq!(rows[1].sureness, Sureness::Guessed);
    assert_eq!(
        rows[2].sureness,
        Sureness::Unknown,
        "KIFF's own mark: it doesn't know the tool"
    );
    assert_eq!(
        rows[2].choices,
        [ToolKind::Read, ToolKind::Irreversible, ToolKind::Delete],
        "on a read floor: it only reads, or its class and stricter, never a change"
    );
    assert_eq!(
        rows[2].title, "stripe_api_details",
        "the action names it when KIFF sends no title"
    );
    assert_eq!(
        rows[3].sureness,
        Sureness::Guessed,
        "not known only by KIFF's mark, never from a read floor"
    );
    assert_eq!(rows[4].choices, [ToolKind::Money], "money stays money");
    assert_eq!(rows[4].sureness, Sureness::Unmarked);
}

#[test]
fn a_grants_own_kind_wins_and_the_groups_go_reads_first_money_last() {
    let rows = rows(&cards(concat!(
        r#"{"action":"refund","tool_class":"money"},"#,
        r#"{"action":"label","tool_class":"delete","kind":"write","kind_floor":"write"},"#,
        r#"{"action":"read","tool_class":"read"}"#,
    )));
    assert_eq!(
        rows.iter().find(|r| r.action == "label").unwrap().kind,
        ToolKind::Write
    );
    let kinds: Vec<_> = groups(&rows).into_iter().map(|(k, _)| k).collect();
    assert_eq!(kinds, [ToolKind::Read, ToolKind::Write, ToolKind::Money]);
}

#[test]
fn each_action_once_and_odd_shapes_are_none_and_never_fail_the_draft() {
    let rows = rows(&cards(concat!(
        r#"{"action":"a","tool_class":"write"},{"action":"a","tool_class":"delete"},"#,
        r#"{"action":"b","tool_class":7},"#,
        r#"{"action":"c","tool_class":"write","kind_floor":{"x":1},"kind_known":"true","kind_unknown":"true"},"#,
        r#"{"action":"d","tool_class":"spend"}"#,
    )));
    let actions: Vec<_> = rows.iter().map(|r| r.action.as_str()).collect();
    assert_eq!(actions, ["a", "c"]);
    assert_eq!(rows[0].tool_class, ToolKind::Write);
    assert_eq!(
        rows[1].sureness,
        Sureness::Unmarked,
        "a floor of another shape is the class, and known or unknown only as a JSON true"
    );
}

#[test]
fn the_choices_run_from_the_floor_up_never_into_money() {
    assert_eq!(
        choices(ToolKind::Irreversible, ToolKind::Delete),
        [ToolKind::Irreversible, ToolKind::Delete]
    );
    assert_eq!(choices(ToolKind::Read, ToolKind::Money), [ToolKind::Money]);
    assert!(!choices(ToolKind::Read, ToolKind::Irreversible).contains(&ToolKind::Money));
    assert!(
        !choices(ToolKind::Read, ToolKind::Irreversible).contains(&ToolKind::Write),
        "no write on a read floor (KIFF refuses it)"
    );
    assert_eq!(
        choices(ToolKind::Read, ToolKind::Read),
        [
            ToolKind::Read,
            ToolKind::Write,
            ToolKind::Irreversible,
            ToolKind::Delete
        ],
        "a tool that is a read stays a read"
    );
    for floor in ToolKind::ALL {
        for class in ToolKind::ALL {
            for k in choices(floor, class) {
                assert!(
                    k >= floor || (floor == ToolKind::Read),
                    "never below the floor"
                );
                assert!(
                    k != ToolKind::Money || class == ToolKind::Money || floor == ToolKind::Money,
                    "never into money"
                );
            }
        }
    }
}

#[test]
fn a_pick_is_only_a_kind_the_row_offers_and_the_drafted_kind_takes_it_back() {
    let rows = rows(&cards(concat!(
        r#"{"action":"details","tool_class":"irreversible","kind_floor":"read"},"#,
        r#"{"action":"label","tool_class":"delete","kind_floor":"irreversible"},"#,
        r#"{"action":"refund","tool_class":"money"},"#,
        r#"{"action":"known","tool_class":"write","kind_known":true}"#,
    )));
    let none = BTreeMap::new();
    let mut picks = pick(&rows, &none, "details", ToolKind::Read).unwrap();
    assert_eq!(picks.get("details"), Some(&ToolKind::Read));
    assert_eq!(
        pick(&rows, &picks, "details", ToolKind::Write),
        None,
        "no write on a read floor"
    );
    assert_eq!(
        pick(&rows, &picks, "label", ToolKind::Money),
        None,
        "never into money"
    );
    assert_eq!(
        pick(&rows, &picks, "label", ToolKind::Write),
        None,
        "not below the floor"
    );
    assert_eq!(
        pick(&rows, &picks, "refund", ToolKind::Read),
        None,
        "money stays money"
    );
    assert_eq!(
        pick(&rows, &picks, "known", ToolKind::Read),
        None,
        "a known write isn't lowered"
    );
    assert_eq!(
        pick(&rows, &picks, "nothing", ToolKind::Read),
        None,
        "no row, no pick"
    );
    picks = pick(&rows, &picks, "label", ToolKind::Irreversible).unwrap();
    picks = pick(&rows, &picks, "known", ToolKind::Irreversible).unwrap();
    assert_eq!(
        picks.keys().map(String::as_str).collect::<Vec<_>>(),
        ["details", "known", "label"]
    );
    // Only the picks below the drafted kind are said and signed as the person's.
    let low: Vec<_> = lowered(&rows, &picks)
        .into_iter()
        .map(|(r, k)| (r.action.as_str(), k))
        .collect();
    assert_eq!(
        low,
        [
            ("details", ToolKind::Read),
            ("label", ToolKind::Irreversible)
        ]
    );
    assert_eq!(
        with_picks(&rows, &picks)
            .iter()
            .find(|r| r.action == "details")
            .unwrap()
            .kind,
        ToolKind::Read
    );
    // Picking the drafted kind again takes the pick back.
    let back = pick(&rows, &picks, "details", ToolKind::Irreversible).unwrap();
    assert_eq!(
        back.keys().map(String::as_str).collect::<Vec<_>>(),
        ["known", "label"]
    );
}

#[test]
fn the_section_says_each_kind_and_how_sure_kiff_is_in_the_shared_words() {
    let w = en();
    let rows = rows(&cards(concat!(
        r#"{"action":"list","title":"Look up payments","tool_class":"read","kind_known":true},"#,
        r#"{"action":"label","title":"Add a label","tool_class":"delete","kind_floor":"irreversible"},"#,
        r#"{"action":"details","title":"API details","tool_class":"irreversible","kind_floor":"read","kind_unknown":true},"#,
        r#"{"action":"export","title":"Export a report","tool_class":"irreversible","kind_unknown":true},"#,
        r#"{"action":"refund","title":"Refund a payment","tool_class":"money"}"#,
    )));
    let l = lines(&w, &rows, "Stripe").unwrap().unwrap();
    assert_eq!(l.heading, "What this taf may do");
    assert_eq!(
        l.unknown_count.as_deref(),
        Some("2 tools KIFF doesn't know")
    );
    let heads: Vec<_> = l.groups.iter().map(|g| g.heading.as_str()).collect();
    assert_eq!(
        heads,
        [
            "Reads · always allowed",
            "Can't be undone · asks you each time",
            "Deletes · closed",
            "Money · asks you every time",
        ]
    );
    let row = |a: &str| {
        l.groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.action == a)
            .unwrap()
            .clone()
    };
    assert_eq!(row("list").mark.as_deref(), Some("✓ known"));
    assert_eq!(
        row("list").why.as_deref(),
        Some("Checked by KIFF for Stripe. You can make it stricter.")
    );
    assert_eq!(row("label").mark.as_deref(), Some("? guessed"));
    assert_eq!(row("details").mark.as_deref(), Some("not known"));
    assert!(row("details")
        .why
        .unwrap()
        .contains("Stripe marks it as read-only"));
    // Not known with no read floor: it asks each time, and never says the app marks it read-only.
    assert_eq!(row("export").mark.as_deref(), Some("not known"));
    assert_eq!(
        row("export").why.as_deref(),
        Some("KIFF doesn't know what this tool does, so it asks you each time.")
    );
    assert_eq!(row("refund").mark, None);
    assert_eq!(row("refund").why, None);
    // No class from KIFF: nothing drawn.
    assert_eq!(lines(&w, &[], "Stripe").unwrap(), None);
}

#[test]
fn every_kind_has_its_words_in_every_app_language() {
    for lang in crate::words::SHIPPED {
        let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
        for k in ToolKind::ALL {
            assert!(!name(&w, k).unwrap().is_empty(), "{lang}: {k:?}");
            assert!(!rule(&w, k).unwrap().is_empty(), "{lang}: {k:?}");
        }
        let rows = rows(&cards(concat!(
            r#"{"action":"x","tool_class":"irreversible","kind_floor":"read","kind_unknown":true},"#,
            r#"{"action":"y","tool_class":"write","kind_unknown":true}"#,
        )));
        assert!(lines(&w, &rows, "Stripe").unwrap().is_some(), "{lang}");
    }
}

#[test]
fn a_signed_kind_below_kiffs_floor_is_drawn_at_the_class() {
    let rows = rows(&cards(concat!(
        r#"{"action":"gmail_send","tool_class":"write","kind_floor":"write","kind":"read"},"#,
        r#"{"action":"stripe_get_balance","tool_class":"irreversible","kind_floor":"read","kind":"read"}"#,
    )));
    // Below the floor: KIFF refuses it, so it's never drawn as a read.
    assert_eq!(rows[0].kind, ToolKind::Write);
    // At the floor: the person's lowered kind stands.
    assert_eq!(rows[1].kind, ToolKind::Read);
}
