//! Download my data (`design/download-my-data-mockup`, tafs cloud's `data-export-job.ts`, the
//! phones' `DataExport`): one tap asks tafs cloud for one .zip with everything tafs, KIFF and
//! planque keep about the person. tafs cloud builds it; this computer only starts it, reads where
//! it stands and saves it. planque's part is read by tafs cloud with this computer's own
//! signatures, made at the tap: the person's own, and the account's only for an admin.

use serde_json::{Map, Value};

use crate::keys::DeviceKey;

use crate::signin::{refusal, Answer};
use crate::words::{WordBook, WordsError};

/// `GET` where it stands, `POST` to start one.
pub const PATH: &str = "/v1/me/data-export";

/// How often the row reads again while it's preparing, in seconds, as the phones'.
pub const POLL_SECONDS: u32 = 5;

/// KIFF's capability that lets an admin export the account, and sign for planque's account part.
pub const ACCOUNT_EXPORT: &str = "account.export";

/// Where a person's download stands, as tafs cloud says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    None,
    Preparing,
    Ready,
    Failed,
}

/// tafs cloud's answer: its status, when it was asked, its size once ready, and a minute's link
/// that only the person's session gets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub status: Status,
    pub at: Option<String>,
    pub size: Option<u64>,
    pub url: Option<String>,
    pub expires: Option<String>,
}

impl State {
    fn of(status: Status, at: Option<String>) -> State {
        State {
            status,
            at,
            size: None,
            url: None,
            expires: None,
        }
    }
}

/// What a read or a tap said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// No download for this account (a 404: `data_export_off`, or a tafs cloud from before it):
    /// the row stays Export my chats.
    Off,
    State(State),
    /// Why it couldn't be read, in tafs cloud's words or the app's.
    Why(String),
}

/// Whether the account's planque part is signed for too: only for a person KIFF lets export it.
pub fn exports_account(capabilities: &[String]) -> bool {
    capabilities.iter().any(|c| c == ACCOUNT_EXPORT)
}

/// KIFF's whole-account export, which tafs cloud reads with this computer's signature: `GET`, no
/// body.
pub const KIFF_EXPORT_PATH: &str = "/v1/me/export";

/// `kiff_signature`, only for an admin (KIFF's `account.export`): this computer's device key over
/// KIFF's `GET /v1/me/export` with no body (`kiff.request.v1`, `t=…,v1=…`), as Android's from 192.
/// Like planque's read proofs, it's signed with no security key touch: exporting approves nothing,
/// and it's a read KIFF answers to tafs cloud once, never an act. tafs cloud passes it to KIFF as
/// it came; this computer never calls KIFF's export itself. Anyone else gets none, and README.txt
/// says the account's part is exported on kiff.dev.
pub fn kiff_signature(
    key: &DeviceKey,
    tenant: &str,
    exports_account: bool,
    signed_at: &str,
) -> Option<String> {
    if !exports_account || tenant.is_empty() {
        return None;
    }
    let message = crate::passkey::request_v1(tenant, "GET", KIFF_EXPORT_PATH, b"", signed_at);
    Some(format!("t={signed_at},v1={}", key.sign_b64(&message)))
}

/// The tap's body: planque's signatures, each a `Planque-Device-Signature` value
/// (`t=…,v1=…,d=…`), and an admin's `kiff_signature`. With none, an empty object: tafs cloud then
/// leaves planque's part and the account's KIFF part out, and README.txt says so.
pub fn body(mine: Option<&str>, account: Option<&str>, kiff: Option<&str>) -> Vec<u8> {
    let mut signatures = Map::new();
    if let Some(m) = mine.filter(|m| !m.is_empty()) {
        signatures.insert("mine".into(), Value::String(m.into()));
    }
    if let Some(a) = account.filter(|a| !a.is_empty()) {
        signatures.insert("account".into(), Value::String(a.into()));
    }
    let mut body = Map::new();
    if !signatures.is_empty() {
        body.insert("planque_signatures".into(), Value::Object(signatures));
    }
    if let Some(k) = kiff.filter(|k| !k.is_empty()) {
        body.insert("kiff_signature".into(), Value::String(k.into()));
    }
    if body.is_empty() {
        return b"{}".to_vec();
    }
    serde_json::to_vec(&Value::Object(body)).unwrap_or_default()
}

/// What an answer says: off on a 404; where it stands on a JSON object; else why, in the app's
/// plain words for its status.
pub fn read(w: &WordBook, answer: &Answer) -> Read {
    if answer.status == 404 {
        return Read::Off;
    }
    if !(200..300).contains(&answer.status) {
        return Read::Why(refusal(answer, Some(w)).words(w).unwrap_or_default());
    }
    match serde_json::from_slice::<Value>(&answer.body) {
        Ok(v @ Value::Object(_)) => Read::State(state(&v)),
        _ => Read::Why(w.line("error.ours").unwrap_or_default()),
    }
}

/// tafs cloud's status, read strictly where it matters: ready only with a plain https link (a
/// host, no user or password), else it isn't ready to save; an unknown status is none, so the row
/// offers to start again.
pub fn state(answer: &Value) -> State {
    let text = |k: &str| answer.get(k).and_then(Value::as_str).map(str::to_string);
    let at = text("at");
    match answer.get("status").and_then(Value::as_str) {
        Some("preparing") => State::of(Status::Preparing, at),
        Some("failed") => State::of(Status::Failed, at),
        Some("ready") => match text("url").filter(|u| safe_link(u)) {
            Some(url) => State {
                status: Status::Ready,
                at,
                size: answer.get("size").and_then(Value::as_u64),
                url: Some(url),
                expires: text("expires"),
            },
            None => State::of(Status::Failed, at),
        },
        _ => State::of(Status::None, at),
    }
}

/// A link Save may stream from: https, with a host, and no user or password in it.
pub fn safe_link(link: &str) -> bool {
    url::Url::parse(link).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.host_str().is_some()
    })
}

/// The row's line under it for each status, in the shared words; none when there's nothing to
/// say.
pub fn line(w: &WordBook, state: Option<&State>) -> Result<Option<String>, WordsError> {
    let Some(s) = state else { return Ok(None) };
    Ok(match s.status {
        Status::Preparing => Some(w.line("export.download_preparing")?),
        Status::Failed => Some(w.line("export.download_failed")?),
        Status::Ready => {
            let size = s.size.map(|n| size(n, w.language())).unwrap_or_default();
            let ready = w.get("export.download_ready", &[("size", &size)])?;
            Some(ready.trim_end_matches([' ', '·']).to_string())
        }
        Status::None => None,
    })
}

/// Under Ready only: how long the download is kept, and that a new one replaces it.
pub fn kept_line(w: &WordBook, state: Option<&State>) -> Result<Option<String>, WordsError> {
    match state {
        Some(s) if s.status == Status::Ready => Ok(Some(w.line("export.download_kept")?)),
        _ => Ok(None),
    }
}

/// A download's size as the person's own system writes a file's: decimal units (GNOME's Files writes
/// 48,300,000 bytes as "48.3 MB"), in the language's own short units and numbers, as the files list
/// writes a file's size (`files::size`).
pub fn size(bytes: u64, language: &str) -> String {
    crate::files::size(language, i64::try_from(bytes).unwrap_or(i64::MAX))
}

/// The file's name, `tafs-data-{date}.zip`, for the day it was asked on this computer's clock:
/// the person's own day, as the Mac and iPhone name it, not tafs cloud's UTC day.
pub fn file_name(state: &State) -> String {
    file_name_in(state, &chrono::Local)
}

/// The file's name for the day it was asked in `zone`.
pub fn file_name_in<Z: chrono::TimeZone>(state: &State, zone: &Z) -> String
where
    Z::Offset: std::fmt::Display,
{
    state
        .at
        .as_deref()
        .and_then(|at| chrono::DateTime::parse_from_rfc3339(at).ok())
        .map(|at| {
            format!(
                "tafs-data-{}.zip",
                at.with_timezone(zone).format("%Y-%m-%d")
            )
        })
        .unwrap_or_else(|| "tafs-data.zip".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn en() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").expect("run tools/sync.sh first")
    }

    fn answer(status: u16, body: &str) -> Answer {
        Answer {
            status,
            body: body.as_bytes().to_vec(),
        }
    }

    fn st(json: &str) -> State {
        state(&serde_json::from_str(json).unwrap())
    }

    #[test]
    fn each_status_reads_as_tafs_cloud_says_it() {
        assert_eq!(st(r#"{"status":"none"}"#).status, Status::None);
        let p = st(r#"{"status":"preparing","at":"2026-12-08T17:40:00Z"}"#);
        assert_eq!(
            (p.status, p.at.as_deref()),
            (Status::Preparing, Some("2026-12-08T17:40:00Z"))
        );
        assert_eq!(st(r#"{"status":"failed"}"#).status, Status::Failed);
        let r = st(
            r#"{"status":"ready","size":48234496,"url":"https://s.example/x.zip?sig=1","expires":"2026-12-09T17:41:00Z"}"#,
        );
        assert_eq!(r.status, Status::Ready);
        assert_eq!(r.size, Some(48234496));
        assert_eq!(r.url.as_deref(), Some("https://s.example/x.zip?sig=1"));
        assert_eq!(r.expires.as_deref(), Some("2026-12-09T17:41:00Z"));
        // A status this computer doesn't know is none: the tap is offered again.
        assert_eq!(st(r#"{"status":"archived"}"#).status, Status::None);
        assert_eq!(st(r#"{}"#).status, Status::None);
    }

    #[test]
    fn a_link_is_held_as_tafs_cloud_holds_it_whatever_hides_in_it() {
        // tafs cloud's rule (data-export-job.ts): https, a hostname, no username, no password,
        // read as a browser reads a URL. Each row is what tafs cloud says of it.
        for (link, cloud) in [
            ("https://s.example/x.zip", true),
            ("HTTPS://s.example/x.zip", true),
            ("https://@s.example/x.zip", true),
            ("https://:@s.example/x.zip", true),
            ("https://a:b@s.example/x.zip", false),
            // The user hidden behind an encoded @: the host is s.example, the user is not empty.
            ("https://evil.example%40@s.example/x.zip", false),
            // What reads as s.example:443 is a user and a password in front of evil.example.
            ("https://s.example:443@evil.example/x.zip", false),
            // A backslash ends the host, as in a browser: the rest is the path on s.example.
            ("https://s.example\\@evil.example/x.zip", true),
        ] {
            assert_eq!(safe_link(link), cloud, "{link}");
        }
    }

    #[test]
    fn a_ready_with_no_plain_https_link_is_failed() {
        for bad in [
            r#"{"status":"ready"}"#,
            r#"{"status":"ready","url":""}"#,
            r#"{"status":"ready","url":"http://s.example/x.zip"}"#,
            r#"{"status":"ready","url":"https://a:b@s.example/x.zip"}"#,
            r#"{"status":"ready","url":"https://a@s.example/x.zip"}"#,
            r#"{"status":"ready","url":"file:///etc/passwd"}"#,
            r#"{"status":"ready","url":42}"#,
        ] {
            let s = st(bad);
            assert_eq!(s.status, Status::Failed, "{bad}");
            assert_eq!(s.url, None, "{bad}");
        }
        // A size that isn't a whole number of bytes is left out, not the link.
        let s = st(r#"{"status":"ready","url":"https://s.example/x","size":-1}"#);
        assert_eq!((s.status, s.size), (Status::Ready, None));
    }

    #[test]
    fn a_404_keeps_export_my_chats_and_a_refusal_says_why() {
        let w = en();
        assert_eq!(
            read(&w, &answer(404, r#"{"error":"data_export_off"}"#)),
            Read::Off
        );
        assert!(
            matches!(read(&w, &answer(200, r#"{"status":"none"}"#)), Read::State(s) if s.status == Status::None)
        );
        assert!(
            matches!(read(&w, &answer(202, r#"{"status":"preparing"}"#)), Read::State(s) if s.status == Status::Preparing)
        );
        let Read::Why(why) = read(&w, &answer(429, r#"{"error":"rate_limited"}"#)) else {
            panic!("a refusal says why")
        };
        assert_eq!(why, w.line("error.busy").unwrap());
        assert!(matches!(read(&w, &answer(200, "[]")), Read::Why(_)));
        assert!(matches!(read(&w, &answer(200, "not json")), Read::Why(_)));
    }

    #[test]
    fn the_tap_carries_the_proofs_it_has() {
        assert_eq!(body(None, None, None), b"{}");
        assert_eq!(body(Some(""), Some(""), Some("")), b"{}");
        let v: Value = serde_json::from_slice(&body(Some("t=1,v1=a,d=dev"), None, None)).unwrap();
        assert_eq!(v, json!({"planque_signatures": {"mine": "t=1,v1=a,d=dev"}}));
        let v: Value = serde_json::from_slice(&body(Some("m"), Some("a"), None)).unwrap();
        assert_eq!(
            v,
            json!({"planque_signatures": {"mine": "m", "account": "a"}})
        );
        let v: Value = serde_json::from_slice(&body(Some("m"), None, Some("t=3,v1=c"))).unwrap();
        assert_eq!(
            v,
            json!({"planque_signatures": {"mine": "m"}, "kiff_signature": "t=3,v1=c"})
        );
        let v: Value = serde_json::from_slice(&body(None, None, Some("t=3,v1=c"))).unwrap();
        assert_eq!(v, json!({"kiff_signature": "t=3,v1=c"}));
    }

    /// An admin's tap carries this computer's own signature over exactly KIFF's
    /// `GET /v1/me/export`, no body, as `t=…,v1=…` with no device id; a member's carries none.
    #[test]
    fn an_admins_tap_signs_kiffs_whole_account_export_and_a_members_none() {
        use base64::{engine::general_purpose::STANDARD, Engine};
        use p256::ecdsa::{signature::Verifier, DerSignature, VerifyingKey};
        use p256::pkcs8::DecodePublicKey;
        let key = DeviceKey::generate();
        let at = "2026-12-14T12:00:00.000Z";
        let header = kiff_signature(&key, "t_01", true, at).unwrap();
        let (t, sig) = header.split_once(",v1=").unwrap();
        assert_eq!(t, format!("t={at}"));
        assert!(!sig.contains(','), "no device id: {header}");
        let public = VerifyingKey::from_public_key_der(&key.public_spki_der()).unwrap();
        let der = STANDARD.decode(sig).unwrap();
        let sig = DerSignature::try_from(der.as_slice()).unwrap();
        let message = crate::passkey::request_v1("t_01", "GET", "/v1/me/export", b"", at);
        public.verify(&message, &sig).unwrap();
        // Over that message only: another path doesn't verify.
        let other = crate::passkey::request_v1("t_01", "GET", "/v1/me/export/mine", b"", at);
        assert!(public.verify(&other, &sig).is_err());
        assert_eq!(kiff_signature(&key, "t_01", false, at), None);
        assert_eq!(kiff_signature(&key, "", true, at), None);
    }

    #[test]
    fn only_an_admin_signs_for_the_account() {
        assert!(exports_account(&[
            "cards.manage".into(),
            "account.export".into()
        ]));
        assert!(!exports_account(&["cards.manage".into()]));
        assert!(!exports_account(&[]));
        assert!(!exports_account(&["account.export.x".into()]));
    }

    #[test]
    fn the_row_says_where_it_stands_in_the_shared_words() {
        let w = en();
        assert_eq!(line(&w, None).unwrap(), None);
        assert_eq!(
            line(&w, Some(&State::of(Status::None, None))).unwrap(),
            None
        );
        assert_eq!(
            line(&w, Some(&State::of(Status::Preparing, None)))
                .unwrap()
                .as_deref(),
            Some(w.line("export.download_preparing").unwrap().as_str())
        );
        assert_eq!(
            line(&w, Some(&State::of(Status::Failed, None)))
                .unwrap()
                .as_deref(),
            Some(w.line("export.download_failed").unwrap().as_str())
        );
        let mut ready = State::of(Status::Ready, None);
        ready.size = Some(48_300_000);
        assert_eq!(
            line(&w, Some(&ready)).unwrap().as_deref(),
            Some("Ready · 48.3 MB")
        );
        // With no size, the line ends at its word, not at a dangling dot.
        ready.size = None;
        assert_eq!(line(&w, Some(&ready)).unwrap().as_deref(), Some("Ready"));
    }

    #[test]
    fn how_long_it_is_kept_shows_only_when_ready() {
        let w = en();
        assert_eq!(
            kept_line(&w, Some(&State::of(Status::Ready, None))).unwrap(),
            Some(w.line("export.download_kept").unwrap())
        );
        for s in [Status::None, Status::Preparing, Status::Failed] {
            assert_eq!(kept_line(&w, Some(&State::of(s, None))).unwrap(), None);
        }
        assert_eq!(kept_line(&w, None).unwrap(), None);
    }

    #[test]
    fn a_size_reads_as_the_persons_system_writes_a_files() {
        for (bytes, said) in [
            (48_300_000, "48.3 MB"),
            (300_000, "300 kB"),
            (1_000_000, "1 MB"),
            (5_500_000, "5.5 MB"),
            (3_000_000_000, "3 GB"),
            (512, "512 byte"),
        ] {
            assert_eq!(size(bytes, "en"), said, "{bytes}");
        }
        assert_eq!(size(5_500_000, "fr"), "5,5 Mo");
        assert_eq!(size(1_250_000, "de"), "1,3 MB");
    }

    #[test]
    fn the_file_is_named_for_the_local_day_it_was_asked() {
        let paris = chrono_tz::Europe::Paris;
        let la = chrono_tz::America::Los_Angeles;
        // 00:30 in Paris on 12 Dec is still 11 Dec in UTC and in Los Angeles.
        let mut s = State::of(Status::Ready, Some("2026-12-11T23:30:00.000Z".into()));
        assert_eq!(file_name_in(&s, &paris), "tafs-data-2026-12-12.zip");
        assert_eq!(file_name_in(&s, &chrono::Utc), "tafs-data-2026-12-11.zip");
        assert_eq!(file_name_in(&s, &la), "tafs-data-2026-12-11.zip");
        // 17:00 in Los Angeles on 11 Dec is already 12 Dec in UTC.
        s.at = Some("2026-12-12T01:00:00Z".into());
        assert_eq!(file_name_in(&s, &la), "tafs-data-2026-12-11.zip");
        assert_eq!(file_name_in(&s, &paris), "tafs-data-2026-12-12.zip");
        // An offset in the answer doesn't decide the day: the computer's zone does.
        s.at = Some("2026-12-09T00:30:00+02:00".into());
        assert_eq!(file_name_in(&s, &paris), "tafs-data-2026-12-08.zip");
        assert_eq!(
            file_name_in(&s, &chrono_tz::Asia::Tokyo),
            "tafs-data-2026-12-09.zip"
        );
        s.at = Some("soon".into());
        assert_eq!(file_name_in(&s, &paris), "tafs-data.zip");
        s.at = None;
        assert_eq!(file_name(&s), "tafs-data.zip");
    }

    /// Run in a child with `TZ` set, so this sandbox's UTC clock can't hide a UTC name.
    #[test]
    fn the_app_names_it_by_this_computers_zone() {
        if std::env::var_os("TAFS_ZONE_CHILD").is_some() {
            let s = State::of(Status::Ready, Some("2026-12-11T23:30:00Z".into()));
            assert_eq!(file_name(&s), "tafs-data-2026-12-12.zip");
            return;
        }
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "data_export::tests::the_app_names_it_by_this_computers_zone",
            ])
            .env("TAFS_ZONE_CHILD", "1")
            .env("TZ", "Asia/Tokyo")
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success() && out.contains("1 passed"), "{out}");
    }
}
