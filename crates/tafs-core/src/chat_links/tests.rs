//! The iPad's ChatLinksTests, as Windows' ChatLinksTests and PageLinksTests port them: what opens,
//! what's refused (a user or password, a hidden code point in the host, tafs' own scheme and
//! services), every link in a taf's answer asking, and the question naming the site the link
//! really goes to first.

use super::*;

fn en() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

const OTTO: &str = "https://www.otto.de/suche/55%20zoll%20fernseher/";

#[test]
fn only_https_opens() {
    for address in [
        "javascript:alert(1)",
        "data:text/html,<b>x</b>",
        "file:///etc/hosts",
        "tel:+15551234",
        "mailto:a@shop.example",
        "http://www.otto.de/",
        "https://",
        "not a link",
    ] {
        assert_eq!(refusal(address), Some(LinkRefusal::NotSecure), "{address}");
        assert_eq!(
            step(address, LinkFrom::TafAnswer),
            LinkStep::Blocked,
            "{address}"
        );
        assert_eq!(
            step(address, LinkFrom::Answer),
            LinkStep::Blocked,
            "{address}"
        );
    }
}

#[test]
fn a_search_address_s_encoded_spaces_open_as_on_the_ipad() {
    assert_eq!(refusal(OTTO), None);
    assert!(opens(OTTO));
    // A space written as one, or any other kind of space decoded, still never opens.
    for address in [
        "https://shop.example/a b",
        "https://shop.example/a%C2%A0b",
        "https://shop.example/a%E2%80%A8b",
        "https://shop.example/a%E2%80%AEb",
        "https://shop.example/a\u{202E}b",
        "https://shop.example/a%0Ab",
        "https://shop.example/a%FFb",
        "https://shop.example/a%2",
    ] {
        assert!(!opens(address), "{address}");
        assert_eq!(refusal(address), Some(LinkRefusal::NotSecure), "{address}");
    }
}

#[test]
fn a_host_with_a_hidden_code_point_is_refused() {
    for host in [
        "sh%CD%8Fop.example",
        "sh%EF%B8%8Fop.example",
        "sh%E3%85%A4op.example",
        "sh%E1%A0%8Bop.example",
        "sh%EF%BE%A0op.example",
        "sh\u{034F}op.example",
    ] {
        let address = format!("https://{host}/a");
        assert!(hides_code_points(&address), "{host}");
        assert_eq!(refusal(&address), Some(LinkRefusal::NotSecure), "{host}");
    }
}

#[test]
fn a_host_escape_that_doesn_t_decode_hides_what_follows_it() {
    assert!(!hides_code_points(OTTO));
    assert!(!hides_code_points("https://xn--bcher-kva.de/"));
    let undecodable = "https://shop%FF%E2%80%AE.example/";
    assert!(hides_code_points(undecodable));
    assert_eq!(refusal(undecodable), Some(LinkRefusal::NotSecure));
}

#[test]
fn a_user_in_the_address_is_refused_and_the_real_host_named() {
    let u = "https://otto.de@evil.example/login";
    assert_eq!(refusal(u), Some(LinkRefusal::NotSecure));
    assert_eq!(step(u, LinkFrom::TafAnswer), LinkStep::Blocked);
    assert!(message(&en(), u, LinkFrom::TafAnswer)
        .unwrap()
        .starts_with("\u{2066}evil.example\u{2069}\n\n"));
    assert_eq!(
        refusal("https://a:b@shop.example/"),
        Some(LinkRefusal::NotSecure)
    );
    // The user's name can't pass for tafs' own host, nor hide it.
    assert_eq!(
        refusal("https://evil.example@kiff.dev/"),
        Some(LinkRefusal::Own)
    );
}

#[test]
fn tafs_own_links_are_refused() {
    for address in [
        "tafs://open",
        "TAFS:open",
        "https://kiff.dev/",
        "https://app.kiff.dev/approve?id=1",
        "https://planque.kiff.dev/signed-in",
        "https://KIFF.DEV./x",
        "https://cloud.tafs.kiff.dev/tafs",
        "https://ghjfunc5ppretjo22bl5izlnya0zrocm.lambda-url.eu-west-1.on.aws",
        "https://ghjfunc5ppretjo22bl5izlnya0zrocm.lambda-url.eu-west-1.on.aws/v1/stream?x=1",
        "https://GHJFUNC5PPRETJO22BL5IZLNYA0ZROCM.lambda-url.eu-west-1.on.aws./x",
        "https://planque.kiff.dev../x",
        "https://%6B%69%66%66.dev/",
        "https://planque%2Ekiff%2Edev/approve",
        "https://planque%252Ekiff%252Edev/x",
        "https://ki%C2%ADff.dev/x",
        "https://ki%E2%80%8Bff.dev/x",
        "https://kiff%EF%BB%BF.dev/x",
        "https://kiff%E2%81%A0.dev/x",
        "https://ki%CD%8Fff.dev/x",
        "https://\u{FF4B}\u{FF49}\u{FF46}\u{FF46}\u{3002}dev/",
        "https:\\\\kiff.dev/x",
        "https://kiff.dev:443/",
    ] {
        assert_eq!(refusal(address), Some(LinkRefusal::Own), "{address}");
        assert_eq!(
            step(address, LinkFrom::Answer),
            LinkStep::Blocked,
            "{address}"
        );
    }
}

#[test]
fn tafs_cloud_s_stream_host_is_one_of_tafs_own() {
    let stream = crate::stream::stream_host().unwrap();
    assert!(own_domains().iter().any(|d| d == stream));
    assert_eq!(refusal("https://other.lambda-url.eu-west-1.on.aws/"), None);
}

#[test]
fn an_address_whose_host_isn_t_written_after_a_double_slash_never_opens() {
    // The url crate reads a backslash as a slash in an https address, so the host it parses is
    // shop.example while the text has no "://".
    assert_eq!(
        url::Url::parse("https:\\\\shop.example/x")
            .unwrap()
            .host_str(),
        Some("shop.example")
    );
    assert_eq!(
        refusal("https:\\\\shop.example/x"),
        Some(LinkRefusal::NotSecure)
    );
    assert_eq!(
        refusal("https:shop.example/x"),
        Some(LinkRefusal::NotSecure)
    );
}

#[test]
fn tafs_own_hosts_are_compared_as_a_browser_resolves_them() {
    let w = en();
    assert_eq!(comparable("planque%2Ekiff%2Edev"), "planque.kiff.dev");
    assert_eq!(comparable("planque%252Ekiff%252Edev"), "planque.kiff.dev");
    assert_eq!(comparable("KIFF.DEV."), "kiff.dev");
    assert_eq!(
        comparable("\u{FF4B}\u{FF49}\u{FF46}\u{FF46}\u{3002}dev"),
        "kiff.dev"
    );
    assert_eq!(comparable("app\u{FF0E}kiff\u{FF61}dev"), "app.kiff.dev");
    assert_eq!(refusal("https://notkiff.dev/"), None);
    assert_eq!(refusal("https://kiff.dev.shop.example/"), None);
    assert_eq!(
        blocked_body(&w, "https://kiff.dev/").unwrap(),
        "A link in a chat never opens tafs itself. This link goes to: \u{2066}https://kiff.dev/\u{2069}"
    );
    assert_eq!(open(&w, "https://kiff.dev/").unwrap(), None);
    assert_eq!(open(&w, OTTO).unwrap().as_deref(), Some("Open"));
}

#[test]
fn a_taf_s_answer_always_asks_and_coach_s_plain_one_opens() {
    let w = en();
    assert_eq!(step(OTTO, LinkFrom::TafAnswer), LinkStep::Ask);
    assert_eq!(step(OTTO, LinkFrom::TafPageTurn), LinkStep::Ask);
    assert_eq!(step(OTTO, LinkFrom::PageTurn), LinkStep::Ask);
    assert_eq!(step(OTTO, LinkFrom::StillWriting), LinkStep::Ask);
    assert_eq!(step(OTTO, LinkFrom::Answer), LinkStep::Open);
    let isolated = "\u{2066}https://www.otto.de/suche/55%20zoll%20fernseher/\u{2069}";
    assert_eq!(
        body(&w, OTTO, LinkFrom::TafAnswer).unwrap(),
        format!("This link opens in your browser. It goes to: {isolated}")
    );
    assert_eq!(
        body(&w, OTTO, LinkFrom::TafPageTurn).unwrap(),
        format!("It came from a page this taf read. It goes to: {isolated}")
    );
    assert_eq!(
        body(&w, OTTO, LinkFrom::PageTurn).unwrap(),
        format!("It came from a page Coach read. It goes to: {isolated}")
    );
    assert_eq!(
        body(&w, OTTO, LinkFrom::StillWriting).unwrap(),
        format!("This answer is still being written. This link goes to: {isolated}")
    );
    assert_eq!(title(&w).unwrap(), "Open this link?");
    assert_eq!(blocked_title(&w).unwrap(), "This link won't open");
    assert!(message(&w, OTTO, LinkFrom::TafAnswer)
        .unwrap()
        .starts_with("\u{2066}otto.de\u{2069}\n\n"));
    // Every shipped language has the words.
    let root = WordBook::default_root();
    let mut languages = 0;
    for entry in std::fs::read_dir(&root).unwrap() {
        let path = entry.unwrap().path();
        if !path.is_dir() {
            continue;
        }
        let language = path.file_name().unwrap().to_str().unwrap().to_string();
        let Ok(w) = WordBook::load(&root, &language) else {
            continue;
        };
        languages += 1;
        for key in [
            "chat.link_blocked_title",
            "chat.link_blocked_body",
            "chat.link_blocked_self_body",
            "chat.link_confirm_title",
            "chat.link_confirm_body",
            "chat.link_confirm_body_live",
            "chat.link_confirm_body_taf",
            "chat.link_confirm_body_plain",
            "chat.link_confirm_open",
        ] {
            assert!(w.raw(key).is_some(), "{key} in {language}");
        }
    }
    assert!(languages > 10);
}

#[test]
fn the_site_named_is_the_registrable_domain() {
    for (host, site) in [
        ("otto.de.evil.example", "evil.example"),
        ("otto.de", "otto.de"),
        ("www.amazon.co.uk", "amazon.co.uk"),
        ("a.b.shop.com.au", "shop.com.au"),
        ("192.168.1.10", "192.168.1.10"),
        ("otto.github.io", "otto.github.io"),
        ("a.evil.github.io", "evil.github.io"),
        ("github.io", "github.io"),
    ] {
        assert_eq!(registrable(host), site, "{host}");
    }
}

#[test]
fn a_mixed_script_host_shows_as_punycode() {
    assert!(!single_script("p\u{0430}ypal"));
    assert!(single_script("b\u{00FC}cher"));
    assert!(single_script(
        "\u{043F}\u{0440}\u{0438}\u{043C}\u{0435}\u{0440}"
    ));
    assert!(single_script("\u{4F8B}\u{3048}"));
    assert_eq!(
        host("https://xn--pypal-4ve.com/").as_deref(),
        Some("xn--pypal-4ve.com")
    );
    assert_eq!(
        host("https://p\u{0430}ypal.com/").as_deref(),
        Some("xn--pypal-4ve.com")
    );
    // A label in one script reads as written.
    assert_eq!(
        host("https://www.xn--bcher-kva.de/").as_deref(),
        Some("b\u{00FC}cher.de")
    );
    // A character outside the BMP stays whole.
    let emoji = "https://\u{1F600}.example/";
    assert!(!host(emoji).unwrap_or_default().contains('\u{FFFD}'));
}

/// The address shown is the one that opens, serialized: a space in it as its code.
#[test]
fn the_address_shown_is_the_one_that_opens() {
    assert_eq!(
        shown("https://shop.example/a b"),
        "\u{2066}https://shop.example/a%20b\u{2069}"
    );
    assert_eq!(shown(OTTO), format!("\u{2066}{OTTO}\u{2069}"));
    assert_eq!(opening(OTTO).as_deref(), Some(OTTO));
    assert_eq!(opening("https://kiff.dev/"), None);
    assert_eq!(opening("http://shop.example/"), None);
}

/// tafs cloud's `page_turn` on a taf's answer, only ever `true`: anything else, or on the owner's
/// message, is no page turn.
#[test]
fn a_page_turn_is_read_only_as_tafs_cloud_marks_it() {
    let read = |from: &str, mark: &str| {
        let v: serde_json::Value = serde_json::from_str(&format!(
            r#"{{"at":"2026-12-06T07:00:00Z","from":"{from}","text":"See [it](https://shop.example/)","session":"s1"{mark}}}"#
        ))
        .unwrap();
        crate::coach::ChatMessage::read(&v).unwrap().page_turn
    };
    assert!(read("taf", r#","page_turn":true"#));
    assert!(!read("taf", r#","page_turn":"true""#));
    assert!(!read("taf", r#","page_turn":false"#));
    assert!(!read("taf", ""));
    assert!(!read("owner", r#","page_turn":true"#));
}

/// A bare address is shown host first and decoded, capped, and keeps no direction or hidden
/// character (the iPad's testTheShownAddressIsCappedAndClean).
#[test]
fn a_bare_address_shows_readable_capped_and_clean() {
    assert_eq!(readable(OTTO), "otto.de/suche/55 zoll fernseher");
    assert_eq!(
        readable("https://www.otto.de/a%20b?x=1"),
        "otto.de/a b?\u{2026}"
    );
    let long = readable(&format!(
        "https://shop.example/{}",
        "abcdefghij/".repeat(10)
    ));
    assert_eq!(long.chars().count(), CAP);
    assert!(long.starts_with("shop.example/abcdefghij/"));
    assert!(long.ends_with('\u{2026}'));
    assert_eq!(
        readable("https://shop.example/a%E2%80%AEb"),
        "shop.example/ab"
    );
    assert_eq!(readable("https://shop.example/a%ZZ"), "shop.example/a%ZZ");
}

/// Where a bare address ends, as the iPad's pattern: at a space, an angle bracket, a quote, a
/// backtick or a bracket, the sentence's own punctuation after it left out.
#[test]
fn a_bare_address_ends_where_the_ipad_s_does() {
    let found = |t: &str| {
        bare(t)
            .iter()
            .map(|&(a, b)| t[a..b].to_string())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        found("Found it: https://www.otto.de/suche/55%20zoll%20fernseher/. Want more?"),
        [OTTO]
    );
    assert_eq!(
        found("see https://shop.example/a, then"),
        ["https://shop.example/a"]
    );
    assert_eq!(
        found("(https://shop.example/a)"),
        ["https://shop.example/a"]
    );
    assert_eq!(
        found("\"https://shop.example/a?b=1\"!"),
        ["https://shop.example/a?b=1"]
    );
    assert_eq!(found("HTTPS://SHOP.EXAMPLE/A"), ["HTTPS://SHOP.EXAMPLE/A"]);
    assert_eq!(
        found("a https://a.example and https://b.example/x."),
        ["https://a.example", "https://b.example/x"]
    );
    for none in [
        "http://shop.example/a",
        "https:// a",
        "https://",
        "https:/shop.example",
    ] {
        assert!(bare(none).is_empty(), "{none}");
    }
}

/// A bare address opens as written through the same steps as a written link: upper case is
/// still clean https, tafs' own host is still refused, and a taf's answer still asks.
#[test]
fn a_bare_address_takes_the_same_steps_as_a_written_link() {
    assert_eq!(refusal("HTTPS://SHOP.EXAMPLE/A"), None);
    assert_eq!(
        opening("HTTPS://SHOP.EXAMPLE/A").as_deref(),
        Some("https://shop.example/A")
    );
    assert_eq!(
        step("https://kiff.dev/x", LinkFrom::Answer),
        LinkStep::Blocked
    );
    assert_eq!(step(OTTO, LinkFrom::TafAnswer), LinkStep::Ask);
    // A user in a bare address: its words name the real host, and it never opens.
    let user = "https://kiff.dev@evil.example/";
    assert_eq!(bare(&format!("see {user} now")), [(4, 4 + user.len())]);
    assert_eq!(readable(user), "evil.example");
    assert_eq!(refusal(user), Some(LinkRefusal::NotSecure));
    assert_eq!(opening(user), None);
    // As the iPad's pattern, the address starts at its scheme, even mid-word.
    let t = "xhttps://shop.example/a";
    assert_eq!(bare(t), [(1, t.len())]);
}

/// Words that read as a host or an address, and the host they name (the iPad's `namedHost`).
#[test]
fn words_that_read_as_a_host_name_it() {
    for (words, named) in [
        ("otto.de", Some("otto.de")),
        ("https://www.otto.de/x", Some("otto.de")),
        ("  OTTO.DE.  ", Some("otto.de")),
        ("user@shop.example:8080/a?b#c", Some("shop.example")),
        ("ftp://a.b", Some("a.b")),
        ("otto", None),
        ("otto.de is great", None),
        ("a..b", None),
        ("shop.example:/x", None),
        ("1x://a.b", None),
        ("paypal.com/x://y", Some("paypal.com")),
        ("b\u{00FC}cher.de", None),
    ] {
        assert_eq!(named_host(words).as_deref(), named, "{words}");
    }
    assert_eq!(
        link_words("otto.de", "https://evil.example/otto"),
        LinkWords::Noted("evil.example".into())
    );
    assert_eq!(
        link_words("shop.otto.de", "https://www.otto.de/a/"),
        LinkWords::Readable("otto.de/a".into())
    );
    assert_eq!(
        link_words("your bank", "https://evil.example"),
        LinkWords::AsWritten
    );
    // A character the reader can't see never stops the words naming their host, and with it the
    // real site's note: one from each run `default_ignorable` names, and other format or control
    // characters.
    for hidden in [
        '\u{00AD}',
        '\u{034F}',
        '\u{061C}',
        '\u{115F}',
        '\u{17B4}',
        '\u{180B}',
        '\u{200B}',
        '\u{200E}',
        '\u{202E}',
        '\u{2060}',
        '\u{2066}',
        '\u{3164}',
        '\u{FE0F}',
        '\u{FEFF}',
        '\u{FFA0}',
        '\u{FFF0}',
        '\u{1BCA0}',
        '\u{1D173}',
        '\u{E0001}',
        '\u{0007}',
        '\u{0600}',
    ] {
        let words = format!("paypal{hidden}.com");
        assert_eq!(
            named_host(&words).as_deref(),
            Some("paypal.com"),
            "{:X}",
            hidden as u32
        );
        assert_eq!(
            link_words(&words, "https://evil.example"),
            LinkWords::Noted("evil.example".into()),
            "{:X}",
            hidden as u32
        );
    }
    // A space still ends the words' host: prose names none.
    assert_eq!(named_host("paypal .com"), None);
    assert_eq!(named_host("paypal\u{00A0}.com"), None);
    assert_eq!(
        link_words("otto.de", "mailto:a@otto.de"),
        LinkWords::AsWritten
    );
}

/// The readable address counts and keeps characters as the iPad's do (grapheme clusters): an
/// accented letter written with a combining mark is one and is never cut in two, and one with a
/// hidden code point in it (a joined emoji's joiner) is left out whole.
#[test]
fn a_bare_address_counts_characters_as_the_ipad_does() {
    let accents = readable(&format!("https://shop.example/{}", "e%CC%81".repeat(70)));
    let characters: Vec<usize> = icu::segmenter::GraphemeClusterSegmenter::new()
        .segment_str(&accents)
        .collect();
    assert_eq!(characters.len() - 1, CAP);
    assert!(accents.ends_with("e\u{0301}\u{2026}"));
    assert_eq!(
        readable("https://shop.example/a%F0%9F%91%A8%E2%80%8D%F0%9F%91%A9b"),
        "shop.example/ab"
    );
    assert_eq!(
        readable("https://shop.example/a%F0%9F%98%80b"),
        "shop.example/a\u{1F600}b"
    );
}

/// In Arabic, Hebrew and Urdu, right-to-left letters or a right-to-left override in a link's path or
/// query show as their `%` codes inside the one isolated run, so none of them can reorder what the
/// person reads of the address.
#[test]
fn a_right_to_left_path_or_query_shows_as_its_codes_in_one_run_in_every_right_to_left_language() {
    let root = WordBook::default_root();
    for (written, shown) in [
        (
            "https://shop.example/\u{645}\u{646}\u{62a}\u{62c}/1",
            "https://shop.example/%D9%85%D9%86%D8%AA%D8%AC/1",
        ),
        (
            "https://shop.example/a\u{202e}gnp.exe",
            "https://shop.example/a%E2%80%AEgnp.exe",
        ),
        (
            "https://shop.example/a?q=\u{5e9}\u{5dc}\u{5d5}\u{5dd}",
            "https://shop.example/a?q=%D7%A9%D7%9C%D7%95%D7%9D",
        ),
    ] {
        for language in ["ar", "he", "ur"] {
            let w = WordBook::load(&root, language).unwrap();
            let body = body(&w, written, LinkFrom::PageTurn).unwrap();
            assert!(
                body.contains(&format!("\u{2068}{shown}\u{2069}")),
                "{language} {written}: {body:?}"
            );
            assert_eq!(body.matches('\u{2068}').count(), 1, "{language} {written}");
        }
    }
}

/// Every case of the shared host table (`shared/vectors/link-hosts.json`) shows as it says: an
/// ASCII host as it is, a one-script host as its letters with its punycode after the address, a
/// mixed label or a script not listed as punycode alone, the path and query as %-codes. And the
/// table's scripts are the ranges [`single_script`] reads.
#[test]
fn every_case_of_the_shared_host_table_shows_as_it_says() {
    let path = format!(
        "{}/../../shared/vectors/link-hosts.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let vector: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let cases = vector["cases"].as_array().unwrap();
    assert!(cases.len() > 20);
    for c in cases {
        let address = c["address"].as_str().unwrap();
        let want = format!("\u{2066}{}\u{2069}", c["shown"].as_str().unwrap());
        assert_eq!(shown(address), want, "{address}: {}", c["why"]);
    }
    // Each script's range ends, read together, are one script to [`single_script`].
    for ranges in vector["scripts"].as_object().unwrap().values() {
        let ends: Vec<char> = ranges
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| r.as_array().unwrap().iter())
            .map(|p| {
                char::from_u32(u32::from_str_radix(&p.as_str().unwrap()[2..], 16).unwrap()).unwrap()
            })
            .collect();
        let word: String = ends.iter().collect();
        assert!(single_script(&word), "{word:?} is one script");
    }
}

/// The letters go where the parser put the host, never on a copy of it written into the user info
/// before it: the real host is the one that reads as its letters.
#[test]
fn the_letters_go_on_the_host_never_on_a_copy_in_the_user_info() {
    assert_eq!(
        shown("https://xn--80ak6aa92e.com@xn--80ak6aa92e.com/"),
        "\u{2066}https://xn--80ak6aa92e.com@аррӏе.com/ (xn--80ak6aa92e.com)\u{2069}"
    );
    assert_eq!(
        shown("https://a.xn--caf-dma.example.x@xn--caf-dma.example/"),
        "\u{2066}https://a.xn--caf-dma.example.x@café.example/ (xn--caf-dma.example)\u{2069}"
    );
}
