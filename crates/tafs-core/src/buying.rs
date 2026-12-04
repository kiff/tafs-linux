//! The account's buying profile, as tafs cloud keeps it (`runtime/src/cloud/buying.ts`,
//! docs/buying.md): who a taf's orders are in the name of, the email shops write to, where orders
//! are delivered (1 to 5 addresses), what invoices say, and where the shop's documents go. Only
//! whoever manages billing reads or changes it (`billing.manage`). It gives no taf anything: each
//! buying taf's Card is drafted from it and signed.

use std::collections::HashSet;

use serde_json::{json, Map, Value};

/// tafs cloud's route: `GET` reads it, `PUT {profile, version}` changes it.
pub const PATH: &str = "/v1/me/buying";
pub const DELIVER_TO_MAX: usize = 5;
const NAME_MAX: usize = 200;
const EMAIL_MAX: usize = 254;
const ADDRESS_FIELD_MAX: usize = 200;
const ADDRESS_REQUIRED: [&str; 4] = ["line1", "postal_code", "city", "country"];
const ADDRESS_OPTIONAL: [&str; 3] = ["name", "line2", "region"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Address {
    pub name: Option<String>,
    pub line1: String,
    pub line2: Option<String>,
    pub postal_code: String,
    pub city: String,
    pub region: Option<String>,
    pub country: String,
}

impl Address {
    pub fn json(&self) -> Value {
        let mut o = Map::new();
        if let Some(n) = &self.name {
            o.insert("name".into(), n.clone().into());
        }
        o.insert("line1".into(), self.line1.clone().into());
        if let Some(l) = &self.line2 {
            o.insert("line2".into(), l.clone().into());
        }
        o.insert("postal_code".into(), self.postal_code.clone().into());
        o.insert("city".into(), self.city.clone().into());
        if let Some(r) = &self.region {
            o.insert("region".into(), r.clone().into());
        }
        o.insert("country".into(), self.country.clone().into());
        Value::Object(o)
    }

    fn of(a: &Value) -> Option<Address> {
        let s = |k: &str| a.get(k).and_then(Value::as_str).map(str::to_owned);
        Some(Address {
            name: s("name"),
            line1: s("line1")?,
            line2: s("line2"),
            postal_code: s("postal_code")?,
            city: s("city")?,
            region: s("region"),
            country: s("country")?,
        })
    }
}

/// Where the shop's documents go: the taf's own Files, a drive folder, an accounting app, or
/// another taf.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Documents {
    Files,
    Drive { connection: String, folder: String },
    Accounting { connection: String },
    Taf { taf: String },
}

impl Documents {
    pub const KINDS: [&'static str; 4] = ["files", "drive", "accounting", "taf"];

    pub fn kind(&self) -> &'static str {
        match self {
            Documents::Files => "files",
            Documents::Drive { .. } => "drive",
            Documents::Accounting { .. } => "accounting",
            Documents::Taf { .. } => "taf",
        }
    }

    pub fn json(&self) -> Value {
        match self {
            Documents::Files => json!({"kind": "files"}),
            Documents::Drive { connection, folder } => {
                json!({"kind": "drive", "connection": connection, "folder": folder})
            }
            Documents::Accounting { connection } => {
                json!({"kind": "accounting", "connection": connection})
            }
            Documents::Taf { taf } => json!({"kind": "taf", "taf": taf}),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invoice {
    pub name: String,
    pub address: Address,
    pub vat_number: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profile {
    pub buyer_name: String,
    pub buyer_email: String,
    pub buyer_phone: Option<String>,
    pub deliver_to: Vec<Address>,
    pub invoice: Option<Invoice>,
    pub documents_to: Documents,
}

impl Profile {
    /// The profile as tafs cloud takes it, optional fields only when given.
    pub fn json(&self) -> Value {
        let mut buyer = json!({"name": self.buyer_name, "email": self.buyer_email});
        if let Some(p) = &self.buyer_phone {
            buyer["phone"] = p.clone().into();
        }
        let mut o = json!({
            "buyer": buyer,
            "deliver_to": self.deliver_to.iter().map(Address::json).collect::<Vec<_>>(),
        });
        if let Some(i) = &self.invoice {
            let mut inv = json!({"name": i.name, "address": i.address.json()});
            if let Some(v) = &i.vat_number {
                inv["vat_number"] = v.clone().into();
            }
            o["invoice"] = inv;
        }
        o["documents_to"] = self.documents_to.json();
        o
    }

    /// `PUT /v1/me/buying {profile, version}`: the change, drafted on the version it was read at.
    pub fn body(&self, version: u64) -> Vec<u8> {
        serde_json::to_vec(&json!({"profile": self.json(), "version": version})).unwrap_or_default()
    }

    /// A kept profile read leniently for the form; one that can't be read is none.
    pub fn of(p: &Value) -> Option<Profile> {
        let b = p.get("buyer")?;
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(str::to_owned);
        let deliver_to = p
            .get("deliver_to")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Address::of).collect())
            .unwrap_or_default();
        let invoice = p.get("invoice").and_then(|i| {
            Some(Invoice {
                name: s(i, "name")?,
                address: Address::of(i.get("address")?)?,
                vat_number: s(i, "vat_number"),
            })
        });
        let d = p.get("documents_to").unwrap_or(&Value::Null);
        let documents_to = match d.get("kind").and_then(Value::as_str) {
            Some("drive") => Documents::Drive {
                connection: s(d, "connection").unwrap_or_default(),
                folder: s(d, "folder").unwrap_or_default(),
            },
            Some("accounting") => Documents::Accounting {
                connection: s(d, "connection").unwrap_or_default(),
            },
            Some("taf") => Documents::Taf {
                taf: s(d, "taf").unwrap_or_default(),
            },
            _ => Documents::Files,
        };
        Some(Profile {
            buyer_name: s(b, "name")?,
            buyer_email: s(b, "email")?,
            buyer_phone: s(b, "phone"),
            deliver_to,
            invoice,
            documents_to,
        })
    }

    /// The profile's own check, for the form before it's sent.
    pub fn check(&self, company: bool, tafs: Option<&HashSet<String>>) -> Option<&'static str> {
        check(&self.json(), company, tafs)
    }
}

/// `GET /v1/me/buying`'s answer, and a 409 `stale` answer's `buying`: the profile as kept (none
/// until the first change), the version a change is drafted on, who changed it last and when.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub profile: Option<Profile>,
    pub version: u64,
    pub by: Option<String>,
    pub at: Option<String>,
}

impl Kept {
    pub fn of(answer: &Value) -> Option<Kept> {
        let b = answer.get("buying")?;
        let s = |k: &str| b.get(k).and_then(Value::as_str).map(str::to_owned);
        Some(Kept {
            version: b.get("version")?.as_u64()?,
            profile: b.get("profile").and_then(Profile::of),
            by: s("by"),
            at: s("at"),
        })
    }
}

/// What tafs cloud answered a change: kept (the profile as it now stands), stale (changed since
/// it was read: read it again), refused with the app's line for why (`buying.error.<code>`), or
/// another refusal in tafs cloud's own words, when it sent any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sent {
    Kept(Box<Kept>),
    Stale,
    Refused(String),
    Failed(Option<String>),
}

/// The codes a change may be refused with that the app has a line for.
pub const CODES: [&str; 11] = [
    "not_a_profile",
    "buyer_name",
    "buyer_email",
    "buyer_phone",
    "deliver_to",
    "invoice",
    "invoice_needed",
    "vat_number",
    "documents_to",
    "documents_files_only",
    "documents_taf",
];

/// tafs cloud's answer to `PUT /v1/me/buying`, by its status and body.
pub fn sent(status: u16, body: &[u8]) -> Sent {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let code = v.get("code").and_then(Value::as_str);
    match status {
        200..=299 => Kept::of(&v).map_or(Sent::Failed(None), |k| Sent::Kept(Box::new(k))),
        409 if code == Some("stale") => Sent::Stale,
        403 => Sent::Refused("buying.error.forbidden".into()),
        400 if code.is_some_and(|c| CODES.contains(&c)) => {
            Sent::Refused(format!("buying.error.{}", code.unwrap_or_default()))
        }
        _ => Sent::Failed(v.get("error").and_then(Value::as_str).map(str::to_owned)),
    }
}

/// tafs cloud's route for what Settings › Buying offers to choose from.
pub const PLACES_PATH: &str = "/v1/me/buying/places";

/// An app connection the shop's documents may go to: its grant id, its name as drawn, and the
/// taf it was made for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub grant: String,
    pub name: String,
    pub taf: String,
}

/// `GET /v1/me/buying/places`, for whoever manages billing: whether the account is a company's,
/// the tafs "another taf" may name (exactly the set the PUT takes), and the app connections a
/// drive or an accounting app may name, by grant id. `connections` is none when tafs cloud
/// couldn't read them, never shown as an account with none. Names draw without hidden code
/// points.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub company: bool,
    pub tafs: Vec<(String, String)>,
    pub connections: Option<Vec<Connection>>,
}

impl Places {
    pub fn of(answer: &Value) -> Option<Places> {
        let p = answer.get("places")?;
        let company = p.get("company")?.as_bool()?;
        let s = |v: &Value, k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .filter(|x| !x.is_empty())
                .map(str::to_owned)
        };
        let mut tafs: Vec<(String, String)> = Vec::new();
        for t in p.get("tafs")?.as_array()? {
            if let Some(id) = s(t, "id") {
                if !tafs.iter().any(|(i, _)| *i == id) {
                    let name = shown(&s(t, "name").unwrap_or_else(|| id.clone()));
                    tafs.push((id, name));
                }
            }
        }
        let connections = p.get("connections").and_then(Value::as_array).map(|cs| {
            let mut out: Vec<Connection> = Vec::new();
            for c in cs {
                if let (Some(grant), Some(name), Some(taf)) =
                    (s(c, "grant"), s(c, "name"), s(c, "taf"))
                {
                    if !out.iter().any(|o| o.grant == grant) {
                        out.push(Connection {
                            grant,
                            name: shown(&name),
                            taf,
                        });
                    }
                }
            }
            out
        });
        Some(Places {
            company,
            tafs,
            connections,
        })
    }

    /// The grant a `kind` place (drive or accounting) sends: the one chosen from the list; with
    /// the list unread (tafs cloud couldn't read the connections), the kept place's, but only for
    /// the kind it was kept as, so a change elsewhere in the form still saves rather than sending
    /// none, and an accounting app's grant never goes as a drive's. A list that was read is the
    /// whole choice: a kept grant no longer on it isn't sent.
    pub fn grant_to_send(
        &self,
        kind: &str,
        chosen: Option<&str>,
        kept: Option<&Documents>,
    ) -> String {
        match (chosen, kept) {
            (Some(c), _) if !c.is_empty() => c.to_string(),
            (
                _,
                Some(
                    k
                    @ (Documents::Drive { connection, .. } | Documents::Accounting { connection }),
                ),
            ) if self.connections.is_none() && k.kind() == kind => connection.clone(),
            _ => String::new(),
        }
    }

    /// The ids the PUT takes for `documents_to: {kind: "taf"}`, for the form's own check.
    pub fn taf_ids(&self) -> HashSet<String> {
        self.tafs.iter().map(|(id, _)| id.clone()).collect()
    }
}

/// A name as drawn: each hidden code point ([`HIDDEN`]) dropped, so none draws reversed or blank.
pub fn shown(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| !has_hidden(c.encode_utf8(&mut [0; 4])))
        .collect();
    let kept = kept.trim();
    if kept.is_empty() && !name.is_empty() {
        "?".into()
    } else {
        kept.into()
    }
}

/// The code points no field may hold, inclusive, as tafs cloud's `HIDDEN` and the pinned
/// `vectors/buying-profile.json` `hidden` list them: every control, format character and line or
/// paragraph separator, but the joiners U+200C and U+200D, plus the characters that draw as
/// nothing.
pub const HIDDEN: [(u32, u32); 30] = [
    (0x0000, 0x001F),
    (0x007F, 0x009F),
    (0x00AD, 0x00AD),
    (0x034F, 0x034F),
    (0x0600, 0x0605),
    (0x061C, 0x061C),
    (0x06DD, 0x06DD),
    (0x070F, 0x070F),
    (0x0890, 0x0891),
    (0x08E2, 0x08E2),
    (0x115F, 0x1160),
    (0x17B4, 0x17B5),
    (0x180B, 0x180F),
    (0x200B, 0x200B),
    (0x200E, 0x200F),
    (0x2028, 0x202E),
    (0x2060, 0x2064),
    (0x2066, 0x206F),
    (0x2800, 0x2800),
    (0x3164, 0x3164),
    (0xFE00, 0xFE0F),
    (0xFEFF, 0xFEFF),
    (0xFFA0, 0xFFA0),
    (0xFFF9, 0xFFFB),
    (0x110BD, 0x110BD),
    (0x110CD, 0x110CD),
    (0x13430, 0x1343F),
    (0x1BCA0, 0x1BCA3),
    (0x1D173, 0x1D17A),
    (0xE0000, 0xE007F),
];

/// Whether text holds a hidden code point ([`HIDDEN`]), the form's `buying.error.hidden`.
pub fn has_hidden(x: &str) -> bool {
    x.chars().any(|c| {
        HIDDEN
            .iter()
            .any(|&(from, to)| (from..=to).contains(&(c as u32)))
    })
}

/// One plain line: not blank, at most `max` characters, no hidden character.
fn line(v: Option<&Value>, max: usize) -> bool {
    matches!(v.and_then(Value::as_str), Some(x) if !x.trim().is_empty() && x.chars().count() <= max && !has_hidden(x))
}

fn only(o: &Map<String, Value>, keys: &[&str]) -> bool {
    o.keys().all(|k| keys.contains(&k.as_str()))
}

/// One address, the same mailbox shape any mail system takes: one @, a dot in the domain, no
/// spaces.
pub fn is_email(v: Option<&Value>) -> bool {
    let Some(x) = v.and_then(Value::as_str) else {
        return false;
    };
    if x.encode_utf16().count() > EMAIL_MAX || has_hidden(x) || x.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((local, domain)) = x.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.contains('@') {
        return false;
    }
    // [^@]+\.[^@]+ : some dot with something on each side.
    domain
        .char_indices()
        .any(|(i, c)| c == '.' && i > 0 && i + 1 < domain.len())
}

/// A phone number as shops and carriers take it: `+`, then 8 to 15 digits (E.164).
pub fn is_phone(v: &Value) -> bool {
    let Some(x) = v.as_str() else { return false };
    let Some(digits) = x.strip_prefix('+') else {
        return false;
    };
    (8..=15).contains(&digits.len())
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !digits.starts_with('0')
}

/// A VAT number's format only: two capital letters, then 2 to 13 letters or digits; CHE and 9
/// digits (and MWST, TVA or IVA) for Switzerland.
pub fn is_vat_number(v: &Value) -> bool {
    let Some(x) = v.as_str() else { return false };
    // Every accepted form is ASCII; anything else is refused before a byte index is taken.
    if !x.is_ascii() {
        return false;
    }
    if let Some(rest) = x.strip_prefix("CHE") {
        let (digits, tail) = rest.split_at(rest.len().min(9));
        if digits.len() == 9
            && digits.bytes().all(|b| b.is_ascii_digit())
            && ["", "MWST", "TVA", "IVA"].contains(&tail)
        {
            return true;
        }
    }
    let b = x.as_bytes();
    b.len() >= 4
        && b.len() <= 15
        && b[..2].iter().all(u8::is_ascii_uppercase)
        && b[2..]
            .iter()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// An address as tafs cloud's `addressOf` takes it: line1, postal_code, city and a two-letter
/// country; name, line2 and region if given.
fn is_address(a: &Value) -> bool {
    let Some(o) = a.as_object() else { return false };
    let all: Vec<&str> = ADDRESS_REQUIRED
        .iter()
        .chain(ADDRESS_OPTIONAL.iter())
        .copied()
        .collect();
    only(o, &all)
        && ADDRESS_REQUIRED
            .iter()
            .all(|k| line(o.get(*k), ADDRESS_FIELD_MAX))
        && o.get("country")
            .and_then(Value::as_str)
            .is_some_and(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()))
        && ADDRESS_OPTIONAL
            .iter()
            .all(|k| o.get(*k).is_none_or(|v| line(Some(v), ADDRESS_FIELD_MAX)))
}

/// The profile a change asks for, checked whole as tafs cloud's `profileOf` checks it, in the
/// same order, so the app says why before sending: the refusal's code (`buying.error.<code>`),
/// or none when it would be kept. `company`: the account is a company's. `tafs`: the account's
/// tafs, for a taf named as the place; none leaves that to tafs cloud.
pub fn check(body: &Value, company: bool, tafs: Option<&HashSet<String>>) -> Option<&'static str> {
    let Some(b) = body.as_object() else {
        return Some("not_a_profile");
    };
    if !only(b, &["buyer", "deliver_to", "invoice", "documents_to"]) {
        return Some("not_a_profile");
    }
    let Some(buyer) = b
        .get("buyer")
        .and_then(Value::as_object)
        .filter(|o| only(o, &["name", "email", "phone"]))
    else {
        return Some("not_a_profile");
    };
    if !line(buyer.get("name"), NAME_MAX) {
        return Some("buyer_name");
    }
    if !is_email(buyer.get("email")) {
        return Some("buyer_email");
    }
    if buyer.get("phone").is_some_and(|p| !is_phone(p)) {
        return Some("buyer_phone");
    }

    let Some(to) = b
        .get("deliver_to")
        .and_then(Value::as_array)
        .filter(|a| (1..=DELIVER_TO_MAX).contains(&a.len()))
    else {
        return Some("deliver_to");
    };
    let mut seen = HashSet::new();
    for a in to {
        if !is_address(a) {
            return Some("deliver_to");
        }
        let mut fields: Vec<String> = a
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or_default()))
            .collect();
        fields.sort();
        if !seen.insert(fields.join("\u{0}")) {
            return Some("deliver_to");
        }
    }

    let mut vat = false;
    match b.get("invoice") {
        Some(i) => {
            let Some(i) = i
                .as_object()
                .filter(|o| only(o, &["name", "address", "vat_number"]))
            else {
                return Some("invoice");
            };
            if !line(i.get("name"), NAME_MAX) || !i.get("address").is_some_and(is_address) {
                return Some("invoice");
            }
            if let Some(v) = i.get("vat_number") {
                if !is_vat_number(v) {
                    return Some("vat_number");
                }
                vat = true;
            }
        }
        None if company => return Some("invoice_needed"),
        None => {}
    }
    if company && !vat {
        return Some("vat_number");
    }

    let Some(d) = b.get("documents_to").and_then(Value::as_object) else {
        return Some("documents_to");
    };
    let kind = d.get("kind").and_then(Value::as_str);
    let want: &[&str] = match kind {
        Some("files") => &[],
        Some("drive") => &["connection", "folder"],
        Some("accounting") => &["connection"],
        Some("taf") => &["taf"],
        _ => return Some("documents_to"),
    };
    if d.keys().any(|k| k != "kind" && !want.contains(&k.as_str()))
        || !want.iter().all(|k| line(d.get(*k), NAME_MAX))
    {
        return Some("documents_to");
    }
    if kind == Some("files") && company {
        return Some("documents_files_only");
    }
    if kind == Some("taf") {
        if let (Some(tafs), Some(taf)) = (tafs, d.get("taf").and_then(Value::as_str)) {
            if !tafs.contains(taf) {
                return Some("documents_taf");
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vectors() -> Value {
        let path = format!(
            "{}/../../shared/vectors/buying-profile.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn tafs(v: &Value) -> HashSet<String> {
        v["tafs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap().to_owned())
            .collect()
    }

    /// Each profile of the pinned vector is kept, or refused with tafs cloud's code.
    #[test]
    fn each_profile_is_kept_or_refused_with_tafs_clouds_code() {
        let v = vectors();
        let tafs = tafs(&v);
        let cases = v["profiles"].as_array().unwrap();
        assert!(!cases.is_empty());
        for c in cases {
            let name = c["name"].as_str().unwrap();
            let company = c["company"].as_bool().unwrap();
            assert_eq!(
                check(&c["body"], company, Some(&tafs)),
                c.get("code").and_then(Value::as_str),
                "{name}"
            );
        }
    }

    /// A kept profile reads back, checks the same, and is sent as it was.
    #[test]
    fn a_kept_profile_reads_back_and_is_sent_as_it_was() {
        let v = vectors();
        let tafs = tafs(&v);
        let mut ran = 0;
        for c in v["profiles"].as_array().unwrap() {
            if c.get("code").is_some() {
                continue;
            }
            let name = c["name"].as_str().unwrap();
            let profile = Profile::of(&c["body"]).unwrap();
            assert_eq!(
                profile.check(c["company"].as_bool().unwrap(), Some(&tafs)),
                None,
                "{name}"
            );
            let sent: Value = serde_json::from_slice(&profile.body(7)).unwrap();
            assert_eq!(sent["version"], 7, "{name}");
            assert_eq!(sent["profile"], c["body"], "{name}");
            ran += 1;
        }
        assert!(ran > 0);
    }

    /// Every code the vector refuses with is one the app has a line for, and each line is in
    /// the pinned words once they carry Buying.
    #[test]
    fn each_code_has_its_line() {
        let v = vectors();
        let root = format!("{}/../../shared/app/strings", env!("CARGO_MANIFEST_DIR"));
        let w = crate::words::WordBook::load(std::path::Path::new(&root), "en").unwrap();
        let words = w.line("buying.title").is_ok();
        for c in v["profiles"].as_array().unwrap() {
            if let Some(code) = c.get("code").and_then(Value::as_str) {
                assert!(CODES.contains(&code), "{code}");
            }
        }
        if words {
            for key in CODES
                .iter()
                .chain(["stale", "forbidden", "hidden"].iter())
                .map(|c| format!("buying.error.{c}"))
            {
                assert!(w.line(&key).is_ok(), "{key}");
            }
        }
    }

    #[test]
    fn the_places_contract_reads_whole_and_a_name_draws_without_hidden_code_points() {
        let path = format!(
            "{}/../../shared/contracts/buying-places.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let places = Places::of(&file["answer"]).unwrap();
        assert_eq!(PLACES_PATH, "/v1/me/buying/places");
        assert!(places.company);
        assert_eq!(
            places.tafs,
            vec![
                ("invoices".to_string(), "Invoices".to_string()),
                ("orders".to_string(), "Orders".to_string())
            ]
        );
        let c = places.connections.as_ref().unwrap();
        assert_eq!(
            c.iter()
                .map(|c| (c.grant.as_str(), c.name.as_str(), c.taf.as_str()))
                .collect::<Vec<_>>(),
            vec![
                ("g_drive1", "Example Drive", "invoices"),
                ("g_books1", "books.example", "invoices")
            ]
        );
        assert_eq!(
            places.taf_ids(),
            ["invoices", "orders"].map(String::from).into()
        );
        // Connections absent: not read, never none; [] is none.
        let absent = Places::of(&json!({"places": {"company": false, "tafs": []}})).unwrap();
        assert_eq!((absent.company, absent.connections), (false, None));
        let none =
            Places::of(&json!({"places": {"company": false, "tafs": [], "connections": []}}))
                .unwrap();
        assert_eq!(none.connections, Some(vec![]));
        assert_eq!(Places::of(&json!({"places": {"tafs": []}})), None);
        // A bidi override or a zero-width space is dropped from a name.
        assert_eq!(shown("Dr\u{202E}ive\u{200B}"), "Drive");
        assert_eq!(shown("\u{200B}"), "?");
        assert_eq!(shown("caf\u{E9} \u{1F600}"), "caf\u{E9} \u{1F600}");
        // An entry missing its grant, name or taf, or a second of the same grant, is left out.
        let odd = Places::of(
            &json!({"places": {"company": true, "tafs": [{"id": "a", "name": "A"}], "connections": [
            {"grant": "g", "name": "N", "taf": "a"}, {"grant": "g", "name": "M", "taf": "a"},
            {"name": "X", "taf": "a"}, {"grant": "h", "taf": "a"}]}}),
        )
        .unwrap();
        assert_eq!(
            odd.connections.unwrap(),
            vec![Connection {
                grant: "g".into(),
                name: "N".into(),
                taf: "a".into()
            }]
        );
    }

    #[test]
    fn a_vat_number_with_a_letter_past_ascii_is_refused_never_a_panic() {
        for x in [
            "CHE12345678\u{c9}",
            "CHE\u{c9}",
            "CHE123456789\u{c9}",
            "DE\u{c9}12345",
            "\u{c9}\u{c9}1234",
        ] {
            assert!(!is_vat_number(&json!(x)), "{x}");
        }
        assert!(is_vat_number(&json!("CHE123456789MWST")));
        assert!(is_vat_number(&json!("DE123456789")));
    }

    #[test]
    fn a_kept_grant_is_sent_while_the_connections_are_unread() {
        let places = |connections| Places {
            company: true,
            tafs: vec![("a".into(), "A".into())],
            connections,
        };
        let unread = places(None);
        let read = places(Some(vec![Connection {
            grant: "g_new".into(),
            name: "Drive".into(),
            taf: "a".into(),
        }]));
        let none = places(Some(vec![]));
        let drive = Documents::Drive {
            connection: "g_kept".into(),
            folder: "Invoices".into(),
        };
        let books = Documents::Accounting {
            connection: "g_books".into(),
        };
        // The same kind, the list unread: the kept grant.
        assert_eq!(unread.grant_to_send("drive", None, Some(&drive)), "g_kept");
        assert_eq!(
            unread.grant_to_send("drive", Some(""), Some(&drive)),
            "g_kept"
        );
        assert_eq!(
            unread.grant_to_send("accounting", None, Some(&books)),
            "g_books"
        );
        // Another kind: none, never the accounting app's grant as a drive's.
        assert_eq!(unread.grant_to_send("drive", None, Some(&books)), "");
        assert_eq!(unread.grant_to_send("accounting", None, Some(&drive)), "");
        assert_eq!(
            unread.grant_to_send("drive", None, Some(&Documents::Files)),
            ""
        );
        assert_eq!(unread.grant_to_send("drive", None, None), "");
        // The list read: only what's chosen from it.
        assert_eq!(
            read.grant_to_send("drive", Some("g_new"), Some(&drive)),
            "g_new"
        );
        assert_eq!(read.grant_to_send("drive", None, Some(&drive)), "");
        assert_eq!(none.grant_to_send("drive", None, Some(&drive)), "");
    }

    #[test]
    fn the_hidden_code_points_are_the_pinned_set() {
        let v = vectors();
        let pinned: Vec<(u32, u32)> = v["hidden"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let h = |i: usize| u32::from_str_radix(r[i].as_str().unwrap(), 16).unwrap();
                (h(0), h(1))
            })
            .collect();
        assert_eq!(pinned, HIDDEN.to_vec());
        for (from, to) in HIDDEN {
            for cp in [from, to] {
                // The surrogate-free ranges: every one is a char.
                let c = char::from_u32(cp).unwrap();
                assert!(has_hidden(&format!("a{c}b")), "{cp:X}");
            }
        }
        assert!(!has_hidden("Ana\u{200D}Lind\u{200C}"));
        assert!(!has_hidden("\u{1F600} caf\u{E9}"));
    }

    #[test]
    fn the_kept_answer_and_the_stale_answer_read_the_same() {
        let none = Kept::of(&json!({"buying": {"version": 0}})).unwrap();
        assert_eq!((none.profile, none.version), (None, 0));
        let v = vectors();
        let body = v["profiles"][0]["body"].clone();
        let stale = json!({"error": "changed", "code": "stale", "buying": {"profile": body, "version": 3, "by": "u1", "at": "2026-12-04T00:00:00Z"}});
        let kept = Kept::of(&stale).unwrap();
        assert_eq!(kept.version, 3);
        assert_eq!(kept.profile.unwrap().buyer_name, "Ana Lind");
        assert_eq!(Kept::of(&json!({"buying": {"version": -1}})), None);
        let kept_body = serde_json::to_vec(&json!({"buying": {"version": 4}})).unwrap();
        assert!(matches!(sent(200, &kept_body), Sent::Kept(k) if k.version == 4));
        assert_eq!(
            sent(409, br#"{"code":"stale","buying":{"version":5}}"#),
            Sent::Stale
        );
        assert_eq!(
            sent(403, b"{}"),
            Sent::Refused("buying.error.forbidden".into())
        );
        assert_eq!(
            sent(400, br#"{"code":"vat_number","error":"x"}"#),
            Sent::Refused("buying.error.vat_number".into())
        );
        assert_eq!(
            sent(400, br#"{"code":"other","error":"why"}"#),
            Sent::Failed(Some("why".into()))
        );
        assert_eq!(sent(502, b"<html>"), Sent::Failed(None));
    }
}
