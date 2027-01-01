//! The account a fresh sign-in landed on, held by planque for its person's yes before any connection moves onto it
//! (`fresh_landed` on a grant read alone by its person's own session): the account's name for them to read, the vendor's
//! own id or login that tells it apart, its mode, and the connections that go back to work on it. The yes over it is
//! planque's `connect-landed` (`asks::grant_landed_body`).

use crate::fresh_moves::FreshMove;
use chrono::{DateTime, Utc};
use serde_json::Value;

/// The account's mode as planque names it in the yes: an app with modes says live or test, one it couldn't read is
/// `Unread` and never taken as test, and an app without modes has `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Live,
    Test,
    Unread,
    None,
}

impl Mode {
    fn read(s: &str) -> Option<Mode> {
        match s {
            "live" => Some(Mode::Live),
            "test" => Some(Mode::Test),
            "unread" => Some(Mode::Unread),
            "none" => Some(Mode::None),
            _ => Option::None,
        }
    }

    /// As planque writes it, and as the hash names it.
    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Live => "live",
            Mode::Test => "test",
            Mode::Unread => "unread",
            Mode::None => "none",
        }
    }
}

/// The account a held fresh sign-in landed on, as its person's own session reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Landed {
    /// Its name, for the person to read: "" where planque has none.
    pub account_name: String,
    /// The vendor's own id for it, or its login: what the yes binds, never the name.
    pub vendor_account: String,
    pub mode: Mode,
    /// The connections that go back to work on it, this one first.
    pub list: Vec<FreshMove>,
    /// Whether `list` is planque's whole: an entry with no id leaves it not whole, and nothing is asked over it.
    pub list_whole: bool,
    /// planque's own hash of it, where it could read the list now: none means the yes can't be given, try again. This
    /// computer works its own out from what it drew, and never repeats this one.
    pub served_sha256: Option<String>,
    /// When the hold runs out: past it, a yes moves nothing.
    pub until: Option<DateTime<Utc>>,
}

/// `fresh_landed` as planque serves it. None where there's none, or where what would be bound can't be read: no vendor
/// account, a mode planque doesn't write, or no list. Nothing is asked over what doesn't read.
pub fn read(v: Option<&Value>) -> Option<Landed> {
    let o = v?.as_object()?;
    let text = |k: &str| o.get(k).and_then(Value::as_str).unwrap_or_default();
    let vendor_account = text("vendor_account");
    if vendor_account.is_empty() {
        return None;
    }
    let mode = Mode::read(text("mode"))?;
    let (list, list_whole) = crate::fresh_moves::read(o.get("list"))?;
    Some(Landed {
        account_name: text("account_name").to_owned(),
        vendor_account: vendor_account.to_owned(),
        mode,
        list,
        list_whole,
        served_sha256: Some(text("landed_sha256"))
            .filter(|h| !h.is_empty())
            .map(str::to_owned),
        until: DateTime::parse_from_rfc3339(text("until"))
            .ok()
            .map(|t| t.with_timezone(&Utc)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn served() -> Value {
        json!({"account_name": "Desk test shop", "vendor_account": "acct_1Synthetic0A", "mode": "test",
               "list": [{"id": "grt_a1", "taf": "Office pens buyer"}, {"id": "grt_b2", "taf": ""}],
               "landed_sha256": "29cf201d55058b4621643d8ed8638656fe88543447ef27eb0bebfeac5bf01602",
               "until": "2027-01-01T02:00:00Z"})
    }

    #[test]
    fn the_account_a_sign_in_landed_on_is_read_with_what_binds_it() {
        let l = read(Some(&served())).unwrap();
        assert_eq!(l.vendor_account, "acct_1Synthetic0A");
        assert_eq!(l.account_name, "Desk test shop");
        assert_eq!(l.mode, Mode::Test);
        assert_eq!(l.list.len(), 2);
        assert!(l.list_whole);
        assert_eq!(l.list[1].taf, "");
        assert!(l.served_sha256.is_some());
        assert_eq!(
            l.until.map(|t| t.to_rfc3339()),
            Some("2027-01-01T02:00:00+00:00".to_owned())
        );
        for (m, want) in [
            ("live", Mode::Live),
            ("unread", Mode::Unread),
            ("none", Mode::None),
        ] {
            let mut v = served();
            v["mode"] = json!(m);
            assert_eq!(read(Some(&v)).unwrap().mode, want, "{m}");
            assert_eq!(want.as_str(), m);
        }
    }

    /// Nothing that would be bound is guessed: no vendor account, a mode planque doesn't write (an empty one included,
    /// which is never test), or no list, reads as none; a list with an entry that has no id reads as not whole; a list
    /// planque couldn't read now comes with no hash of its own.
    #[test]
    fn what_would_be_bound_never_reads_in_part() {
        assert!(read(None).is_none());
        assert!(read(Some(&json!("acct_1"))).is_none());
        for (k, bad) in [
            ("vendor_account", json!("")),
            ("vendor_account", json!(null)),
            ("vendor_account", json!(7)),
            ("mode", json!("")),
            ("mode", json!("Test")),
            ("mode", json!(null)),
            ("list", json!(null)),
            ("list", json!({})),
        ] {
            let mut v = served();
            v[k] = bad.clone();
            assert!(read(Some(&v)).is_none(), "{k} = {bad}");
        }
        let mut v = served();
        v["list"] = json!([{"id": "grt_a1", "taf": "x"}, {"taf": "y"}]);
        assert!(!read(Some(&v)).unwrap().list_whole);
        let mut v = served();
        v.as_object_mut().unwrap().remove("landed_sha256");
        v.as_object_mut().unwrap().remove("account_name");
        let l = read(Some(&v)).unwrap();
        assert!(l.served_sha256.is_none() && l.account_name.is_empty());
    }

    /// A held sign-in's grant, read alone as `Grant::read_one` reads it, its digest over what it covers.
    fn held(landed: Value) -> Vec<u8> {
        let mut g = json!({
            "id": "grt_AbCd-_0123456789", "status": "needs_reconnect", "text": "Stripe", "vendor": "Stripe",
            "request": {"server": "mcp.stripe.example", "agent": "refunds", "tools": []},
            "events": [], "reconnect": "fresh", "fresh_landed": landed
        });
        let covered = crate::connections::digest_covers(&g).unwrap();
        g["digest"] = json!(crate::jcs::digest(&covered).unwrap());
        serde_json::to_vec(&g).unwrap()
    }

    #[test]
    fn a_grant_read_alone_carries_the_account_its_sign_in_landed_on() {
        let id = "grt_AbCd-_0123456789";
        let g = crate::connections::Grant::read_one(&held(served()), id).unwrap();
        assert!(g.digest_matches && g.reconnects_fresh());
        assert_eq!(g.fresh_landed.unwrap().vendor_account, "acct_1Synthetic0A");
        let mut no_account = served();
        no_account["vendor_account"] = json!("");
        let g = crate::connections::Grant::read_one(&held(no_account), id).unwrap();
        assert!(g.fresh_landed.is_none());
    }
}
