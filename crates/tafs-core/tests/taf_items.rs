//! A taf's items on Linux, against tafs cloud's own contract (`contracts/taf-item.json`) and its
//! one fixture set (`contracts/items-fixtures.json`, written by tafs cloud from a fixed seed): every
//! served item reads and makes a generic card; the same item with its kind and look renamed makes
//! the same card; a newer tafs cloud's item falls back; and no source reads an item's kind or look
//! to choose a drawing.

use serde_json::{json, Value};
use tafs_core::taf_items::{self, Link, Preview, ICONS, KNOWN_ACTIONS, TONES};

fn shared(path: &str) -> Value {
    let full = format!("{}/../../shared/{path}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_slice(&std::fs::read(&full).unwrap_or_else(|e| panic!("{full}: {e}"))).unwrap()
}

/// Every item tafs cloud served in the fixtures, with its name and what it expects: the scenarios,
/// the generated and hostile calls that were kept, the newer tafs cloud's items, and the
/// right-to-left viewer's.
fn served() -> Vec<(String, Value, String)> {
    let f = shared("contracts/items-fixtures.json");
    let mut all = vec![];
    for group in ["scenarios", "generated", "hostile", "served_only"] {
        for x in f[group].as_array().into_iter().flatten() {
            if x["served"].is_object() {
                all.push((
                    format!("{group}: {}", x["name"]),
                    x["served"].clone(),
                    x["expect"].as_str().unwrap_or("served").to_string(),
                ));
            }
        }
    }
    for viewer in f["right_to_left"].as_array().into_iter().flatten() {
        for x in viewer["items"].as_array().into_iter().flatten() {
            if x["served"].is_object() {
                all.push((
                    format!("right_to_left: {}", x["name"]),
                    x["served"].clone(),
                    "served".into(),
                ));
            }
        }
    }
    all
}

fn item(served: &Value) -> taf_items::Item {
    taf_items::read(served).expect("didn't read")
}

fn displays(served: &Value) -> Vec<String> {
    served["facts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| f["display"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn every_served_fixture_reads_and_makes_a_card_with_an_icon_and_a_tone_the_contract_names() {
    let all = served();
    assert!(
        all.len() >= 15,
        "the fixture set: {} served items",
        all.len()
    );
    for (name, served, _) in all {
        let card = taf_items::card(&item(&served));
        assert!(
            ICONS.contains(&card.icon.as_str()),
            "{name}: icon {}",
            card.icon
        );
        assert!(
            TONES.contains(&card.tone.as_str()),
            "{name}: tone {}",
            card.tone
        );
        assert!(
            !card.title.text.is_empty() && !card.source.is_empty(),
            "{name}: a title and a source line"
        );
    }
}

#[test]
fn each_scenario_draws_every_part_it_serves() {
    let count = |v: &Value| v.as_array().map_or(0, Vec::len);
    for (name, served, _) in served()
        .into_iter()
        .filter(|s| s.0.starts_with("scenarios"))
    {
        let card = taf_items::card(&item(&served));
        assert_eq!(
            served["headline"].is_null(),
            card.headline.is_none(),
            "{name}"
        );
        assert_eq!(count(&served["facts"]), card.facts.len(), "{name}");
        assert_eq!(count(&served["steps"]), card.steps.len(), "{name}");
        assert_eq!(count(&served["links"]), card.links.len(), "{name}");
        assert_eq!(
            served["preview"].is_null(),
            card.preview.is_none(),
            "{name}: preview"
        );
        // Every display is the one tafs cloud served, character for character.
        let drawn: Vec<String> = card.facts.iter().map(|f| f.display.clone()).collect();
        assert_eq!(displays(&served), drawn, "{name}");
    }
}

#[test]
fn the_same_item_with_its_kind_and_look_renamed_makes_the_same_card() {
    for (i, (name, served, _)) in served().into_iter().enumerate() {
        let mut renamed = served.clone();
        renamed["kind"] = json!(format!("k{i}x7q2"));
        if !served["look"].is_null() {
            renamed["look"] = json!(format!("l{i}x7q2"));
        }
        assert_eq!(
            taf_items::card(&item(&renamed)),
            taf_items::card(&item(&served)),
            "{name}"
        );
        // A look set on every item, of any length, or taken off every one, changes nothing: a read
        // keyed on whether a look is there would show here, not only in the source scan.
        let card = taf_items::card(&item(&served));
        for look in [json!("x"), json!(format!("look-{i}-{}", "z".repeat(40)))] {
            let mut with = served.clone();
            with["look"] = look;
            assert_eq!(taf_items::card(&item(&with)), card, "{name}: with a look");
        }
        let mut without = served.clone();
        without.as_object_mut().unwrap().remove("look");
        assert_eq!(
            taf_items::card(&item(&without)),
            card,
            "{name}: with no look"
        );
    }
}

#[test]
fn a_newer_tafs_clouds_item_draws_as_the_generic_cards_fallback() {
    let newer: Vec<_> = served().into_iter().filter(|s| s.2 == "generic").collect();
    assert!(!newer.is_empty());
    for (name, served, _) in newer {
        let it = item(&served);
        let card = taf_items::card(&it);
        if !ICONS.contains(&it.icon.as_str()) {
            assert_eq!(card.icon, "item", "{name}");
        }
        if !TONES.contains(&it.state.tone.as_str()) {
            assert_eq!(card.tone, "neutral", "{name}");
        }
    }
}

#[test]
fn the_icons_and_tones_linux_knows_are_exactly_the_contracts_lists() {
    let c = shared("contracts/taf-item.json");
    let sorted = |v: &Value| {
        let mut l: Vec<String> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i.as_str().unwrap().to_string())
            .collect();
        l.sort();
        l
    };
    let mine = |l: &[&str]| {
        let mut l: Vec<String> = l.iter().map(|s| s.to_string()).collect();
        l.sort();
        l
    };
    assert_eq!(sorted(&c["icons"]), mine(&ICONS));
    assert_eq!(sorted(&c["tones"]), mine(&TONES));
}

#[test]
fn an_action_id_this_app_doesnt_know_draws_no_button() {
    for (name, served, _) in served() {
        assert!(
            taf_items::card(&item(&served))
                .actions
                .iter()
                .all(|a| KNOWN_ACTIONS.contains(&a.id.as_str())),
            "{name}"
        );
    }
    let mut with = served()[0].1.clone();
    with["actions"] = json!([{"id": "refund_everything", "label": "Refund everything"}]);
    assert_eq!(item(&with).actions.len(), 1);
    assert!(taf_items::card(&item(&with)).actions.is_empty());
}

#[test]
fn a_value_the_taf_quoted_stays_marked_as_quoted() {
    let quoted: Vec<_> = served()
        .iter()
        .flat_map(|s| item(&s.1).facts)
        .filter(|f| f.by.as_deref() == Some("them"))
        .collect();
    assert!(!quoted.is_empty());
    assert!(quoted.iter().all(|f| f.quoted()));
}

/// Someone else's words the taf quoted stay marked wherever the card draws them: the title, the
/// note, a step and a text preview, as served.
#[test]
fn words_the_taf_quoted_stay_marked_in_every_part_the_card_draws() {
    let by = |v: &Value| v["by"].as_str() == Some("them");
    let mut titles = 0;
    for (name, served, _) in served() {
        let card = taf_items::card(&item(&served));
        assert_eq!(card.title.quoted(), by(&served["title"]), "{name}: title");
        titles += usize::from(card.title.quoted());
        if let Some(note) = &card.note {
            assert_eq!(note.quoted(), by(&served["state"]["note"]), "{name}: note");
        }
        for (s, step) in served["steps"]
            .as_array()
            .into_iter()
            .flatten()
            .zip(&card.steps)
        {
            assert_eq!(step.by == "them", by(s), "{name}: step");
        }
        if let Some(Preview::Text(t)) = &card.preview {
            assert_eq!(t.quoted(), by(&served["preview"]), "{name}: preview");
        }
    }
    assert!(titles > 0, "a scenario whose title the taf quoted");
}

#[test]
fn a_right_to_left_viewers_displays_keep_their_marks_as_served() {
    let mut checked = 0;
    for viewer in shared("contracts/items-fixtures.json")["right_to_left"]
        .as_array()
        .unwrap()
    {
        for x in viewer["items"].as_array().unwrap() {
            let served = &x["served"];
            let it = item(served);
            let want = displays(served);
            let got: Vec<String> = it.facts.iter().map(|f| f.display.clone()).collect();
            assert_eq!(want, got);
            if let Some(h) = served["headline"]["display"].as_str() {
                assert_eq!(h, it.headline.unwrap().display);
            }
            checked += want.len();
        }
    }
    assert!(checked > 0, "the right-to-left fixtures' displays");
}

#[test]
fn a_preview_of_a_type_this_app_doesnt_know_is_drawn_as_nothing_and_the_item_still_reads() {
    let mut served = served()[0].1.clone();
    served["preview"] = json!({"type": "hologram", "src": "x"});
    let it = item(&served);
    assert_eq!(it.preview, Some(Preview::Unknown));
    assert_eq!(taf_items::card(&it).preview, None);
}

#[test]
fn a_link_opens_only_over_https_to_the_host_the_item_names() {
    let link = |url: &str| Link {
        text: "Open".into(),
        host: "admin.shopify.com".into(),
        url: url.into(),
    };
    assert!(taf_items::opens(&link(
        "https://admin.shopify.com/store/x/orders/1"
    )));
    // The host is compared as a host, whatever its case on either side.
    assert!(taf_items::opens(&Link {
        text: "Open".into(),
        host: "Booking.example.com".into(),
        url: "https://booking.example.com/x".into(),
    }));
    assert!(taf_items::opens(&link("https://ADMIN.Shopify.com/x")));
    for refused in [
        "http://admin.shopify.com/store",
        "https://evil.example/admin.shopify.com",
        "https://user@admin.shopify.com/",
        "https://admin.shopify.com:8443/",
        "not a url",
    ] {
        assert!(!taf_items::opens(&link(refused)), "{refused}");
    }
    for (name, served, _) in served() {
        for l in item(&served).links {
            assert!(taf_items::opens(&l), "{name}: {}", l.url);
        }
    }
    // What opens is the address as it was checked: a served string that another reader could
    // take for another host either doesn't open or opens as admin.shopify.com's own address.
    for odd in [
        "https://admin.shopify.com\\@evil.example/",
        "https://admin.shopify.com\\evil.example/",
        "https:admin.shopify.com/x",
        " https://admin.shopify.com/x",
        "https://admin.shopify.com\t/x",
    ] {
        if let Some(u) = taf_items::opened(&link(odd)) {
            let opened = u.as_str();
            assert!(
                opened.starts_with("https://admin.shopify.com/")
                    && !opened.contains(['\\', '\t', ' ']),
                "{odd:?} opens {opened:?}"
            );
            assert_eq!(
                url::Url::parse(opened).unwrap().host_str(),
                Some("admin.shopify.com")
            );
        }
    }
}

#[test]
fn items_are_read_by_the_tafs_id_a_page_at_a_time_and_a_404_is_no_items() {
    assert_eq!(taf_items::path("taf 1", None), "/v1/tafs/taf%201/items");
    assert_eq!(
        taf_items::path("taf_2", Some("trip:x")),
        "/v1/tafs/taf_2/items?cursor=trip%3Ax"
    );
    let one = json!({"items": [served()[0].1.clone()], "next": "trip:x"});
    let page = taf_items::answer(200, one.to_string().as_bytes()).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next.as_deref(), Some("trip:x"));
    assert_eq!(taf_items::answer(404, b"{}"), Some(Default::default()));
    assert_eq!(taf_items::answer(503, b"{}"), None);
    assert_eq!(taf_items::answer(200, b"not json"), None);
}

#[test]
fn more_leaves_out_an_item_already_drawn() {
    let all = served();
    let first =
        taf_items::page(&json!({"items": [all[0].1.clone(), all[1].1.clone()], "next": "x"}));
    let mut changed = all[0].1.clone();
    changed["title"]["text"] = json!("changed since");
    let second = taf_items::page(&json!({"items": [changed, all[2].1.clone()]}));
    let drawn = taf_items::after(&first.items, &second);
    let ids: Vec<&str> = drawn.iter().map(|i| i.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            first.items[0].id.as_str(),
            first.items[1].id.as_str(),
            second.items[1].id.as_str()
        ]
    );
    assert_eq!(
        drawn[0], first.items[0],
        "the drawn one stays as it was drawn"
    );
    assert_eq!(taf_items::after(&[], &first), first.items);
}

#[test]
fn an_item_missing_what_every_card_needs_is_left_out_never_the_page() {
    let good = served()[0].1.clone();
    let mut no_title = good.clone();
    no_title.as_object_mut().unwrap().remove("title");
    let page = taf_items::page(&json!({"items": [good, no_title, "not an item"]}));
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.next, None);
}

/// No source reads an item's kind or look: the card is drawn from what was served, the same for
/// every kind. Only the items' own files are read; a door's or a run's kind elsewhere is another
/// thing. Comments are not a read.
#[test]
fn no_source_reads_an_items_kind_or_look() {
    let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
    let mut found = vec![];
    for file in [
        "crates/tafs-core/src/taf_items.rs",
        "crates/tafs-app/src/items_panel.rs",
    ] {
        let source = std::fs::read_to_string(format!("{root}/{file}"))
            .unwrap_or_else(|e| panic!("{file}: {e}"));
        for (n, line) in source.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            for word in [".kind", ".look"] {
                let reads = code.match_indices(word).any(|(at, _)| {
                    !code[at + word.len()..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_alphanumeric() || c == '_')
                });
                if reads {
                    found.push(format!("{file}:{}", n + 1));
                }
            }
        }
    }
    assert!(found.is_empty(), "{found:?}");
}

/// tafs cloud's products example (`contracts/items-products.json`), as served.
fn products_served() -> Value {
    shared("contracts/items-products.json")["served"].clone()
}

fn products_of(served: &Value) -> (taf_items::Said, Vec<taf_items::Product>) {
    match taf_items::card(&item(served)).preview {
        Some(Preview::Products { how, items }) => (how, items),
        other => panic!("not drawn as products: {other:?}"),
    }
}

/// The words a viewer reads, from the English catalog at the pin.
fn english(key: &str, values: &[(&str, &str)]) -> Option<String> {
    let mut line = shared("app/strings/en/commerce.json")[key]
        .as_str()?
        .to_string();
    for (k, v) in values {
        line = line.replace(&format!("{{{k}}}"), v);
    }
    Some(line)
}

#[test]
fn tafs_clouds_products_draw_as_cards_in_rank_order_with_the_shops_words_and_no_buy_button() {
    let served = products_served();
    let (how, items) = products_of(&served);
    assert_eq!(how.text, served["preview"]["how"]["text"].as_str().unwrap());
    assert_eq!(how.by, "tafs");
    let picks: Vec<&Value> = served["preview"]["items"]
        .as_array()
        .unwrap()
        .iter()
        .collect();
    assert_eq!(items.len(), picks.len());
    let ranks: Vec<Option<u8>> = items.iter().map(|p| p.rank).collect();
    let mut sorted = ranks.clone();
    sorted.sort();
    assert_eq!(ranks, sorted, "picks by rank");
    for p in &items {
        let s = picks
            .iter()
            .find(|x| x["product"] == p.id.as_str())
            .unwrap();
        assert_eq!(p.title.text, s["title"]["text"].as_str().unwrap());
        assert!(p.title.quoted(), "a product's title is the shop's words");
        assert_eq!(
            p.price,
            s["price"]["display"].as_str().unwrap(),
            "the display as served"
        );
        assert_eq!(p.shop, s["shop_domain"].as_str().unwrap());
        assert_eq!(p.from, s["price"]["from"] == json!(true));
        assert_eq!(p.was.as_deref(), s["was"]["display"].as_str());
        let thumb = p.thumb.as_ref().expect("every example has its picture");
        assert_eq!(thumb.0, s["thumb"]["src"].as_str().unwrap());
        assert!(taf_items::thumb_path(&thumb.0));
    }
    // No Buy button: a products item answers no action here.
    assert!(taf_items::card(&item(&served)).actions.is_empty());
}

#[test]
fn a_price_that_depends_on_a_choice_says_from_and_an_earlier_price_is_the_shops_claim() {
    let (_, items) = products_of(&products_served());
    let a = items
        .iter()
        .find(|p| p.was.is_some())
        .expect("the example's earlier price");
    let (price, was) = a.price_lines(english);
    assert_eq!(price, a.price);
    let was = was.unwrap();
    assert!(was.contains(a.was.as_deref().unwrap()));
    // Never a saving, a percentage or "sale" made from it.
    for word in ["%", "save", "sale", "deal", "off"] {
        assert!(
            !was.to_lowercase()
                .split_whitespace()
                .any(|w| w == word || w.contains('%')),
            "{word} in {was}"
        );
    }
    let b = items
        .iter()
        .find(|p| p.from)
        .expect("the example's price from");
    assert_eq!(
        b.price_lines(english).0,
        english("commerce.price_from", &[("price", &b.price)]).unwrap()
    );
    // An unread line falls back to the display, never to nothing.
    assert_eq!(b.price_lines(|_, _| None), (b.price.clone(), None));
}

#[test]
fn a_product_that_breaks_the_contract_is_left_out_never_the_preview() {
    let mut served = products_served();
    let good = served["preview"]["items"][0].clone();
    let mut bad = vec![];
    // A picture from a shop's address, or a path the contract doesn't allow: the product stays,
    // without its picture.
    for src in [
        "https://tv-shop-a.example/a.jpg",
        "/v1/thumbs/../me",
        "/v1/thumbs/",
        "//v1/thumbs/x",
    ] {
        let mut p = good.clone();
        p["product"] = json!(format!("thumb {src}"));
        p["rank"] = json!(7);
        p["thumb"]["src"] = json!(src);
        served["preview"]["items"] = json!([p]);
        let (_, items) = products_of(&served);
        assert_eq!(items[0].thumb, None, "{src}");
    }
    // An earlier price in another currency isn't drawn.
    let mut p = good.clone();
    p["was"] = json!({"value": {"type": "money", "amount_minor": 1, "currency": "USD"}, "display": "$0.01", "by": "them"});
    served["preview"]["items"] = json!([p]);
    assert_eq!(products_of(&served).1[0].was, None);
    // Both a rank and late, neither, a rank out of 1 to 8, no price display, no shop.
    let mut both = good.clone();
    both["late"] = json!(true);
    both["rank"] = json!(3);
    both["product"] = json!("rank and late");
    bad.push(both);
    let mut neither = good.clone();
    neither.as_object_mut().unwrap().remove("rank");
    bad.push(neither);
    for r in [0, 9, -1] {
        let mut p = good.clone();
        p["rank"] = json!(r);
        bad.push(p);
    }
    let mut nodisplay = good.clone();
    nodisplay["price"]
        .as_object_mut()
        .unwrap()
        .remove("display");
    bad.push(nodisplay);
    let mut noshop = good.clone();
    noshop.as_object_mut().unwrap().remove("shop_domain");
    bad.push(noshop);
    let mut late = good.clone();
    late.as_object_mut().unwrap().remove("rank");
    late["late"] = json!(true);
    late["product"] = json!("late find");
    let mut second = good.clone();
    second["rank"] = json!(2);
    second["product"] = json!("second");
    let mut items = vec![late, second.clone(), good.clone()];
    items.extend(bad);
    // A second product with a rank already drawn is left out.
    let mut again = good.clone();
    again["product"] = json!("rank 1 again");
    items.push(again);
    served["preview"]["items"] = json!(items);
    let (_, drawn) = products_of(&served);
    let ids: Vec<&str> = drawn.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(
        ids,
        [good["product"].as_str().unwrap(), "second", "late find"],
        "picks by rank, then late finds"
    );
    // Nothing that reads: the preview is drawn as nothing, and the item still reads.
    served["preview"]["items"] = json!([{"product": "x"}]);
    assert!(taf_items::card(&item(&served)).preview.is_none());
}

#[test]
fn at_most_twelve_products_are_read() {
    let mut served = products_served();
    let good = served["preview"]["items"][0].clone();
    let many: Vec<Value> = (0..20)
        .map(|i| {
            let mut p = good.clone();
            p["product"] = json!(format!("p{i}"));
            p.as_object_mut().unwrap().remove("rank");
            p["late"] = json!(true);
            p
        })
        .collect();
    served["preview"]["items"] = json!(many);
    assert_eq!(products_of(&served).1.len(), taf_items::MOST_PRODUCTS);
}

/// The typed items mockup's items (`crates/tafs-app/fixtures/items-typed*.json`, frames 2 and 3).
fn typed(name: &str) -> Value {
    let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
    for file in ["items-typed.json", "items-typed-opened.json"] {
        let f: Value = serde_json::from_slice(
            &std::fs::read(format!("{root}/crates/tafs-app/fixtures/{file}")).unwrap(),
        )
        .unwrap();
        for s in f["scenarios"].as_array().unwrap() {
            if s["name"] == name {
                return s["served"].clone();
            }
        }
    }
    panic!("no typed fixture {name}")
}

fn parts(served: &Value, opened: bool) -> Vec<taf_items::Part> {
    taf_items::layout(&taf_items::card(&item(served)), opened).parts
}

/// One item that fills every field a card lays out: a note, a headline, a table, steps, facts and
/// a link.
fn full() -> Value {
    let mut v = typed("purchase");
    v["state"]["note"] = json!({ "text": "Left at the door", "by": "taf" });
    v["preview"] = typed("weekly")["preview"].clone();
    v["links"] =
        json!([{ "text": "Track it", "host": "example.com", "url": "https://example.com/t" }]);
    v
}

/// The card's layout follows the fields it fills (frame 2): the head, the title, the note, the
/// headline, a table after it, the steps folded into a bar, the facts, the source last. Opened
/// (frame 3), every fact, then every step, then the links.
#[test]
fn a_card_is_laid_out_by_the_fields_its_item_fills_in_the_mockups_order() {
    use taf_items::Part::*;
    assert_eq!(
        parts(&full(), false),
        [Head, Title, Note, Headline, Preview, Progress, Facts, Source]
    );
    assert_eq!(
        parts(&full(), true),
        [Head, Title, Note, Headline, Preview, Facts, Steps, Links, Source]
    );
    // A picture leads, right under the title and note, as a file's first page.
    assert_eq!(
        parts(&typed("invoice"), true),
        [Head, Title, Note, Preview, Headline, Facts, Steps, Links, Source]
    );
    assert_eq!(
        parts(&typed("case"), false),
        [Head, Title, Preview, Facts, Source]
    );
}

/// Each field taken off the full item takes off its part alone, and the item still reads: a card
/// is never laid out by a field it doesn't fill.
#[test]
fn a_card_with_each_field_missing_draws_without_that_part_alone() {
    use taf_items::Part::*;
    let cases: [(&str, &[taf_items::Part]); 6] = [
        ("headline", &[Headline]),
        ("preview", &[Preview]),
        ("steps", &[Progress, Steps]),
        ("facts", &[Facts]),
        ("links", &[Links]),
        ("note", &[Note]),
    ];
    for (field, gone) in cases {
        let mut v = full();
        if field == "note" {
            v["state"].as_object_mut().unwrap().remove("note");
        } else {
            v.as_object_mut().unwrap().remove(field);
        }
        for opened in [false, true] {
            let want: Vec<_> = parts(&full(), opened)
                .into_iter()
                .filter(|p| !gone.contains(p))
                .collect();
            assert_eq!(parts(&v, opened), want, "without {field}, opened {opened}");
        }
    }
    // steps_line alone missing keeps the bar, with the current step's words alone.
    let mut v = full();
    v.as_object_mut().unwrap().remove("steps_line");
    let bar = taf_items::progress(&taf_items::card(&item(&v))).unwrap();
    assert_eq!(bar.line, None);
    assert_eq!(bar.current.unwrap().text, "Delivered");
}

/// An item that fills only a title and a state is today's card: its head, its title, its source.
#[test]
fn an_item_with_only_a_title_and_a_state_is_todays_card() {
    use taf_items::Part::*;
    let mut v = full();
    for field in [
        "headline",
        "preview",
        "steps",
        "steps_line",
        "facts",
        "links",
    ] {
        v.as_object_mut().unwrap().remove(field);
    }
    v["state"].as_object_mut().unwrap().remove("note");
    for opened in [false, true] {
        assert_eq!(parts(&v, opened), [Head, Title, Source]);
    }
}

/// Only an item whose state's tone is `waiting_on_you` is outlined.
#[test]
fn only_an_item_that_waits_on_the_person_is_outlined() {
    let outlined = |v: &Value| taf_items::layout(&taf_items::card(&item(v)), false).outlined;
    assert!(outlined(&typed("case")));
    for name in ["purchase", "weekly", "invoice"] {
        assert!(!outlined(&typed(name)), "{name}");
    }
    for (name, served, _) in served() {
        let tone = served["state"]["tone"].as_str().unwrap_or_default();
        assert_eq!(outlined(&served), tone == "waiting_on_you", "{name}");
    }
}

/// The bar has a segment per step in its drawn tone, tafs cloud's `steps_line`, and the first step
/// that isn't done; once every step is done, the line alone.
#[test]
fn the_steps_fold_into_a_bar_with_the_served_line_and_the_current_step() {
    let bar = taf_items::progress(&taf_items::card(&item(&typed("purchase")))).unwrap();
    assert_eq!(bar.segments, ["done", "done", "in_progress"]);
    assert_eq!(bar.line.as_deref(), Some("2 of 3 done"));
    assert_eq!(bar.current.unwrap().text, "Delivered");
    let done = taf_items::progress(&taf_items::card(&item(&typed("invoice")))).unwrap();
    assert_eq!(done.current, None);
    // A tone the contract doesn't name is drawn neutral, in the bar as on the dot.
    let mut v = typed("purchase");
    v["steps"][2]["state"]["tone"] = json!("glowing");
    let bar = taf_items::progress(&taf_items::card(&item(&v))).unwrap();
    assert_eq!(bar.segments[2], "neutral");
    assert!(taf_items::progress(&taf_items::card(&item(&typed("case")))).is_none());
}

/// A picture preview is read only from the path tafs cloud serves it at, its item's id read decoded
/// as a URL parser reads it.
#[test]
fn a_picture_is_read_only_from_tafs_clouds_preview_path() {
    for ok in [
        "/v1/tafs/taf-aaaa0000000000000000/items/invoice%3AINV-2026-118/preview",
        "/v1/tafs/taf-f1c70000000000000000/items/run_result%3Aweekly-49/preview",
        "/v1/tafs/taf-a/items/a.b~c_d-e%20f/preview",
    ] {
        assert!(taf_items::preview_path(ok), "{ok}");
    }
    for bad in [
        "/v1/tafs/taf-a/items/x/preview/",
        "/v1/tafs/taf-a/items/../preview",
        "/v1/tafs/taf-a/items/x/thumb",
        "/v1/tafs/taf-a/../me/x/preview",
        "/v1/tafs//items/x/preview",
        "/v1/tafs/taf-a/items/x?y=1/preview",
        "https://shop.example/v1/tafs/taf-a/items/x/preview",
        "/v1/tafs/taf-a/items/x/preview#",
        // Escapes a URL parser decodes: a step out of the item, a slash, a query, a fragment, a
        // control character, or a `%` that isn't an escape.
        "/v1/tafs/taf-a/items/%2e%2e/preview",
        "/v1/tafs/taf-a/items/%2E%2E/preview",
        "/v1/tafs/taf-a/items/.%2e/preview",
        "/v1/tafs/taf-a/items/%2e/preview",
        "/v1/tafs/taf-a/items/a%2Fb/preview",
        "/v1/tafs/taf-a/items/a%5Cb/preview",
        "/v1/tafs/taf-a/items/a%3Fb/preview",
        "/v1/tafs/taf-a/items/a%23b/preview",
        "/v1/tafs/taf-a/items/a%0Ab/preview",
        "/v1/tafs/taf-a/items/a%2/preview",
        "/v1/tafs/taf-a/items/a%zzb/preview",
        "/v1/tafs/taf-a/items/%ff/preview",
        "/v1/tafs/taf-a/items/a%+fb/preview",
    ] {
        assert!(!taf_items::preview_path(bad), "{bad}");
    }
    // Every picture tafs cloud's fixtures serve reads.
    for (name, served, _) in served() {
        if let Some(Preview::Picture { src, .. }) = item(&served).preview {
            if src.starts_with("/v1/tafs/") && src.ends_with("/preview") {
                assert!(taf_items::preview_path(&src), "{name}: {src}");
            }
        }
    }
}

#[test]
fn a_pictures_bytes_are_read_where_tafs_clouds_answer_says() {
    // tafs cloud answers a preview with where its bytes are for a minute (handler.ts `itemsRoute`).
    let answer = br#"{"url":"https://s3.test/delivered/fil_1?signed","url_expires":"2026-11-19T08:00:00.000Z"}"#;
    assert_eq!(
        taf_items::preview_url(answer).as_deref(),
        Some("https://s3.test/delivered/fil_1?signed")
    );
    for bad in [
        &br#"{"url":"http://s3.test/delivered/fil_1"}"#[..],
        br#"{"url":"https://user:pw@s3.test/fil_1"}"#,
        br#"{"url":"https://user@s3.test/fil_1"}"#,
        br#"{"url":"file:///etc/passwd"}"#,
        br#"{"url":"/v1/files/fil_1"}"#,
        br#"{"url":"https://"}"#,
        br#"{"url":7}"#,
        br#"{"url_expires":"2026-11-19T08:00:00.000Z"}"#,
        b"\x89PNG\r\n",
        b"",
    ] {
        assert_eq!(
            taf_items::preview_url(bad),
            None,
            "{}",
            String::from_utf8_lossy(bad)
        );
    }
}

/// The shared picture-preview vector (`vectors/item-preview.json` at the pin), every case: which
/// paths are fetched, where each of tafs cloud's answers says the bytes are, and the most read
/// there. The picture's cap is the vector's, never a sent file's: a plant that reads it with the
/// file cap (25 MiB) fails here.
#[test]
fn a_picture_preview_keeps_the_shared_vector() {
    let v = shared("vectors/item-preview.json");
    let paths = v["paths"].as_array().expect("paths");
    assert!(!paths.is_empty());
    for case in paths {
        let src = case["src"].as_str().expect("src");
        assert_eq!(
            taf_items::preview_path(src),
            case["fetch"].as_bool().expect("fetch"),
            "{}: {src}",
            case["id"]
        );
    }
    let answers = v["answers"].as_array().expect("answers");
    assert!(!answers.is_empty());
    for case in answers {
        let body = case["body"].as_str().expect("body");
        assert_eq!(
            taf_items::preview_url(body.as_bytes()).as_deref(),
            case["url"].as_str(),
            "{}",
            case["id"]
        );
    }
    let most = v["most_bytes"].as_u64().expect("most_bytes");
    assert_eq!(taf_items::preview_most_bytes(), most);
    assert_ne!(
        taf_items::preview_most_bytes(),
        tafs_core::attach::READ_AT_MOST,
        "a picture is read with its own cap, not a sent file's"
    );
}

/// A body is kept only up to its cap: exactly the cap reads, one byte more is refused whole.
#[test]
fn a_body_past_its_cap_is_never_kept() {
    let most = taf_items::preview_most_bytes();
    let at = vec![7u8; most as usize];
    assert_eq!(
        tafs_core::attach::read_at_most(&at[..], most)
            .unwrap()
            .map(|b| b.len()),
        Some(most as usize)
    );
    let over = vec![7u8; most as usize + 1];
    assert_eq!(
        tafs_core::attach::read_at_most(&over[..], most).unwrap(),
        None
    );
    assert_eq!(
        tafs_core::attach::read_at_most(&b""[..], most).unwrap(),
        Some(vec![])
    );
}
