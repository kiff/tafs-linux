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
        r#"{"action":"stripe_list_charges","title":"Look up payments","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind_known":true,"gate":"none"},"#,
        r#"{"action":"gmail_add_label","title":"Add a label","tool_class":"delete","kind_choices":["irreversible","delete"],"kind_floor":"irreversible","gate":"closed"},"#,
        r#"{"action":"stripe_api_details","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},"#,
        r#"{"action":"stripe_get_balance","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read"},"#,
        r#"{"action":"stripe_create_refund","title":"Refund a payment","tool_class":"money","kind_choices":["money"],"gate":"asks"},"#,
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
        r#"{"action":"refund","tool_class":"money","kind_choices":["money"],"gate":"asks"},"#,
        r#"{"action":"label","tool_class":"delete","kind_choices":["write","irreversible","delete"],"kind":"write","kind_floor":"write","gate":"closed"},"#,
        r#"{"action":"read","tool_class":"read","kind_choices":["read","irreversible","delete"],"gate":"none"}"#,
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
        r#"{"action":"a","tool_class":"write","kind_choices":["write","irreversible","delete"],"gate":"none"},{"action":"a","tool_class":"delete","kind_choices":["delete"],"gate":"closed"},"#,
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
fn the_choices_are_kiffs_served_list_never_worked_out_here() {
    // KIFF's kind_choices, as kiff/cloud's kindChoices serves them (its table, held to what it
    // issues): on a read floor "it only reads", then the class and stricter, never a write,
    // whatever the class. Worked out here, a read or write tool on a read floor was offered
    // Write, which KIFF refuses to issue (kindBelowFloor).
    let rows = rows(&cards(concat!(
        r#"{"action":"r","tool_class":"read","kind_floor":"read","kind_choices":["read","irreversible","delete"]},"#,
        r#"{"action":"w","tool_class":"write","kind_floor":"read","kind_choices":["read","irreversible","delete"]},"#,
        r#"{"action":"m","tool_class":"money","kind_choices":["money"]},"#,
        r#"{"action":"none","tool_class":"irreversible","kind_floor":"read"},"#,
        r#"{"action":"shape","tool_class":"write","kind_choices":"write"},"#,
        r#"{"action":"mixed","tool_class":"write","kind_choices":["write",7]},"#,
        r#"{"action":"odd","tool_class":"write","kind_choices":["write","launch","write"," delete "]}"#,
    )));
    use ToolKind::*;
    assert_eq!(rows[0].choices, [Read, Irreversible, Delete]);
    assert_eq!(rows[1].choices, [Read, Irreversible, Delete]);
    assert_eq!(rows[2].choices, [Money]);
    // None served, or a list of another shape: nothing is offered, and no pick is taken.
    assert!(rows[3].choices.is_empty());
    assert!(rows[4].choices.is_empty());
    assert!(rows[5].choices.is_empty());
    let none = BTreeMap::new();
    for k in ToolKind::ALL {
        assert!(pick(&rows, &none, "none", k).is_none());
        assert!(pick(&rows, &none, "shape", k).is_none());
    }
    // A name this app doesn't know isn't offered, and each kind is offered once.
    assert_eq!(rows[6].choices, [Write, Delete]);
    // Write is never picked where KIFF didn't serve it.
    assert!(pick(&rows, &none, "r", Write).is_none());
    assert!(pick(&rows, &none, "w", Write).is_none());
    assert!(pick(&rows, &none, "w", Read).is_some());
}

#[test]
fn a_pick_is_only_a_kind_the_row_offers_and_the_drafted_kind_takes_it_back() {
    let rows = rows(&cards(concat!(
        r#"{"action":"details","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read"},"#,
        r#"{"action":"label","tool_class":"delete","kind_choices":["irreversible","delete"],"kind_floor":"irreversible","gate":"closed"},"#,
        r#"{"action":"refund","tool_class":"money","kind_choices":["money"],"gate":"asks"},"#,
        r#"{"action":"known","tool_class":"write","kind_choices":["write","irreversible","delete"],"kind_known":true,"gate":"none"}"#,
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
        r#"{"action":"list","title":"Look up payments","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind_known":true,"gate":"none"},"#,
        r#"{"action":"label","title":"Add a label","tool_class":"delete","kind_choices":["irreversible","delete"],"kind_floor":"irreversible","gate":"closed"},"#,
        r#"{"action":"details","title":"API details","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},"#,
        r#"{"action":"export","title":"Export a report","tool_class":"irreversible","kind_choices":["irreversible","delete"],"kind_unknown":true,"gate":"asks"},"#,
        r#"{"action":"refund","title":"Refund a payment","tool_class":"money","kind_choices":["money"],"gate":"asks"}"#,
    )));
    let l = lines(&w, &rows, &BTreeMap::new(), "Stripe")
        .unwrap()
        .unwrap();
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
    assert_eq!(lines(&w, &[], &BTreeMap::new(), "Stripe").unwrap(), None);
}

#[test]
fn every_kind_has_its_words_in_every_app_language() {
    for lang in crate::words::SHIPPED {
        let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
        for k in ToolKind::ALL {
            assert!(!name(&w, k).unwrap().is_empty(), "{lang}: {k:?}");
            for gate in Gate::ALL {
                for guard in [false, true] {
                    let line = w.line(rule_key(gate, k, guard)).unwrap();
                    assert!(!line.is_empty(), "{lang}: {k:?} {gate:?}");
                }
            }
        }
        // The keys an access gate, an opening for some values and a not-known why are drawn with.
        for key in [
            "access_asks",
            "access_closed",
            "access_every",
            "unknown_why_closed_write",
            "unknown_why_gate_missing",
            "unknown_why_hands_out",
        ] {
            assert!(
                !w.line(&format!("may_do.kind.{key}")).unwrap().is_empty(),
                "{lang}: {key}"
            );
        }
        let else_line = w
            .get("may_do.kind.access_else", &[("rule", "RULE")])
            .unwrap();
        assert!(else_line.contains("RULE"), "{lang}");
        let when = w
            .get(
                "may_do.kind.rule_when",
                &[("rule", "RULE"), ("when", "WHEN")],
            )
            .unwrap();
        assert!(when.contains("RULE") && when.contains("WHEN"), "{lang}");
        let rows = rows(&cards(concat!(
            r#"{"action":"x","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},"#,
            r#"{"action":"y","tool_class":"write","kind_choices":["write","irreversible","delete"],"kind_unknown":true,"gate":"asks"}"#,
        )));
        assert!(
            lines(&w, &rows, &BTreeMap::new(), "Stripe")
                .unwrap()
                .is_some(),
            "{lang}"
        );
        // Where no pick is signed here, it just asks each time, in every language: no phone
        // people have approves a re-ask yet.
        let on_phone = lines_on_phone(&w, &rows, "Stripe").unwrap().unwrap();
        let why = on_phone
            .groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.action == "x")
            .and_then(|r| r.why.clone())
            .unwrap();
        assert_eq!(
            why,
            w.line("may_do.kind.unknown_why_write").unwrap(),
            "{lang}"
        );
    }
}

#[test]
fn a_signed_kind_below_kiffs_floor_is_drawn_at_the_class() {
    let rows = rows(&cards(concat!(
        r#"{"action":"gmail_send","tool_class":"write","kind_choices":["write","irreversible","delete"],"kind_floor":"write","kind":"read","gate":"none"},"#,
        r#"{"action":"stripe_get_balance","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind":"read"}"#,
    )));
    // Below the floor: KIFF refuses it, so it's never drawn as a read.
    assert_eq!(rows[0].kind, ToolKind::Write);
    // At the floor: the person's lowered kind stands.
    assert_eq!(rows[1].kind, ToolKind::Read);
}

fn draft(body: &str) -> AgentDraft {
    AgentDraft::read(body.as_bytes()).expect("a draft")
}

const UNKNOWN_READ_FLOOR: &str = concat!(
    r#"{"id":"drf_1","agent_id":"a","status":"draft","version":"v2","cards":[{"id":"crd_1","grants":["#,
    r#"{"action":"details","title":"API details","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},"#,
    r#"{"action":"label","title":"Add a label","tool_class":"delete","kind_choices":["irreversible","delete"],"kind_floor":"irreversible","gate":"closed"},"#,
    r#"{"action":"export","title":"Export","tool_class":"irreversible","kind_choices":["irreversible","delete"],"kind_unknown":true,"gate":"asks"},"#,
    r#"{"action":"guess","title":"Balance","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read"}"#,
    r#"]}]}"#
);

#[test]
fn only_a_tool_kiff_doesnt_know_on_a_read_floor_may_be_said_to_only_read() {
    let d = draft(UNKNOWN_READ_FLOOR);
    let rows = rows(d.cards.as_deref().unwrap());
    let says: Vec<_> = rows
        .iter()
        .filter(|r| r.says_reads())
        .map(|r| r.action.as_str())
        .collect();
    assert_eq!(
        says,
        ["details"],
        "not a guess, nor an unknown off a read floor"
    );
    let none = BTreeMap::new();
    assert_eq!(
        say_reads(&rows, &none, "details"),
        Some(BTreeMap::from([("details".to_string(), ToolKind::Read)]))
    );
    for a in ["label", "export", "guess", "nothing"] {
        assert_eq!(say_reads(&rows, &none, a), None, "{a}");
    }
}

#[test]
fn a_picked_row_stays_under_its_class_and_says_the_person_said_it() {
    let w = en();
    let d = draft(UNKNOWN_READ_FLOOR);
    let rows = rows(d.cards.as_deref().unwrap());
    let row = |l: &KindLines, a: &str| {
        let g = l
            .groups
            .iter()
            .find(|g| g.rows.iter().any(|r| r.action == a))
            .unwrap();
        (
            g.kind,
            g.rows.iter().find(|r| r.action == a).unwrap().clone(),
        )
    };
    let l = lines(&w, &rows, &BTreeMap::new(), "Stripe")
        .unwrap()
        .unwrap();
    let (_, details) = row(&l, "details");
    assert!(!details.picked);
    assert_eq!(details.take_back, None);
    let (say, said) = details.say_reads.expect("offered");
    assert_eq!(say, "It only reads");
    assert!(said.starts_with("KIFF doesn't know API details. You're saying it only reads"));
    assert_eq!(row(&l, "export").1.say_reads, None);
    assert_eq!(row(&l, "label").1.say_reads, None);

    let picks = BTreeMap::from([("details".to_string(), ToolKind::Read)]);
    let l = lines(&w, &rows, &picks, "Stripe").unwrap().unwrap();
    let (kind, details) = row(&l, "details");
    assert_eq!(
        kind,
        ToolKind::Irreversible,
        "under its class, not moved to reads"
    );
    assert!(details.picked);
    assert_eq!(details.mark.as_deref(), Some("you said it only reads"));
    assert_eq!(details.why, None);
    assert_eq!(details.say_reads, None);
    assert_eq!(details.take_back.as_deref(), Some("Can't be undone"));
    // A pick on a row that doesn't offer it is never drawn as said.
    let odd = BTreeMap::from([("guess".to_string(), ToolKind::Read)]);
    let l = lines(&w, &rows, &odd, "Stripe").unwrap().unwrap();
    assert!(!row(&l, "guess").1.picked);
}

#[test]
fn a_confirm_carries_picks_only_with_a_preview_read_for_them() {
    let d = draft(UNKNOWN_READ_FLOOR);
    let picks = BTreeMap::from([("details".to_string(), ToolKind::Read)]);
    let preview = draft(
        &UNKNOWN_READ_FLOOR.replace(r#""id":"crd_1","#, r#""id":"crd_1","kinds_said":"ks_abc","#),
    );
    assert_eq!(to_confirm(&d, None, None), Ok(None), "no picks: as before");
    assert_eq!(to_confirm(&d, Some(&BTreeMap::new()), None), Ok(None));
    assert_eq!(to_confirm(&d, Some(&picks), None), Err(()), "never unshown");
    let other = BTreeMap::from([("details".to_string(), ToolKind::Delete)]);
    assert_eq!(
        to_confirm(&d, Some(&picks), Some(&(other, preview.clone()))),
        Err(()),
        "read for other picks"
    );
    let later = draft(&preview_json_at("v3"));
    assert_eq!(
        to_confirm(&d, Some(&picks), Some(&(picks.clone(), later))),
        Err(()),
        "read at another version"
    );
    assert_eq!(
        to_confirm(&d, Some(&picks), Some(&(picks.clone(), d.clone()))),
        Err(()),
        "no kinds_said"
    );
    assert_eq!(
        to_confirm(&d, Some(&picks), Some(&(picks.clone(), preview))),
        Ok(Some(Picked {
            kinds: BTreeMap::from([("details".to_string(), "read".to_string())]),
            said: BTreeMap::from([("crd_1".to_string(), "ks_abc".to_string())]),
        }))
    );
}

fn preview_json_at(version: &str) -> String {
    UNKNOWN_READ_FLOOR
        .replace(r#""version":"v2""#, &format!(r#""version":"{version}""#))
        .replace(r#""id":"crd_1","#, r#""id":"crd_1","kinds_said":"ks_abc","#)
}

#[test]
fn a_pick_is_held_to_the_signed_kind_not_the_class() {
    // Class write, signed irreversible, on a write floor: the row's kind is irreversible.
    let rows = rows(&cards(
        r#"{"action":"send","tool_class":"write","kind_choices":["write","irreversible","delete"],"kind_floor":"write","kind":"irreversible","gate":"none"}"#,
    ));
    assert_eq!(rows[0].kind, ToolKind::Irreversible);
    let none = BTreeMap::new();
    let lower = pick(&rows, &none, "send", ToolKind::Write).expect("offered");
    assert_eq!(
        lower.get("send"),
        Some(&ToolKind::Write),
        "a lowering, kept"
    );
    assert_eq!(
        lowered(&rows, &lower).len(),
        1,
        "and said before the fingerprint"
    );
    assert_eq!(lowered(&rows, &lower)[0].1, ToolKind::Write);
    let back = pick(&rows, &lower, "send", ToolKind::Irreversible).expect("offered");
    assert!(back.is_empty(), "the signed kind again takes the pick back");
    assert!(lowered(&rows, &back).is_empty());
}

#[test]
fn a_tool_kiff_doesnt_know_whose_class_is_a_read_is_never_offered_it_only_reads() {
    let w = en();
    let rows = rows(&cards(
        r#"{"action":"lookup","title":"Look up","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"}"#,
    ));
    assert_eq!(rows[0].sureness, Sureness::Unknown);
    assert!(!rows[0].says_reads(), "it reads already: nothing to say");
    assert_eq!(say_reads(&rows, &BTreeMap::new(), "lookup"), None);
    let l = lines(&w, &rows, &BTreeMap::new(), "Stripe")
        .unwrap()
        .unwrap();
    assert_eq!(l.groups[0].rows[0].say_reads, None);
    assert_eq!(l.groups[0].rows[0].mark.as_deref(), Some("not known"));
    // Nor told it could be: no "you can say so" for a choice no device shows.
    assert_eq!(
        l.groups[0].rows[0].why.as_deref(),
        Some("KIFF doesn't know what this tool does, so it asks you each time.")
    );
}

#[test]
fn where_no_pick_is_signed_no_row_offers_it_and_each_unknown_row_just_asks() {
    let w = en();
    let rows = rows(&cards(concat!(
        r#"{"action":"balance","title":"Read the balance","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},"#,
        r#"{"action":"lookup","title":"Look up","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},"#,
        r#"{"action":"update","title":"Update","tool_class":"write","kind_choices":["write","irreversible","delete"],"kind_floor":"write","kind_unknown":true,"gate":"asks"}"#,
    )));
    let row = |l: &KindLines, a: &str| {
        l.groups
            .iter()
            .flat_map(|g| &g.rows)
            .find(|r| r.action == a)
            .unwrap()
            .clone()
    };
    // Here (a draft's Card, which this computer confirms): offered, and told so.
    let here = lines(&w, &rows, &BTreeMap::new(), "Stripe")
        .unwrap()
        .unwrap();
    assert!(row(&here, "balance").say_reads.is_some());
    assert_eq!(
        row(&here, "balance").why.as_deref(),
        Some("KIFF doesn't know what this tool does, so it asks you each time. Stripe marks it as read-only: if it only reads, you can say so.")
    );
    // On the phone (Setup's read Card on a re-ask): never offered, and a pick passed in is ignored.
    let phone = lines_on_phone(&w, &rows, "Stripe").unwrap().unwrap();
    let balance = row(&phone, "balance");
    assert_eq!(balance.say_reads, None);
    assert!(!balance.picked);
    assert_eq!(balance.take_back, None);
    assert_eq!(balance.mark.as_deref(), Some("not known"));
    // Never sent to a phone: no phone people have approves a re-ask yet.
    assert_eq!(
        balance.why.as_deref(),
        Some("KIFF doesn't know what this tool does, so it asks you each time.")
    );
    for a in ["lookup", "update"] {
        assert_eq!(row(&phone, a).say_reads, None, "{a}");
        assert_eq!(
            row(&phone, a).why.as_deref(),
            Some("KIFF doesn't know what this tool does, so it asks you each time."),
            "{a}: no device offers it"
        );
    }
    assert_eq!(phone.groups.len(), here.groups.len());
    assert_eq!(phone.unknown_count, here.unknown_count);
}

// The phone line isn't drawn while no phone people have approves a re-ask, and comes back once
// both phones' builds that do are in their hands: its words stay right in every language. When it
// comes back, test it again through `lines_on_phone` (the app's name passed in, isolated right to
// left), not only through the words.
#[test]
fn a_two_word_vendor_shows_once_and_whole_in_the_phone_line_of_every_language() {
    let vendor = "Microsoft 365";
    for lang in crate::words::SHIPPED {
        let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
        let why = w
            .get("may_do.kind.unknown_why_phone", &[("app", vendor)])
            .unwrap();
        assert_eq!(why.matches(vendor).count(), 1, "{lang}: {why}");
        assert!(!why.contains('{') && !why.contains('}'), "{lang}: {why}");
        assert!(why.contains("iPad"), "{lang}: {why}");
        if crate::locale::right_to_left(lang) {
            // Right to left, the whole name sits in one isolate, so "365" stays after "Microsoft".
            assert!(
                why.contains("\u{2068}Microsoft 365\u{2069}"),
                "{lang}: {why:?}"
            );
        } else {
            assert!(!why.contains(['\u{2068}', '\u{2069}']), "{lang}: {why:?}");
        }
        if *lang == *"he" {
            // Hebrew's direction mark stays in front of the name.
            assert!(
                why.contains("\u{200f}\u{2068}Microsoft 365"),
                "{lang}: {why:?}"
            );
        }
    }
}

// Real example (cases batch 48), the same in every app: a refunds desk's draft for Stripe. KIFF doesn't know the balance read
// (on a read floor, class irreversible), knows the charge list as a read, doesn't know a lookup whose class is a read, doesn't
// know a customer update on a write floor, and a refund is money.
const REFUNDS_DESK: &str = concat!(
    r#"{"id":"drf_refunds","agent_id":"agt_desk","status":"draft","version":"v7","cards":[{"id":"crd_refunds","lines":["Refunds a charge: asks you first"],"grants":["#,
    r#"{"action":"stripe_get_balance","title":"Read the balance","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"},"#,
    r#"{"action":"stripe_list_charges","title":"List charges","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind_floor":"read","gate":"none"},"#,
    r#"{"action":"stripe_create_refund","title":"Refund a charge","tool_class":"money","kind_choices":["money"],"gate":"asks"},"#,
    r#"{"action":"stripe_update_customer","title":"Update a customer","tool_class":"write","kind_choices":["write","irreversible","delete"],"kind_floor":"write","kind_unknown":true,"gate":"asks"},"#,
    r#"{"action":"stripe_lookup","title":"Look up a payment","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"none"}"#,
    r#"]}]}"#
);

#[test]
fn a_refunds_desk_draft_offers_it_only_reads_on_the_balance_alone_and_signs_it_with_kiffs_preview()
{
    let w = en();
    let d = draft(REFUNDS_DESK);
    let rows = rows(d.cards.as_deref().unwrap());
    let l = lines(&w, &rows, &BTreeMap::new(), "Stripe")
        .unwrap()
        .unwrap();
    let groups: Vec<(ToolKind, Vec<&str>)> = l
        .groups
        .iter()
        .map(|g| (g.kind, g.rows.iter().map(|r| r.action.as_str()).collect()))
        .collect();
    assert_eq!(
        groups,
        [
            (ToolKind::Read, vec!["stripe_list_charges", "stripe_lookup"]),
            (ToolKind::Write, vec!["stripe_update_customer"]),
            (ToolKind::Irreversible, vec!["stripe_get_balance"]),
            (ToolKind::Money, vec!["stripe_create_refund"]),
        ]
    );
    let offered: Vec<&str> = l
        .groups
        .iter()
        .flat_map(|g| g.rows.iter())
        .filter(|r| r.say_reads.is_some())
        .map(|r| r.action.as_str())
        .collect();
    assert_eq!(
        offered,
        ["stripe_get_balance"],
        "only the unknown above a read floor's class"
    );
    for a in [
        "stripe_list_charges",
        "stripe_create_refund",
        "stripe_update_customer",
        "stripe_lookup",
    ] {
        assert_eq!(say_reads(&rows, &BTreeMap::new(), a), None, "{a}");
    }
    let picks = say_reads(&rows, &BTreeMap::new(), "stripe_get_balance").expect("offered");
    // KIFF's preview for the pick, and the confirm it signs.
    assert_eq!(
        crate::drafts::draft_picked_read("drf_refunds", &picks).map(|u| u.path().to_string()),
        Some("/v1/me/agent-drafts/drf_refunds?kind=stripe_get_balance%3Aread".to_string())
    );
    let preview = draft(&REFUNDS_DESK.replace(
        r#""id":"crd_refunds","#,
        r#""id":"crd_refunds","kinds_said":"ks_r7","#,
    ));
    let picked =
        to_confirm(&d, Some(&picks), Some(&(picks.clone(), preview))).expect("held to the preview");
    let act = crate::signed::Act::confirm_draft(&d, false)
        .unwrap()
        .with_kinds(picked);
    assert_eq!(
        act.request(),
        Some((
            "POST",
            "/v1/me/agent-drafts/drf_refunds/confirm".to_string(),
            br#"{"kinds":{"stripe_get_balance":"read"},"kinds_said":{"crd_refunds":"ks_r7"},"version":"v7"}"#.to_vec()
        ))
    );
}

/// The shared vector (tafs `vectors/card-gate.json`, one case for each combination KIFF's gate
/// can take at kiff/cloud `card_gate.go`), the same on every app: each grant's row draws the rule
/// KIFF serves, inside `rule_when` with KIFF's own words when it holds only for some values, the
/// access lines under it in order, and the not-known why.
#[test]
fn every_case_of_the_shared_gate_vector_draws_as_it_says() {
    let path = format!(
        "{}/../../shared/vectors/card-gate.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let doc: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).expect("the vector at the pin")).unwrap();
    let cases = doc["cases"].as_array().unwrap();
    assert!(cases.len() >= 30, "the vector holds every case");
    let w = en();
    let word = |key: &str, rule: Option<&str>| -> String {
        if key == "may_do.kind.access_else" {
            let r = w.line(rule.unwrap()).unwrap();
            w.get(key, &[("rule", r.as_str())]).unwrap()
        } else {
            w.get(key, &[("app", "Stripe")]).unwrap()
        }
    };
    for c in cases {
        let name = c["name"].as_str().unwrap();
        let mut grant = c["grant"].as_object().unwrap().clone();
        grant.insert("action".into(), "t".into());
        let rows = rows(&cards(
            &serde_json::Value::Object(grant.clone()).to_string(),
        ));
        assert_eq!(rows.len(), 1, "{name}");
        let row = &rows[0];
        let rule_line = word(c["rule"].as_str().unwrap(), None);
        let expected = if c["rule_when"].as_bool().unwrap() {
            w.get(
                "may_do.kind.rule_when",
                &[
                    ("rule", rule_line.as_str()),
                    ("when", grant["gate_when"].as_str().unwrap()),
                ],
            )
            .unwrap()
        } else {
            rule_line
        };
        assert_eq!(rule(&w, row).unwrap(), expected, "{name}: rule");
        let want: Vec<String> = c["lines"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| word(l["key"].as_str().unwrap(), l["rule"].as_str()))
            .collect();
        assert_eq!(access_lines(&w, row).unwrap(), want, "{name}: lines");
        // The why as the section draws it, under the row's not-known mark; none for a row with
        // no such mark.
        let why = c["why"].as_str().map(|k| word(k, None));
        let drawn = lines(&w, &rows, &BTreeMap::new(), "Stripe")
            .unwrap()
            .unwrap();
        let group = &drawn.groups[0];
        assert_eq!(group.lines, want, "{name}: the section's lines");
        let line = &group.rows[0];
        let unknown = w.line("may_do.kind.unknown").unwrap();
        let drawn_why = if line.mark.as_deref() == Some(unknown.as_str()) {
            line.why.clone()
        } else {
            None
        };
        assert_eq!(drawn_why, why, "{name}: why");
        // The row's own mark and the "It only reads" offer, where the case names them.
        let said = w.line("may_do.kind.you_said_reads").unwrap();
        if let Some(mark) = c.get("mark") {
            let want = mark.as_str().map(|k| w.line(k).unwrap());
            let own = line.mark.clone().filter(|m| *m == said);
            assert_eq!(own, want, "{name}: mark");
        }
        if let Some(group) = c.get("group") {
            let want = w.line(group.as_str().unwrap()).unwrap();
            let name = &group_name(&drawn.groups[0].heading);
            assert_eq!(name, &want, "{}: group", c["name"]);
        }
        if let Some(offers) = c.get("offers_read") {
            assert_eq!(
                line.say_reads.is_some(),
                offers.as_bool().unwrap(),
                "{name}: offers_read"
            );
        }
    }
}

/// A tool KIFF doesn't know that the person already signed as only reading: KIFF serves
/// `gate_from: person_read` beside its limits gate, and the row says "you said it only reads",
/// never "not known" or "asks you each time", with nothing to pick or take back, on a re-ask's
/// card too. Never worked out from `kind` and `kind_from`: with no mark, or a mark beside any
/// other gate, the row is drawn as before.
#[test]
fn a_read_the_person_signed_says_so_only_where_kiff_serves_it() {
    let w = en();
    const SIGNED: &str = r#"{"action":"x","title":"Look up orders","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind":"read","kind_from":"person","kind_floor":"read","kind_unknown":true,"gate":"limits","gate_from":"person_read"}"#;
    let said = rows(&cards(SIGNED)).remove(0);
    assert!(said.said_reads);
    let you_said = w.line("may_do.kind.you_said_reads").unwrap();
    // Under its class, never under Reads: KIFF classes the tool, and the mark names the
    // person's word.
    let heading = format!(
        "{} · {}",
        w.line("may_do.kind.irreversible").unwrap(),
        w.line("may_do.kind.opened_limits").unwrap()
    );
    for drawn in [
        lines(&w, std::slice::from_ref(&said), &BTreeMap::new(), "Stripe"),
        lines_on_phone(&w, std::slice::from_ref(&said), "Stripe"),
    ] {
        let drawn = drawn.unwrap().unwrap();
        assert_eq!(drawn.groups.len(), 1);
        assert_eq!(drawn.groups[0].heading, heading);
        let row = &drawn.groups[0].rows[0];
        assert_eq!(row.mark.as_deref(), Some(you_said.as_str()));
        assert_eq!(row.why, None);
        assert_eq!(row.say_reads, None);
        assert_eq!(row.take_back, None);
        assert!(!row.picked);
    }
    // No mark served: the same grant is drawn as KIFF's other fields say, never worked out from
    // kind_from.
    for g in [
        SIGNED.replace(r#","gate_from":"person_read""#, ""),
        SIGNED.replace("person_read", "someone_else"),
        SIGNED.replace(r#""gate":"limits""#, r#""gate":"asks""#),
        SIGNED.replace(
            r#""gate":"limits""#,
            r#""gate":"asks","gate_why":"access","gate_else":"limits""#,
        ),
    ] {
        let row = rows(&cards(&g)).remove(0);
        assert!(!row.said_reads, "{g}");
        let drawn = lines(&w, &[row], &BTreeMap::new(), "Stripe")
            .unwrap()
            .unwrap();
        assert_ne!(
            drawn.groups[0].rows[0].mark.as_deref(),
            Some(you_said.as_str()),
            "{g}"
        );
        // Unmarked, a signed read stays under Reads.
        assert_eq!(
            group_name(&drawn.groups[0].heading),
            w.line("may_do.kind.read").unwrap(),
            "{g}"
        );
    }
    // Signed a read but not marked (KIFF can't say yet whether a call hands out access, or some
    // calls do): it reads already, so "It only reads" isn't offered again, and its why never says
    // the person can say so.
    for (g, why) in [
        (
            SIGNED.replace(
                r#""gate":"limits","gate_from":"person_read""#,
                r#""gate":"unknown""#,
            ),
            "may_do.kind.unknown_why_hands_out",
        ),
        (
            SIGNED.replace(
                r#""gate":"limits","gate_from":"person_read""#,
                r#""gate":"asks","gate_why":"access","gate_else":"limits""#,
            ),
            "",
        ),
    ] {
        let row = rows(&cards(&g)).remove(0);
        assert!(!row.says_reads(), "{g}");
        let drawn = lines(&w, &[row], &BTreeMap::new(), "Stripe")
            .unwrap()
            .unwrap();
        let line = &drawn.groups[0].rows[0];
        assert_eq!(line.say_reads, None, "{g}");
        assert_eq!(
            line.why,
            // Its ordinary calls run within the Card's limits, so nothing says that it asks each time.
            (!why.is_empty()).then(|| w.get(why, &[("app", "Stripe")]).unwrap()),
            "{g}"
        );
    }
}

/// Past the vector: a gate this computer can't read never says "asks" for the access calls; a
/// gate_why it doesn't read is not known; the guard limit splits no heading where it changes no
/// line; and one kind with two served rules is two headings.
#[test]
fn a_gate_this_computer_cant_read_is_never_drawn_softer() {
    let w = en();
    let one = |g: &str| rows(&cards(g)).remove(0);
    let unknown_access = one(
        r#"{"action":"x","tool_class":"irreversible","kind_choices":["irreversible","delete"],"gate":"unknown","gate_why":"access","gate_else":"limits"}"#,
    );
    let limits = w.line("may_do.kind.opened_limits").unwrap();
    assert_eq!(
        access_lines(&w, &unknown_access).unwrap(),
        [
            w.get("may_do.kind.access_else", &[("rule", limits.as_str())])
                .unwrap()
        ]
    );
    let future = one(
        r#"{"action":"x","tool_class":"irreversible","kind_choices":["irreversible","delete"],"gate":"denied","gate_why":"access"}"#,
    );
    assert!(access_lines(&w, &future).unwrap().is_empty());
    assert_eq!(
        rule(&w, &future).unwrap(),
        w.line("may_do.kind.unknown").unwrap()
    );
    let other_why = one(
        r#"{"action":"x","tool_class":"irreversible","kind_choices":["irreversible","delete"],"gate":"asks","gate_why":"money","gate_else":"open"}"#,
    );
    assert_eq!(other_why.gate, Gate::Missing);
    let two = rows(&cards(concat!(
        r#"{"action":"a","tool_class":"irreversible","kind_choices":["irreversible","delete"],"gate":"asks"},"#,
        r#"{"action":"b","tool_class":"irreversible","kind_choices":["irreversible","delete"],"gate":"asks","gate_limit":"guard"}"#,
    )));
    let drawn = lines(&w, &two, &BTreeMap::new(), "Stripe")
        .unwrap()
        .unwrap();
    assert_eq!(drawn.groups.len(), 1);
    let money = rows(&cards(concat!(
        r#"{"action":"refund","tool_class":"money","kind_choices":["money"],"gate":"asks"},"#,
        r#"{"action":"payouts","tool_class":"money","kind_choices":["money"],"gate":"closed"},"#,
        r#"{"action":"test_refund","tool_class":"money","kind_choices":["money"],"gate":"asks","gate_when":"only when livemode is false"}"#,
    )));
    let drawn = lines(&w, &money, &BTreeMap::new(), "Stripe")
        .unwrap()
        .unwrap();
    let heads: Vec<_> = drawn
        .groups
        .iter()
        .map(|g| g.rows[0].action.as_str())
        .collect();
    assert_eq!(heads, ["refund", "test_refund", "payouts"]);
    assert!(drawn.groups[1]
        .heading
        .contains("only when livemode is false"));
    // `none` on a stricter kind: the heading reads not known, and so does the row.
    let stricter = rows(&cards(
        r#"{"action":"x","tool_class":"irreversible","kind_choices":["irreversible","delete"],"kind":"read","kind_floor":"irreversible","gate":"none"}"#,
    ));
    let drawn = lines(&w, &stricter, &BTreeMap::new(), "Stripe")
        .unwrap()
        .unwrap();
    assert!(drawn.groups[0]
        .heading
        .ends_with(&w.line("may_do.kind.unknown").unwrap()));
    assert_eq!(
        drawn.groups[0].rows[0].mark.as_deref(),
        Some(w.line("may_do.kind.unknown").unwrap().as_str())
    );
    // A reviewed tool KIFF served no gate for is not known, never its kind's softer line.
    let bare = rows(&cards(
        r#"{"action":"x","tool_class":"irreversible","kind_choices":["irreversible","delete"],"kind_known":true}"#,
    ));
    let drawn = lines(&w, &bare, &BTreeMap::new(), "Stripe")
        .unwrap()
        .unwrap();
    let r = &drawn.groups[0].rows[0];
    assert_eq!(
        r.mark.as_deref(),
        Some(w.line("may_do.kind.unknown").unwrap().as_str())
    );
    assert_eq!(
        r.why,
        Some(w.line("may_do.kind.unknown_why_gate_missing").unwrap())
    );
}

/// This computer keeps no copy of KIFF's rule: nothing here works out a gate from a grant's
/// openings or the Card's counts.
#[test]
fn no_gate_is_worked_out_on_this_computer() {
    let src = include_str!("../tool_kinds.rs");
    assert!(!src.contains(".opens"));
    assert!(!src.contains("aggregates"));
    assert!(src.contains("Gate::of(g.gate.as_deref())"));
}

/// A heading's kind: the words before its " · ".
fn group_name(heading: &str) -> String {
    heading.split(" · ").next().unwrap_or_default().to_string()
}

/// Attack: the list by kind goes under Details with a tool in it that KIFF doesn't know, so its person signs without having met
/// the one place where they say what it does.
#[test]
fn the_list_stays_on_the_card_unless_kiff_knows_every_tool() {
    let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
    let card = |second: &str| {
        let d = AgentDraft::read(
            format!(
                r#"{{"id":"d1","agent_id":"a","status":"draft","version":"1","label":"A","cards":[{{"id":"c1","lines":["Reads"],"grants":[
                {{"action":"x_read","title":"Read","tool_class":"read","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_known":true,"gate":"none"}},{second}]}}]}}"#
            )
            .as_bytes(),
        )
        .unwrap();
        lines(
            &w,
            &rows(d.cards.as_deref().unwrap()),
            &BTreeMap::new(),
            "X",
        )
        .unwrap()
        .unwrap()
    };
    let known = r#"{"action":"x_look","title":"Look","tool_class":"read","kind_choices":["read"],"kind_floor":"read","kind_known":true,"gate":"none"}"#;
    let no_gate = r#"{"action":"x_look","title":"Look","tool_class":"read","kind_choices":["read"],"kind_floor":"read","kind_known":true}"#;
    let unknown = r#"{"action":"x_do","title":"Do","tool_class":"irreversible","kind_choices":["read","irreversible","delete"],"kind_floor":"read","kind_unknown":true,"gate":"asks"}"#;
    let guessed = r#"{"action":"x_get","title":"Get","tool_class":"write","kind_choices":["read","write"],"kind_floor":"read"}"#;
    assert!(card(known).all_known());
    assert!(
        !card(no_gate).all_known(),
        "what KIFF does with it isn't said"
    );
    assert!(!card(unknown).all_known());
    assert!(!card(guessed).all_known());
    let mut refused = card(known);
    refused.refused = Some("The Card changed.".into());
    assert!(
        !refused.all_known(),
        "why their word was dropped stays in sight"
    );
}
