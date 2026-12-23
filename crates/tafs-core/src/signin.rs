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
            } if message == "view_only" => w.line("approval.device_can_not_approve_phone"),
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
/// or "KIFF answered 400" when it gave none.
pub fn refusal(answer: &Answer, w: Option<&WordBook>) -> KiffError {
    if answer.status == 401 {
        return KiffError::Unauthorized;
    }
    let fields: Option<Value> = serde_json::from_slice(&answer.body).ok();
    let error = fields
        .as_ref()
        .and_then(|f| f.get("error"))
        .and_then(Value::as_str)
        .map(str::to_string);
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
    KiffError::Server {
        status: answer.status,
        message,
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

/// The device's name in KIFF's list: "tafs on this computer", in the person's language.
pub fn device_name(w: &WordBook) -> Result<String, WordsError> {
    let device = w.line("device.linux")?;
    w.get("pair.device_name", &[("device", &device)])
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
}
