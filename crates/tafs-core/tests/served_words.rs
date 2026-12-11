//! Served words laid over the built-in lines one key at a time (`WordBook::with_served`): each
//! refusal keeps the build's line for that key alone, and the rest of the pack is still taken.
//! And the pack kept between opens (`served_words::{answered, load}`).

use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use tafs_core::served_words::{self, HeldList, Outcome, Verdict};
use tafs_core::words::WordBook;

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "served-words-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A build with English lines and a `held.json` holding the `approval` feature, keys starting
/// `home.secret_`, and `home.plain`.
fn build(name: &str) -> PathBuf {
    let root = scratch(name);
    std::fs::create_dir_all(root.join("en")).unwrap();
    std::fs::write(
        root.join("en/home.json"),
        json!({
            "home.hello": "Hello {name}",
            "home.whose": "{name|possessive} tafs",
            "home.plain": "Your tafs",
            "home.secret_code": "Your code",
            "home.help": "See [the guide](https://tafs.bot/help)",
            "home.mail": "Write to help@tafs.bot",
            "home.count": { "one": "{count} taf", "other": "{count} tafs" }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("en/approval.json"),
        json!({ "approval.sign": "Approve this Card" }).to_string(),
    )
    .unwrap();
    std::fs::write(
        root.join("held.json"),
        json!({ "files": ["approval"], "prefixes": ["home.secret_"], "keys": ["home.plain"] })
            .to_string(),
    )
    .unwrap();
    root
}

fn serve(root: &Path, lines: Value) -> (WordBook, std::collections::BTreeMap<String, Verdict>) {
    let book = WordBook::load(root, "en").unwrap();
    let served: Map<String, Value> = lines.as_object().cloned().unwrap_or_default();
    book.with_served(&served, &HeldList::read(root))
}

#[test]
fn a_line_with_the_same_shape_is_taken() {
    let root = build("taken");
    let (b, said) = serve(
        &root,
        json!({
            "home.hello": "Hi {name}",
            "home.count": { "one": "{count} job", "other": "{count} jobs" }
        }),
    );
    assert_eq!(said["home.hello"], Verdict::Taken);
    assert_eq!(said["home.count"], Verdict::Taken);
    assert_eq!(b.get("home.hello", &[("name", "Rae")]).unwrap(), "Hi Rae");
    assert_eq!(b.count("home.count", 2, &[]).unwrap(), "2 jobs");
}

#[test]
fn a_line_that_isnt_the_builds_shape_keeps_the_builds_line() {
    use Verdict::*;
    let cases: &[(&str, Value, Verdict)] = &[
        ("home.hello", json!("Hi {who}"), WrongPlaceholders),
        ("home.hello", json!("Hi"), WrongPlaceholders),
        ("home.hello", json!("Hi {name} {name}"), WrongPlaceholders),
        (
            "home.hello",
            json!("Hi {name|possessive}"),
            WrongPlaceholders,
        ),
        ("home.whose", json!("{name} tafs"), WrongPlaceholders),
        ("home.hello", json!("Hi \u{200f}{name}"), NewControl),
        ("home.hello", json!("Hi\n{name}"), NewControl),
        // Tag characters (U+E0001, U+E0020..U+E007F) hide text a reader never sees.
        ("home.hello", json!("Hi {name}\u{E0001}"), NewControl),
        ("home.hello", json!("Hi {name}\u{E0020}"), NewControl),
        (
            "home.hello",
            json!("Hi \u{E0041}\u{E0042}{name}"),
            NewControl,
        ),
        ("home.hello", json!("Hi {name}\u{E007F}"), NewControl),
        ("home.hello", json!("Hi <b>{name}</b>"), NewMarkup),
        (
            "home.hello",
            json!("Hi [{name}](https://x.example)"),
            NewMarkup,
        ),
        ("home.hello", json!("Hi {name} &lt;3"), NewMarkup),
        (
            "home.hello",
            json!("Hi {name}, see https://x.example"),
            NewAddress,
        ),
        (
            "home.hello",
            json!("Hi {name}, see x-example.com"),
            NewAddress,
        ),
        (
            "home.hello",
            json!("Hi {name}, write to a@x.example"),
            NewAddress,
        ),
        (
            "home.hello",
            json!("Hi {name}, call +372 555 0100"),
            NewAddress,
        ),
        ("home.hello", json!(""), Empty),
        ("home.hello", json!(" \u{200f} "), Empty),
        ("home.hello", json!({ "other": "Hi {name}" }), WrongShape),
        ("home.hello", json!(7), WrongShape),
        ("home.count", json!("{count} tafs"), WrongShape),
        (
            "home.count",
            json!({ "one": "{count} taf", "other": 3 }),
            WrongShape,
        ),
        ("home.count", json!({ "other": "{count} tafs" }), WrongForms),
        (
            "home.count",
            json!({ "one": "{count} taf", "few": "{count} tafs", "other": "{count} tafs" }),
            WrongForms,
        ),
        (
            "home.count",
            json!({ "one": "one taf", "other": "{count} tafs" }),
            WrongPlaceholders,
        ),
        ("home.plain", json!("Your jobs"), Held),
        ("approval.sign", json!("Approve"), Held),
        ("home.secret_code", json!("The code"), Held),
        ("home.new", json!("Brand new"), NotInBuild),
    ];
    let root = build("refused");
    let built = WordBook::load(&root, "en").unwrap();
    for (key, line, verdict) in cases {
        let (b, said) = serve(&root, json!({ *key: line }));
        assert_eq!(said[*key], *verdict, "{key}: {line}");
        assert_eq!(b.raw(key), built.raw(key), "{key} keeps the build's line");
    }
}

#[test]
fn one_refused_line_doesnt_stop_the_rest_of_the_pack() {
    let root = build("rest");
    let (b, said) = serve(
        &root,
        json!({ "home.hello": "Hi {who}", "home.whose": "{name|possessive} jobs" }),
    );
    assert_eq!(said["home.hello"], Verdict::WrongPlaceholders);
    assert_eq!(
        b.get("home.hello", &[("name", "Rae")]).unwrap(),
        "Hello Rae"
    );
    assert_eq!(
        b.get("home.whose", &[("name", "Rae")]).unwrap(),
        "Rae's jobs"
    );
}

#[test]
fn markup_or_an_address_the_built_line_already_has_may_stay() {
    let root = build("stay");
    let (b, said) = serve(
        &root,
        json!({ "home.help": "Read [the guide](https://tafs.bot/help)", "home.mail": "Mail help@tafs.bot" }),
    );
    assert_eq!(said["home.help"], Verdict::Taken);
    assert_eq!(said["home.mail"], Verdict::Taken);
    assert_eq!(b.line("home.mail").unwrap(), "Mail help@tafs.bot");
}

/// An e-mail address is compared as written: the build's address in another case is another
/// address, and the build's line stays.
#[test]
fn an_address_in_another_case_is_another_address() {
    let root = build("case");
    let (b, said) = serve(&root, json!({ "home.mail": "Mail HELP@Tafs.bot" }));
    assert_eq!(said["home.mail"], Verdict::NewAddress);
    assert_eq!(b.line("home.mail").unwrap(), "Write to help@tafs.bot");
}

#[test]
fn a_held_list_that_is_missing_or_cant_be_read_holds_everything() {
    let root = build("held-bad");
    std::fs::write(root.join("held.json"), "{not json").unwrap();
    let (_, said) = serve(&root, json!({ "home.hello": "Hi {name}" }));
    assert_eq!(said["home.hello"], Verdict::Held);
    std::fs::write(root.join("held.json"), r#"{"keys": "home.hello"}"#).unwrap();
    let (_, said) = serve(&root, json!({ "home.mail": "Write to help@tafs.bot" }));
    assert_eq!(said["home.mail"], Verdict::Held);
    std::fs::remove_file(root.join("held.json")).unwrap();
    let (book, said) = serve(
        &root,
        json!({ "approval.sign": "Approve the Card", "home.hello": "Hi {name}" }),
    );
    assert_eq!(
        said["approval.sign"],
        Verdict::Held,
        "a missing held.json holds everything"
    );
    assert_eq!(said["home.hello"], Verdict::Held);
    assert_eq!(book.raw("home.hello"), Some(&json!("Hello {name}")));
}

const FR_V7: &str = r#"{"lang": "fr", "version": "v7", "lines": {"home.title": "Accueil"}}"#;

#[test]
fn a_pack_for_the_language_asked_is_kept_and_read_at_the_next_open() {
    let folder = scratch("kept");
    assert_eq!(served_words::load(&folder, "fr"), None);
    assert_eq!(
        served_words::answered(&folder, "fr", 200, FR_V7.as_bytes()),
        Outcome::Kept
    );
    let kept = served_words::load(&folder, "fr").unwrap();
    assert_eq!((kept.lang.as_str(), kept.version.as_str()), ("fr", "v7"));
    assert_eq!(kept.lines["home.title"], "Accueil");
    assert_eq!(
        served_words::if_none_match(Some(&kept)).as_deref(),
        Some("\"v7\"")
    );
    assert!(!folder.join("words-fr.json.new").exists());
}

#[test]
fn a_304_and_a_refusal_leave_the_kept_pack_as_it_is() {
    let folder = scratch("unchanged");
    served_words::answered(&folder, "fr", 200, FR_V7.as_bytes());
    let before = std::fs::read(folder.join("words-fr.json")).unwrap();
    assert_eq!(
        served_words::answered(&folder, "fr", 304, b""),
        Outcome::Unchanged
    );
    assert_eq!(
        served_words::answered(&folder, "fr", 503, br#"{"error": "busy"}"#),
        Outcome::Refused
    );
    // A pack for the language asked, but not a 200: never kept.
    for status in [201, 203, 206, 301, 404, 500] {
        assert_eq!(
            served_words::answered(
                &folder,
                "fr",
                status,
                br#"{"lang": "fr", "version": "v9", "lines": {"home.title": "Maison"}}"#
            ),
            Outcome::Refused,
            "status {status}"
        );
    }
    assert_eq!(
        served_words::answered(
            &folder,
            "fr",
            200,
            br#"{"lang": "de", "version": "v8", "lines": {}}"#
        ),
        Outcome::Refused
    );
    assert_eq!(std::fs::read(folder.join("words-fr.json")).unwrap(), before);
}

#[test]
fn what_isnt_a_pack_for_the_language_asked_is_none() {
    let long = format!(
        r#"{{"lang": "fr", "version": "{}", "lines": {{}}}}"#,
        "a".repeat(129)
    );
    let cases = [
        "[]",
        r#"{"version": "v1", "lines": {}}"#,
        r#"{"lang": "fr", "lines": {}}"#,
        r#"{"lang": "fr", "version": "", "lines": {}}"#,
        r#"{"lang": "fr", "version": 7, "lines": {}}"#,
        r#"{"lang": "fr", "version": "v\"1", "lines": {}}"#,
        r#"{"lang": "fr", "version": "v 1", "lines": {}}"#,
        r#"{"lang": "fr", "version": "v\\1", "lines": {}}"#,
        r#"{"lang": "fr", "version": "v1", "lines": []}"#,
        r#"{"lang": "fr", "version": "v1"}"#,
        r#"{"lang": "FR", "version": "v1", "lines": {}}"#,
        long.as_str(),
    ];
    for case in cases {
        let folder = scratch("none");
        let v: Value = serde_json::from_str(case).unwrap();
        assert_eq!(served_words::read(&v, "fr"), None, "{case}");
        assert_eq!(
            served_words::answered(&folder, "fr", 200, case.as_bytes()),
            Outcome::Refused,
            "{case}"
        );
        assert!(!folder.join("words-fr.json").exists(), "{case}");
    }
}

#[test]
fn a_kept_file_that_cant_be_read_or_weighs_too_much_reads_as_none() {
    let folder = scratch("bad-file");
    std::fs::write(folder.join("words-fr.json"), "{not json").unwrap();
    assert_eq!(served_words::load(&folder, "fr"), None);
    let heavy = FR_V7.replace("Accueil", &"x".repeat(served_words::MOST_BYTES));
    std::fs::write(folder.join("words-fr.json"), &heavy).unwrap();
    assert_eq!(served_words::load(&folder, "fr"), None);
    assert_eq!(
        served_words::answered(&folder, "fr", 200, heavy.as_bytes()),
        Outcome::Refused
    );
}

#[test]
fn each_language_keeps_its_own_file_and_its_path_is_escaped() {
    let folder = scratch("langs");
    served_words::answered(&folder, "fr", 200, FR_V7.as_bytes());
    assert_eq!(served_words::load(&folder, "de"), None);
    assert_eq!(
        served_words::request_path("pt-BR"),
        "/v1/app/words?lang=pt-BR"
    );
    assert_eq!(
        served_words::request_path("a&b=c"),
        "/v1/app/words?lang=a%26b%3Dc"
    );
    assert_eq!(served_words::if_none_match(None), None);
}

/// Every case of tafs's shared vector (`vectors/served-words.json`): the served line is shown, or
/// the build's kept, exactly as the case says.
#[test]
fn every_case_of_the_shared_vector_is_shown_or_kept_as_it_says() {
    let root = env!("CARGO_MANIFEST_DIR");
    let vector: Value = serde_json::from_slice(
        &std::fs::read(format!("{root}/../../shared/vectors/served-words.json"))
            .expect("the vector at the pin (tools/sync.sh)"),
    )
    .unwrap();
    let cases = vector["cases"].as_array().unwrap();
    assert!(cases.len() >= 40, "{} cases", cases.len());
    for case in cases {
        let name = case["name"].as_str().unwrap();
        let key = case["key"].as_str().unwrap();
        let mut held = HeldList::default();
        if case["held"].as_bool().unwrap_or(false) {
            held.keys.insert(key.to_string());
        }
        let built = Some(&case["built"]).filter(|b| !b.is_null());
        let verdict = served_words::check(key, &case["served"], built, &held);
        assert_eq!(
            verdict == Verdict::Taken,
            case["use"].as_bool().unwrap(),
            "{name}: {verdict:?}"
        );
    }
}

/// What's compared is what a person could follow, not how it's written: placeholders in another
/// order, the build's domain in another case, and its phone number spaced another way are all
/// the build's own.
#[test]
fn the_builds_own_placeholders_domain_and_phone_written_another_way_are_taken() {
    let none = HeldList::default();
    let check = |built: &str, served: &str| {
        served_words::check("home.x", &json!(served), Some(&json!(built)), &none)
    };
    assert_eq!(check("{a} sent {b}", "{b} was sent by {a}"), Verdict::Taken);
    assert_eq!(check("Visit tafs.bot", "Go to TAFS.Bot"), Verdict::Taken);
    assert_eq!(
        check("Call +33 1 23 45 67 89", "Ring +33 (1) 23-45-67-89"),
        Verdict::Taken
    );
    // And another number, or another domain, isn't.
    assert_eq!(
        check("Call +33 1 23 45 67 89", "Ring +33 1 23 45 67 80"),
        Verdict::NewAddress
    );
    assert_eq!(
        check("Visit tafs.bot", "Visit tafs.biz"),
        Verdict::NewAddress
    );
}

#[test]
fn an_ask_is_due_at_the_first_activation_then_once_an_hour() {
    let at = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_796_979_600);
    let minutes = |m: u64| std::time::Duration::from_secs(m * 60);
    assert!(served_words::due(None, at));
    assert!(!served_words::due(Some(at), at));
    assert!(!served_words::due(Some(at), at + minutes(59)));
    assert!(served_words::due(Some(at), at + minutes(60)));
    // A clock set back never stops the asking.
    assert!(served_words::due(Some(at), at - minutes(5)));
}

#[test]
fn the_open_lays_the_kept_pack_over_the_build_and_never_a_held_key() {
    let root = build("open");
    let kept = scratch("open-kept");
    let built = WordBook::load(&root, "en").unwrap();
    let same = served_words::at_open(built.clone(), &kept, &root);
    assert_eq!(
        same.get("home.hello", &[("name", "Rae")]).unwrap(),
        "Hello Rae"
    );

    let pack = json!({"lang": "en", "version": "v8", "lines": {
        "home.hello": "Hi {name}", "approval.sign": "Sign"
    }});
    assert_eq!(
        served_words::answered(&kept, "en", 200, pack.to_string().as_bytes()),
        Outcome::Kept
    );
    let opened = served_words::at_open(built.clone(), &kept, &root);
    assert_eq!(
        opened.get("home.hello", &[("name", "Rae")]).unwrap(),
        "Hi Rae"
    );
    assert_eq!(opened.line("home.plain").unwrap(), "Your tafs");
    assert_eq!(opened.line("approval.sign").unwrap(), "Approve this Card");
    assert_eq!(
        built.get("home.hello", &[("name", "Rae")]).unwrap(),
        "Hello Rae"
    );
}
