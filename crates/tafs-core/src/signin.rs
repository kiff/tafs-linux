//! What both ways of signing this computer in share: KIFF's answers and errors, the session it hands
//! over, and how this computer names its key. The ways themselves are `app_signin` (KIFF's page in
//! the browser) and `pairing` (the phone), and each carries the terms version the person ticked.
//!
//! The app does the HTTP, through [`Transport`], so both are tested here without KIFF.

use serde::Deserialize;
use serde_json::{json, Value};

use crate::words::{WordBook, WordsError};

/// KIFF's API (contract §1).
pub const KIFF_API: &str = "https://api.kiff.dev";

/// The platform KIFF records for this computer's key (`ThisDevice.platform`): `linux`.
pub const PLATFORM: &str = "linux";

/// What KIFF records the device as (`ThisDevice.kiffKind`): a computer is `other`.
pub const KIFF_KIND: &str = "other";

/// The session KIFF hands over, whichever way in (`KIFFClient.DeviceToken`): the app token's answer
/// (`app_signin`) and the pairing claim's (`pairing`).
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct DeviceToken {
    pub access_token: String,
    #[serde(default)]
    pub expires_in: i64,
    #[serde(default)]
    pub tenant: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    /// How the session approves (contract §1.1): `view`, `key`, `passkey`, or `device_key`.
    #[serde(default)]
    pub approval_mode: Option<String>,
}

impl std::fmt::Debug for DeviceToken {
    // The token is handed over once and never printed.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DeviceToken")
            .field("tenant", &self.tenant)
            .field("approval_mode", &self.approval_mode)
            .finish_non_exhaustive()
    }
}

/// What can go wrong (`KIFFClient.KIFFError`, the cases sign-in meets).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KiffError {
    AuthorizationPending,
    SlowDown,
    Expired,
    Unauthorized,
    /// KIFF refused: its status and its machine-readable error, never shown as it is.
    Server {
        status: u16,
        message: String,
        /// What it says to the person, in their language (`words`), where it writes any.
        words: Option<String>,
    },
    /// It didn't reach KIFF (the iPad's `URLError`s that `transient` lists).
    Offline,
    /// The answer couldn't be read, or its link isn't KIFF's.
    Unreadable,
}

impl KiffError {
    /// The line the person reads (`errorDescription`, and `PlainError.words` for a refusal).
    pub fn words(&self, w: &WordBook) -> Result<String, WordsError> {
        match self {
            KiffError::AuthorizationPending => w.line("error.sign_in_pending"),
            KiffError::SlowDown => w.line("error.slow_down"),
            KiffError::Expired => w.line("error.sign_in_code_expired"),
            KiffError::Unauthorized => w.line("error.signed_out"),
            // The computer can't approve, whatever its person's role: KIFF says which it is.
            KiffError::Server {
                status: 403,
                message,
                ..
            } if message == "view_only" => w.line("approval.device_can_not_approve_phone"),
            // Written for the person, in their language. `message` is for the code, in English, and never drawn.
            KiffError::Server {
                words: Some(said), ..
            } => Ok(said.clone()),
            KiffError::Server { status, .. } => plain_words(w, *status),
            // Linux has no system line for it, as Windows: the iPad's offline line.
            KiffError::Offline => w.line("error.offline"),
            KiffError::Unreadable => plain_words(w, 200),
        }
    }

    /// Worth asking again while the code lasts (`AppModel.transient`): it didn't reach KIFF, or
    /// KIFF answered 5xx or 429.
    pub fn transient(&self) -> bool {
        match self {
            KiffError::Offline => true,
            KiffError::Server { status, .. } => *status >= 500 || *status == 429,
            _ => false,
        }
    }
}

/// `PlainError.words(status:)`: a refusal in plain words, by its status alone.
pub fn plain_words(w: &WordBook, status: u16) -> Result<String, WordsError> {
    w.line(match status {
        0 => "error.offline",
        401 => "error.youre_signed_out",
        403 => "error.not_allowed",
        409 => "error.changed",
        429 => "error.busy",
        500..=599 => "error.down",
        _ => "error.ours",
    })
}

/// One HTTP answer: its status and body.
#[derive(Debug, Clone)]
pub struct Answer {
    pub status: u16,
    pub body: Vec<u8>,
}

/// The app's HTTP: a JSON POST to KIFF with no session. `Err(Offline)` when it didn't get there.
pub trait Transport {
    fn post(&self, path: &str, body: &[u8]) -> Result<Answer, KiffError>;
}

/// What a refusal says (`send`'s refusal branch): 401 is signed out; otherwise KIFF's `error`,
/// or "KIFF answered 400" when it gave none, and its `words` for the person.
pub fn refusal(answer: &Answer, w: Option<&WordBook>) -> KiffError {
    if answer.status == 401 {
        return KiffError::Unauthorized;
    }
    let fields: Option<Value> = serde_json::from_slice(&answer.body).ok();
    let said = |key: &str| {
        let f = fields.as_ref()?;
        f.get(key)?.as_str().map(str::to_string)
    };
    // KIFF names a refusal in `error`. tafs cloud writes a sentence there and names it in `code`: "this computer can't" is no
    // question of its person's role.
    let error = said("code")
        .filter(|code| code == "view_only")
        .or_else(|| said("error"));
    let message = error.unwrap_or_else(|| {
        w.and_then(|w| {
            w.get(
                "error.kiff_answered",
                &[("status", &answer.status.to_string())],
            )
            .ok()
        })
        .unwrap_or_else(|| format!("KIFF answered {}", answer.status))
    });
    let words = fields
        .as_ref()
        .and_then(|f| f.get("words"))
        .and_then(Value::as_str)
        .map(crate::held::visible)
        .map(|said| said.trim().to_string())
        .filter(|said| crate::held::has_words(said));
    KiffError::Server {
        status: answer.status,
        message,
        words,
    }
}

/// The start's body (`startDeviceSignIn`, contract §1.1). Linux holds no approval key: the
/// session is passkey-only (`"approval": "passkey"`), and its device key is in software, so it
/// says `"key_store": "software"`.
pub fn start_body(device_key_spki_b64: &str, device_name: &str) -> Value {
    json!({
        "public_key": device_key_spki_b64,
        "approval": "passkey",
        "key_store": "software",
        "device_name": device_name,
        "platform": PLATFORM,
        "kind": KIFF_KIND,
    })
}

/// The most KIFF takes of a device's name, in UTF-16 units, as every app counts it.
const NAME_LIMIT: usize = 64;

/// The name this computer goes by at KIFF, "tafs on Reception": it's read on other devices, the phone it asks first of all, so it
/// says the computer's own name (`this_computer`) and never "this computer". With no control character, which KIFF refuses, and no
/// direction mark, which nobody sees. A long name is cut to the room its line leaves, and never the line around it. With no name to
/// read, "tafs on Linux".
pub fn device_name(w: &WordBook, computer: &str) -> Result<String, WordsError> {
    let seen = |s: &str| -> String {
        s.chars()
            .filter(|c| {
                !c.is_control()
                    && !matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}')
            })
            .collect()
    };
    let line =
        |of: &str| Ok::<_, WordsError>(seen(&w.get("pair.device_name_of", &[("name", of)])?));
    let units = |s: &str| s.encode_utf16().count();
    let named = seen(computer);
    let named = match named.trim() {
        "" => "Linux",
        name => name,
    };
    let mut room = NAME_LIMIT.saturating_sub(units(&line("")?));
    let fits: String = named
        .chars()
        .take_while(|c| {
            let left = room.checked_sub(c.len_utf16());
            room = left.unwrap_or_default();
            left.is_some()
        })
        .collect();
    line(fits.trim_end())
}

/// This computer's name: the one its person gave it (`PRETTY_HOSTNAME`, as the system's settings write it), else the system's own.
/// `machine_info` is `/etc/machine-info` as read; empty where there's none.
pub fn this_computer(machine_info: &str, host: &str) -> String {
    machine_info
        .lines()
        .find_map(|l| l.trim().strip_prefix("PRETTY_HOSTNAME="))
        .map(|v| v.trim().trim_matches(['"', '\'']).replace("\\", ""))
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| host.to_string())
}

/// Whether a link may be opened: https, on KIFF's own domain (`kiff.dev` or a host under it),
/// on the default port, with no user in it. Anything else refuses the whole answer.
pub fn is_kiff_link(link: &str) -> bool {
    let Ok(url) = url::Url::parse(link) else {
        return false;
    };
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return false;
    }
    match url.host_str() {
        Some(host) => host == "kiff.dev" || host.ends_with(".kiff.dev"),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: "bad_request" or "The grant is not yours" on the screen of somebody who reads German, where KIFF wrote them a line.
    #[test]
    fn a_refusal_says_kiffs_words_and_never_its_code() {
        let w = WordBook::load(&WordBook::default_root(), "de").unwrap();
        let says = |status: u16, body: &str| {
            let a = Answer {
                status,
                body: body.as_bytes().to_vec(),
            };
            refusal(&a, Some(&w)).words(&w).unwrap()
        };
        let said = r#"{"error":"not_yours","message":"The grant is not yours","words":" Das gehört jemand anderem. "}"#;
        assert_eq!(says(400, said), "Das gehört jemand anderem.");
        assert_eq!(says(409, said), "Das gehört jemand anderem.");
        // None, or none that shows anything: the line for the status.
        let changed = w.line("error.changed").unwrap();
        for words in [
            "",
            r#","words":"""#,
            ",\"words\":\"\u{200B} \"",
            r#","words":{"line":"x"}"#,
        ] {
            let body =
                format!(r#"{{"error":"not_yours","message":"The grant is not yours"{words}}}"#);
            assert_eq!(says(409, &body), changed, "{body}");
        }
        assert_eq!(says(409, "<html>"), changed);
        // Signed out is signed out, and this computer's own line stands before KIFF's.
        assert_eq!(says(401, said), w.line("error.signed_out").unwrap());
        for view_only in [
            r#"{"error":"view_only","words":"Nur ansehen."}"#,
            r#"{"error":"This device only views.","code":"view_only"}"#,
        ] {
            assert_eq!(
                says(403, view_only),
                w.line("approval.device_can_not_approve_phone").unwrap(),
                "{view_only}"
            );
        }
        let role = r#"{"error":"not yours","code":"no_access"}"#;
        assert_eq!(says(403, role), w.line("error.not_allowed").unwrap());
    }

    #[test]
    fn this_computers_key_is_named_as_a_passkey_only_software_key() {
        let body = start_body("KEY", "tafs on this computer");
        assert_eq!(body["platform"], "linux");
        assert_eq!(body["kind"], "other");
        assert_eq!(body["approval"], "passkey");
        assert_eq!(body["key_store"], "software");
        assert!(body.get("approval_public_key").is_none());
    }

    #[test]
    fn only_kiffs_own_https_links_open() {
        assert!(is_kiff_link("https://app.kiff.dev/device?code=A"));
        assert!(is_kiff_link("https://kiff.dev/x"));
        for bad in [
            "http://app.kiff.dev/device",
            "https://evilkiff.dev/device",
            "https://app.kiff.dev.evil.com/",
            "https://user@app.kiff.dev/",
            "https://app.kiff.dev:8443/",
            "file:///etc/passwd",
            "tafs://device",
        ] {
            assert!(!is_kiff_link(bad), "{bad}");
        }
    }

    /// A session is minted only by the two ways that carry the terms version the person ticked: the
    /// app token (`app_signin::Attempt::token_body` takes it) and the pairing claim
    /// (`pairing::Consent`). KIFF's device-code routes record no consent, so nothing here names
    /// them.
    #[test]
    fn no_way_in_goes_round_the_terms_tick() {
        // Its sign-out (`/v1/auth/device/logout`) ends a session, and stays.
        let routes = ["start", "token"].map(|r| ["/v1/auth/device", r].join("/"));
        let root = env!("CARGO_MANIFEST_DIR");
        let mut stack: Vec<std::path::PathBuf> = vec![
            format!("{root}/src").into(),
            format!("{root}/../tafs-app/src").into(),
        ];
        let mut read = 0;
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let code = std::fs::read_to_string(&path).unwrap();
                    for route in &routes {
                        assert!(!code.contains(route), "{route}: {}", path.display());
                    }
                    read += 1;
                }
            }
        }
        assert!(read > 100, "both crates' files were read: {read}");
    }

    /// It's read on the phone, where "this computer" would point at nothing.
    #[test]
    fn a_computer_goes_by_its_own_name() {
        let given = "ICON_NAME=computer-laptop\nPRETTY_HOSTNAME=\"Ana's laptop\"\n";
        assert_eq!(this_computer(given, "ana-hp"), "Ana's laptop");
        for none in [
            "",
            "ICON_NAME=x",
            "PRETTY_HOSTNAME=",
            "PRETTY_HOSTNAME=\"\"",
        ] {
            assert_eq!(this_computer(none, "ana-hp"), "ana-hp", "{none:?}");
        }
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        for (computer, name) in [
            ("Reception", "tafs on Reception"),
            (" \t", "tafs on Linux"),
            ("a\u{7}b ", "tafs on ab"),
            ("\u{202E}ab\u{2069}", "tafs on ab"),
        ] {
            assert_eq!(device_name(&w, computer).unwrap(), name);
        }
    }
}
