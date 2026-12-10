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
        json!({ "home.help": "Read [the guide](https://tafs.bot/help)", "home.mail": "Mail HELP@Tafs.bot" }),
    );
    assert_eq!(said["home.help"], Verdict::Taken);
    assert_eq!(said["home.mail"], Verdict::Taken);
    assert_eq!(b.line("home.mail").unwrap(), "Mail HELP@Tafs.bot");
}

#[test]
fn a_held_list_that_cant_be_read_holds_everything() {
    let root = build("held-bad");
    std::fs::write(root.join("held.json"), "{not json").unwrap();
    let (_, said) = serve(&root, json!({ "home.hello": "Hi {name}" }));
    assert_eq!(said["home.hello"], Verdict::Held);
    std::fs::write(root.join("held.json"), r#"{"keys": "home.hello"}"#).unwrap();
    let (_, said) = serve(&root, json!({ "home.mail": "Write to help@tafs.bot" }));
    assert_eq!(said["home.mail"], Verdict::Held);
    std::fs::remove_file(root.join("held.json")).unwrap();
    let (_, said) = serve(&root, json!({ "approval.sign": "Approve the Card" }));
    assert_eq!(
        said["approval.sign"],
        Verdict::Taken,
        "no held.json holds nothing"
    );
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
