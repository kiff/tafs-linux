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

/// The hash the yes over the account names (`landed_sha256`): SHA-256, lowercase hex, of the JCS bytes of
/// `{"account": the vendor's id or login, "list": the list's own hash (`fresh_moves::sha256`), "mode": its mode}`, worked
/// out from what this computer drew, as planque and every phone work it out.
pub fn sha256(l: &Landed) -> Option<String> {
    crate::jcs::digest(&serde_json::json!({
        "account": l.vendor_account,
        "list": crate::fresh_moves::sha256(&l.list),
        "mode": l.mode.as_str(),
    }))
    .ok()
}

/// The yes over the account a held fresh sign-in landed on, handed to the phone: the ask, and what the person reads before
/// it. The phone reads the grant itself and signs over its own read; this computer shows the account and the list, and asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ready {
    /// planque's `connect-landed` on the account's own grant (`asks::grant_landed_path`).
    pub path: String,
    /// Its body: the grant's digest, its profile's hash where it has one, and the landed hash as this computer drew it.
    pub body: Vec<u8>,
    /// What the person reads: the account, its mode and the list, as the hash names them.
    pub landed: Landed,
}

/// None where nothing may be asked: no grant, one planque doesn't mark fresh, or one with no held sign-in; a digest that
/// doesn't match what it covers; a list that's empty or not read whole; a hold past its end at `now`; no account. The hash
/// is worked out here from what's shown, never taken from planque's answer.
pub fn ready(
    grant: Option<&crate::connections::Grant>,
    tenant: &str,
    now: DateTime<Utc>,
) -> Option<Ready> {
    let g = grant?;
    let l = g.fresh_landed.as_ref()?;
    if !g.reconnects_fresh()
        || !g.digest_matches
        || !l.list_whole
        || l.list.is_empty()
        || tenant.is_empty()
    {
        return None;
    }
    if l.until.is_none_or(|until| until <= now) {
        return None;
    }
    let profile = match &g.profile {
        Some(p) => Some(crate::jcs::digest(p).ok()?),
        None => None,
    };
    let body = crate::asks::grant_landed_body(&g.digest, profile.as_deref(), &sha256(l)?)?;
    let path = crate::asks::grant_landed_path(tenant, &g.id);
    crate::asks::grant_approve_askable(&path, tenant, &body).then(|| Ready {
        path,
        body,
        landed: l.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn vectors() -> Value {
        let path = format!(
            "{}/../../shared/vectors/fresh-landed.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// Each shared case, as planque and every app work it out: the list's own hash, then the landed one over it.
    #[test]
    fn hashes_each_shared_case_as_every_app_does() {
        let v = vectors();
        let cases = v["cases"].as_array().unwrap();
        assert!(!cases.is_empty());
        for c in cases {
            let list: Vec<FreshMove> = c["moves"]
                .as_array()
                .unwrap()
                .iter()
                .map(|m| FreshMove {
                    id: m["id"].as_str().unwrap().into(),
                    taf: m["taf"].as_str().unwrap().into(),
                })
                .collect();
            let name = c["name"].as_str().unwrap();
            assert_eq!(
                crate::fresh_moves::sha256(&list),
                c["list_sha256"],
                "{name}"
            );
            let l = Landed {
                account_name: String::new(),
                vendor_account: c["account"].as_str().unwrap().into(),
                mode: Mode::read(c["mode"].as_str().unwrap()).unwrap(),
                list,
                list_whole: true,
                served_sha256: None,
                until: None,
            };
            assert_eq!(sha256(&l).unwrap(), c["sha256"].as_str().unwrap(), "{name}");
        }
    }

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

    fn at(t: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(t).unwrap().with_timezone(&Utc)
    }

    const BEFORE: &str = "2027-01-01T01:50:00Z";

    #[test]
    fn asks_the_yes_over_the_account_it_landed_on_by_the_hash_of_what_it_drew() {
        let id = "grt_AbCd-_0123456789";
        let g = crate::connections::Grant::read_one(&held(served()), id).unwrap();
        let r = ready(Some(&g), "t1", at(BEFORE)).unwrap();
        assert_eq!(
            r.path,
            format!("/v1/accounts/t1/grants/{id}/connect-landed")
        );
        let mine = sha256(&r.landed).unwrap();
        assert_eq!(
            r.body,
            format!(r#"{{"digest":"{}","landed_sha256":"{mine}"}}"#, g.digest).into_bytes()
        );
        // Another account, mode or list is another hash: the yes names this one alone.
        let mut other = r.landed.clone();
        other.vendor_account = "acct_1Synthetic0B".into();
        assert_ne!(sha256(&other).unwrap(), mine);
        let mut other = r.landed.clone();
        other.mode = Mode::Unread;
        assert_ne!(sha256(&other).unwrap(), mine);
        let mut other = r.landed.clone();
        other.list.pop();
        assert_ne!(sha256(&other).unwrap(), mine);
        // The name shown isn't in the hash: two accounts can share one.
        let mut other = r.landed.clone();
        other.account_name = "Another shop".into();
        assert_eq!(sha256(&other).unwrap(), mine);
    }

    /// Nothing is asked over a grant not marked fresh, a digest that doesn't match, no held account, a list empty or not
    /// whole, a hold past its end or with none, another grant's answer, or no account of the session's.
    #[test]
    fn asks_nothing_over_a_hold_that_ended_a_list_not_whole_or_a_grant_that_doesnt_match() {
        let id = "grt_AbCd-_0123456789";
        let read = |v: Value| crate::connections::Grant::read_one(&held(v), id).unwrap();
        let g = read(served());
        assert!(ready(Some(&g), "t1", at(BEFORE)).is_some());
        assert!(ready(None, "t1", at(BEFORE)).is_none());
        assert!(ready(Some(&g), "", at(BEFORE)).is_none());
        assert!(ready(Some(&g), "t1", at("2027-01-01T02:00:00Z")).is_none());
        assert!(ready(Some(&g), "t1", at("2027-01-01T02:00:01Z")).is_none());
        let mut v = served();
        v.as_object_mut().unwrap().remove("until");
        assert!(ready(Some(&read(v)), "t1", at(BEFORE)).is_none());
        let mut v = served();
        v["list"] = json!([]);
        assert!(ready(Some(&read(v)), "t1", at(BEFORE)).is_none());
        let mut v = served();
        v["list"] = json!([{"id": id, "taf": "x"}, {"taf": "y"}]);
        assert!(ready(Some(&read(v)), "t1", at(BEFORE)).is_none());
        let mut g2 = g.clone();
        g2.reconnect = None;
        assert!(ready(Some(&g2), "t1", at(BEFORE)).is_none());
        let mut g2 = g.clone();
        g2.digest_matches = false;
        assert!(ready(Some(&g2), "t1", at(BEFORE)).is_none());
        let mut g2 = g.clone();
        g2.fresh_landed = None;
        assert!(ready(Some(&g2), "t1", at(BEFORE)).is_none());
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
