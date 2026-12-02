//! Plan & usage (`UsageView`, `BalancePanel`, `CreditsPanel`, `TafCreditsView`): tafs cloud's
//! balance and the credits the tafs used, read only, each line in tafs cloud's words
//! (`TafsCloud.Balance`, `Credits`, `TafCredits`). Read as leniently as the iPad's decoders:
//! a part that can't be read is left out, never the read, but for the few fields each requires.

use chrono::{DateTime, FixedOffset};
use serde_json::Value;

use crate::signin::Answer;
use crate::words::{WordBook, WordsError};

/// `GET /v1/usage/balance` on tafs cloud.
pub const BALANCE_PATH: &str = "/v1/usage/balance";

fn text(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_string)
}

/// A string that isn't empty.
fn filled(v: &Value, key: &str) -> Option<String> {
    text(v, key).filter(|t| !t.is_empty())
}

fn int(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(Value::as_i64)
}

fn flag(v: &Value, key: &str) -> Option<bool> {
    v.get(key).and_then(Value::as_bool)
}

/// Raise the limit, as offered (`Balance.Offer`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub words: String,
    /// The limit now, which the raise signs, in `currency`'s smallest unit.
    pub from_cents: Option<i64>,
    /// `from_cents`' currency (ISO 4217), as tafs cloud names it: the app formats it itself.
    pub currency: Option<String>,
}

/// What the store may sell (`Balance.Buy`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Buy {
    pub solo: bool,
    pub packs: bool,
    pub first_month_ready: Option<bool>,
    pub coach: Option<String>,
}

/// `GET /v1/me/usage/credits` at KIFF: its balance, with what each place sells (`can_buy`).
pub const KIFF_CREDITS_PATH: &str = "/v1/me/usage/credits";

/// What kiff.dev's checkout sells this account now, as KIFF says (`can_buy.web` on `GET
/// /v1/me/usage/credits`): Solo, Solo Plus and Max, and credit packs by KIFF's id. Read
/// strictly: only `true` offers a plan, and the packs are only a list of strings, each id in
/// KIFF's shape. The app stores' flags (`can_buy.solo`, `packs`, `tiers`) never stand in for it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WebBuy {
    pub solo: bool,
    pub tiers: bool,
    pub packs: Vec<String>,
}

impl WebBuy {
    /// KIFF's answer to `GET /v1/me/usage/credits`, read leniently: none for a refusal, an
    /// answer that isn't JSON, or one without `can_buy.web` as an object. None sells nothing on
    /// the web, and is never an error shown.
    pub fn from_kiff(answer: &Answer) -> Option<WebBuy> {
        if !(200..300).contains(&answer.status) {
            return None;
        }
        let v: Value = serde_json::from_slice(&answer.body).ok()?;
        v.get("can_buy")
            .filter(|c| c.is_object())?
            .get("web")
            .filter(|w| w.is_object())
            .map(WebBuy::read)
    }

    fn read(v: &Value) -> WebBuy {
        let packs = match v.get("packs") {
            Some(Value::Array(ids)) if ids.iter().all(Value::is_string) => {
                let mut packs: Vec<String> = Vec::new();
                for id in ids.iter().filter_map(Value::as_str) {
                    if pack_id(id) && !packs.iter().any(|p| p == id) {
                        packs.push(id.to_string());
                    }
                }
                packs
            }
            _ => Vec::new(),
        };
        WebBuy {
            solo: flag(v, "solo") == Some(true),
            tiers: flag(v, "tiers") == Some(true),
            packs,
        }
    }
}

/// A credit pack's id in KIFF's shape (`^[a-z0-9-]{1,40}$`): only such an id is ever sent.
pub fn pack_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

impl Buy {
    fn read(v: &Value) -> Option<Buy> {
        if !v.is_object() {
            return None;
        }
        // `true`, or anything set that isn't `false` or null (a list of products), offers it.
        let offered = |k: &str| match v.get(k) {
            Some(Value::Bool(b)) => *b,
            None | Some(Value::Null) => false,
            Some(_) => true,
        };
        Some(Buy {
            solo: offered("solo"),
            packs: offered("packs"),
            first_month_ready: v
                .get("first_month")
                .filter(|f| f.is_object())
                .map(|f| flag(f, "ready").unwrap_or(false)),
            coach: text(v, "coach").filter(|c| !c.trim().is_empty()),
        })
    }
}

/// The balance's line (`Balance.Line`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BalanceLine {
    /// `ok`, `warning` (from 80%) or `waiting`, `ok` when not sent; one the app doesn't know
    /// draws as `ok` (`tone`).
    pub state: String,
    pub why: Option<String>,
    /// 0 to 100, for a bar.
    pub meter_pct: Option<i64>,
    pub words: String,
    pub detail: Option<String>,
    pub warning: Option<String>,
    pub raise: Option<Offer>,
    pub buy: Option<Buy>,
    pub credits_panel: bool,
}

impl BalanceLine {
    fn read(v: &Value) -> Option<BalanceLine> {
        Some(BalanceLine {
            words: text(v, "words")?,
            state: text(v, "state").unwrap_or_else(|| "ok".into()),
            why: text(v, "why"),
            meter_pct: int(v, "meter_pct").map(|p| p.clamp(0, 100)),
            detail: filled(v, "detail"),
            warning: filled(v, "warning"),
            raise: v.get("raise").and_then(|r| {
                Some(Offer {
                    words: text(r, "words")?,
                    from_cents: int(r, "from_cents"),
                    currency: r
                        .get("currency")
                        .and_then(Value::as_str)
                        .filter(|c| crate::money::is_iso_currency(c))
                        .map(str::to_string),
                })
            }),
            buy: v.get("buy").and_then(Buy::read),
            credits_panel: flag(v, "credits_panel").unwrap_or(true),
        })
    }

    /// Waiting: no new run starts until the balance changes.
    pub fn waiting(&self) -> bool {
        self.state == "waiting"
    }
}

/// The account's balance now (`TafsCloud.Balance`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Balance {
    pub balance: BalanceLine,
    pub plan_line: Option<String>,
    pub plan_tone: String,
    pub home_line: Option<String>,
}

impl Balance {
    /// tafs cloud's answer; none when `balance` or its `words` can't be read.
    pub fn read(body: &[u8]) -> Option<Balance> {
        let v: Value = serde_json::from_slice(body).ok()?;
        Some(Balance {
            balance: BalanceLine::read(v.get("balance")?)?,
            plan_line: filled(&v, "plan_line"),
            plan_tone: text(&v, "plan_tone").unwrap_or_else(|| "ok".into()),
            home_line: filled(&v, "home_line"),
        })
    }
}

/// The period a read covers (`Credits.Period`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Period {
    pub start: DateTime<FixedOffset>,
    pub end: DateTime<FixedOffset>,
    pub current: bool,
}

fn date(v: &Value, key: &str) -> Option<DateTime<FixedOffset>> {
    DateTime::parse_from_rfc3339(v.get(key)?.as_str()?).ok()
}

/// One taf's part of the period (`Credits.Taf`); no `taf` for the tafs removed since.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TafLine {
    pub taf: Option<String>,
    pub credits: i64,
    pub runs: i64,
    pub words: String,
}

/// Coach past its fair use (`Credits.Coach`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoachLine {
    pub credits: i64,
    pub runs: i64,
    pub words: String,
}

/// What wasn't counted, and why (`Credits.NotCounted`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotCounted {
    pub runs: i64,
    pub words: String,
    pub lines: Vec<NotCountedLine>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotCountedLine {
    pub why: String,
    pub runs: i64,
    pub words: String,
}

/// The credits the tafs used in a period (`TafsCloud.Credits`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credits {
    pub period: Option<Period>,
    pub credits: i64,
    pub runs: i64,
    pub words: String,
    pub tafs: Vec<TafLine>,
    pub coach: Option<CoachLine>,
    pub not_counted: Option<NotCounted>,
    pub note: Option<String>,
}

/// Each element of a list that can be read; the others left out (`LenientItem`).
fn each<T>(v: &Value, key: &str, read: impl Fn(&Value) -> Option<T>) -> Vec<T> {
    v.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(read).collect())
        .unwrap_or_default()
}

impl Credits {
    /// tafs cloud's answer; none without its `credits` and `words`.
    pub fn read(body: &[u8]) -> Option<Credits> {
        let v: Value = serde_json::from_slice(body).ok()?;
        Some(Credits {
            period: v.get("period").and_then(|p| {
                Some(Period {
                    start: date(p, "start")?,
                    end: date(p, "end")?,
                    current: flag(p, "current").unwrap_or(true),
                })
            }),
            credits: int(&v, "credits")?,
            runs: int(&v, "runs").unwrap_or(0),
            words: text(&v, "words")?,
            tafs: each(&v, "tafs", |t| {
                Some(TafLine {
                    taf: text(t, "taf"),
                    credits: int(t, "credits")?,
                    runs: int(t, "runs")?,
                    words: text(t, "words")?,
                })
            }),
            coach: v.get("coach").and_then(|c| {
                Some(CoachLine {
                    credits: int(c, "credits")?,
                    runs: int(c, "runs")?,
                    words: text(c, "words")?,
                })
            }),
            not_counted: v
                .get("not_counted")
                .filter(|n| n.is_object())
                .map(|n| NotCounted {
                    runs: int(n, "runs").unwrap_or(0),
                    words: text(n, "words").unwrap_or_default(),
                    lines: each(n, "lines", |l| {
                        Some(NotCountedLine {
                            why: text(l, "why")?,
                            runs: int(l, "runs")?,
                            words: text(l, "words")?,
                        })
                    }),
                }),
            note: filled(&v, "note"),
        })
    }

    /// Whether the not-counted panel shows: its words or a line.
    pub fn shows_not_counted(&self) -> Option<&NotCounted> {
        self.not_counted
            .as_ref()
            .filter(|n| !n.words.is_empty() || !n.lines.is_empty())
    }
}

/// One run of a taf's credits (`TafCredits.Run`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub run: String,
    pub at: DateTime<FixedOffset>,
    pub credits: i64,
    pub counted: bool,
    pub why: Option<String>,
    pub words: String,
    pub opens: bool,
}

/// One taf's credits in a period, with its runs, newest first (`TafsCloud.TafCredits`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TafCredits {
    pub credits: i64,
    pub runs: i64,
    pub words: String,
    pub items: Vec<Run>,
    pub next: Option<String>,
}

impl TafCredits {
    pub fn read(body: &[u8]) -> Option<TafCredits> {
        let v: Value = serde_json::from_slice(body).ok()?;
        Some(TafCredits {
            credits: int(&v, "credits")?,
            runs: int(&v, "runs").unwrap_or(0),
            words: text(&v, "words")?,
            items: each(&v, "items", |r| {
                Some(Run {
                    run: text(r, "run")?,
                    at: date(r, "at")?,
                    credits: int(r, "credits")?,
                    counted: flag(r, "counted")?,
                    why: text(r, "why"),
                    words: text(r, "words")?,
                    opens: flag(r, "opens").unwrap_or(false),
                })
            }),
            next: filled(&v, "next"),
        })
    }

    /// The next page added after the runs already read, none twice (`readTafCredits(more:)`).
    pub fn add(&mut self, page: TafCredits) {
        let seen: std::collections::BTreeSet<String> =
            self.items.iter().map(|r| r.run.clone()).collect();
        self.items
            .extend(page.items.into_iter().filter(|r| !seen.contains(&r.run)));
        self.next = page.next;
    }
}

fn escaped(v: &str) -> String {
    url::form_urlencoded::byte_serialize(v.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

/// `GET /v1/usage/credits`, or the period before's.
pub fn credits_path(previous: bool) -> String {
    format!(
        "/v1/usage/credits{}",
        if previous { "?period=previous" } else { "" }
    )
}

/// `GET /v1/usage/credits/tafs/{id}`, with the period before and the page after, each escaped.
pub fn taf_credits_path(taf: &str, previous: bool, after: Option<&str>) -> String {
    let mut query = Vec::new();
    if previous {
        query.push("period=previous".to_string());
    }
    if let Some(a) = after {
        query.push(format!("after={}", escaped(a)));
    }
    let mut p = format!("/v1/usage/credits/tafs/{}", escaped(taf));
    if !query.is_empty() {
        p.push('?');
        p.push_str(&query.join("&"));
    }
    p
}

/// What a tafs cloud read came to: read, none from a tafs cloud without it (404), or why not
/// (`creditsWords`): tafs cloud's own words when it gives them, else "{what} couldn't be read".
pub fn answered<T>(
    w: &WordBook,
    answer: &Answer,
    what: &str,
    read: impl Fn(&[u8]) -> Option<T>,
) -> Result<Option<T>, String> {
    if answer.status == 404 {
        return Ok(None);
    }
    if (200..300).contains(&answer.status) {
        return read(&answer.body)
            .map(Some)
            .ok_or_else(|| crate::signin::plain_words(w, 200).unwrap_or_default());
    }
    let fields: Option<Value> = serde_json::from_slice(&answer.body).ok();
    if let Some(words) = fields.as_ref().and_then(|f| filled(f, "words")) {
        return Err(words);
    }
    let why = crate::signin::refusal(answer, Some(w))
        .words(w)
        .unwrap_or_default();
    Err(w
        .get(
            "common.could_not_read_why",
            &[("what", what), ("why", &why)],
        )
        .unwrap_or(why))
}

/// tafs cloud's tone as a colour (`UsageView.color`): waiting in red, warning in amber, else
/// the calm colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    No,
    Amber,
    Calm,
}

pub fn tone(state: &str) -> Tone {
    match state {
        "waiting" => Tone::No,
        "warning" => Tone::Amber,
        _ => Tone::Calm,
    }
}

/// The sample's balance (`sampleBalance`): Solo, about half the period's credits left.
pub fn sample_balance(w: &WordBook) -> Result<Balance, WordsError> {
    Ok(Balance {
        balance: BalanceLine {
            state: "ok".into(),
            why: None,
            meter_pct: Some(48),
            words: w.line("sample.credits.balance_words")?,
            detail: Some(w.line("sample.credits.balance_detail")?),
            warning: None,
            raise: None,
            buy: None,
            credits_panel: true,
        },
        plan_line: Some(w.line("sample.credits.plan_line")?),
        plan_tone: "ok".into(),
        home_line: None,
    })
}

/// The sample's credits (`sampleCredits`), this period or the one before.
pub fn sample_credits(w: &WordBook, previous: bool) -> Result<Credits, WordsError> {
    let l = |k: &str| w.line(&format!("sample.credits.{k}"));
    let taf = |id: &str, credits, runs, k: &str| -> Result<TafLine, WordsError> {
        Ok(TafLine {
            taf: Some(id.into()),
            credits,
            runs,
            words: l(k)?,
        })
    };
    if previous {
        return Ok(Credits {
            period: None,
            credits: 2310,
            runs: 126,
            words: l("last_period")?,
            tafs: vec![
                taf("sample-support", 1480, 74, "refunds_last")?,
                taf("sample-parcels", 830, 52, "invoices_last")?,
            ],
            coach: None,
            not_counted: None,
            note: Some(l("note")?),
        });
    }
    let line = |why: &str, runs, k: &str| -> Result<NotCountedLine, WordsError> {
        Ok(NotCountedLine {
            why: why.into(),
            runs,
            words: l(k)?,
        })
    };
    Ok(Credits {
        period: None,
        credits: 1240,
        runs: 69,
        words: l("this_period")?,
        tafs: vec![
            taf("sample-support", 820, 41, "refunds_this")?,
            taf("sample-parcels", 420, 28, "invoices_this")?,
        ],
        coach: None,
        not_counted: Some(NotCounted {
            runs: 9,
            words: l("not_counted")?,
            lines: vec![
                line("coach", 6, "not_counted_coach")?,
                line("trial", 2, "not_counted_trials")?,
                line("failed", 1, "not_counted_failed")?,
            ],
        }),
        note: Some(l("note")?),
    })
}

/// Who bills the plan (`KIFFClient.Usage.Billing`): `apple`, `google`, `stripe` (KIFF),
/// `contract`, or none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Billing {
    pub source: String,
    /// After a move from Solo in the App Store to Company: when Solo still renews with Apple.
    pub apple_solo_until: Option<DateTime<FixedOffset>>,
}

/// A pack of credits as KIFF sells it (`Usage.Store.Pack`): only its id and KIFF's line are
/// drawn here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub line: String,
    pub once: bool,
}

/// One of the Solo plans KIFF lists (`Usage.Store.Plan`, `kiff-usage-plans.json`): Solo, Solo
/// Plus, Solo Max, in display order, each in KIFF's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub id: String,
    /// "Solo Plus", as KIFF names it in every language.
    pub name: String,
    /// KIFF's line for it ("3,000 credits a month"), in the reader's language.
    pub line: String,
    /// The plan the account is on, as KIFF says: never the app's own reading.
    pub current: bool,
}

/// What the app sells (`Usage.Store`); its products are the App Store's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Store {
    pub packs: Vec<Pack>,
    /// The Solo plans, read leniently: a row that doesn't read is left out, never the store.
    pub plans: Vec<Plan>,
}

impl Store {
    /// `tiers`: the plans, only when KIFF lists more than Solo (its tiers are on) and marks the
    /// one the account is on; otherwise none.
    pub fn tiers(&self) -> &[Plan] {
        if self.plans.len() > 1 && self.plans.iter().any(|p| p.current) {
            &self.plans
        } else {
            &[]
        }
    }

    /// `offered(firstMonth:)`: the First month pack first, only while it can be bought, then
    /// the packs that can be bought again.
    pub fn offered(&self, first_month: bool) -> Vec<&Pack> {
        let mut listed: Vec<&Pack> = Vec::new();
        if first_month {
            listed.extend(self.packs.iter().find(|p| p.once));
        }
        listed.extend(self.packs.iter().filter(|p| !p.once));
        listed
    }
}

/// A member's request to the account's admins (`KIFFClient.PackRequest`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackRequest {
    pub id: String,
    pub asked_by: String,
    /// `raise` or `pack`; `pack` when KIFF doesn't say.
    pub kind: String,
    pub pack: Option<String>,
    pub reason: String,
    /// open, approved, declined, withdrawn or expired.
    pub status: String,
    pub created_at: DateTime<FixedOffset>,
    pub expires_at: DateTime<FixedOffset>,
    pub note: Option<String>,
}

/// KIFF's usage read for the account (`KIFFClient.Usage`, `GET /v1/me/usage`): its plan, who
/// bills it, the store and members' requests. Every part reads on its own.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KiffUsage {
    /// `solo`, `team` (Company), `company` (an agreement), `internal`, or none.
    pub plan: Option<String>,
    pub billing: Option<Billing>,
    pub store: Option<Store>,
    /// Every open request for someone who manages billing; this person's own otherwise.
    pub requests: Option<Vec<PackRequest>>,
}

/// `GET /v1/me/usage` at KIFF.
pub const KIFF_USAGE_PATH: &str = "/v1/me/usage";

impl KiffUsage {
    /// KIFF's answer: none only when it isn't an object.
    pub fn read(body: &[u8]) -> Option<KiffUsage> {
        let v: Value = serde_json::from_slice(body).ok()?;
        if !v.is_object() {
            return None;
        }
        Some(KiffUsage {
            plan: text(&v, "plan"),
            billing: v.get("billing").filter(|b| b.is_object()).map(|b| Billing {
                source: text(b, "source").unwrap_or_default(),
                apple_solo_until: date(b, "apple_solo_until"),
            }),
            store: v.get("store").and_then(|s| {
                // `solo_product` is required, as on the iPad.
                text(s, "solo_product")?;
                Some(Store {
                    packs: each(s, "packs", |p| {
                        text(p, "apple_product")?;
                        Some(Pack {
                            id: text(p, "id")?,
                            name: text(p, "name")?,
                            line: text(p, "line")?,
                            once: flag(p, "once").unwrap_or(false),
                        })
                    }),
                    plans: each(s, "plans", |p| {
                        Some(Plan {
                            id: text(p, "id")?,
                            name: crate::held::visible(&text(p, "name")?),
                            line: crate::held::visible(&text(p, "line")?),
                            current: flag(p, "current").unwrap_or(false),
                        })
                    }),
                })
            }),
            requests: v.get("requests").and_then(Value::as_array).map(|_| {
                each(&v, "requests", |r| {
                    // `reason` and `note` must be strings when they're there.
                    let optional = |k: &str| match r.get(k) {
                        None | Some(Value::Null) => Some(None),
                        Some(Value::String(t)) => Some(Some(t.clone())),
                        Some(_) => None,
                    };
                    Some(PackRequest {
                        id: text(r, "id")?,
                        asked_by: text(r, "asked_by")?,
                        kind: text(r, "kind").unwrap_or_else(|| "pack".into()),
                        pack: text(r, "pack"),
                        reason: optional("reason")?.unwrap_or_default(),
                        status: text(r, "status")?,
                        created_at: date(r, "created_at")?,
                        expires_at: date(r, "expires_at")?,
                        note: optional("note")?,
                    })
                })
            }),
        })
    }
}

/// `UsageView.billingLine`: who bills the plan, in one line; none when no plan is billed.
pub fn billing_line(w: &WordBook, u: &KiffUsage) -> Result<Option<String>, WordsError> {
    let key = match u.billing.as_ref().map(|b| b.source.as_str()) {
        Some("apple") => "billing.by_apple",
        Some("google") => "billing.by_google_play",
        Some("stripe") => "billing.by_kiff",
        Some("contract") => "billing.by_agreement",
        _ => return Ok(None),
    };
    w.line(key).map(Some)
}

/// `UsageView.soloStillRenews`: after a move to Company, while Solo still renews with Apple.
pub fn solo_still_renews(w: &WordBook, u: &KiffUsage) -> Result<Option<String>, WordsError> {
    let Some(b) = &u.billing else { return Ok(None) };
    let (true, Some(until)) = (b.source == "stripe", b.apple_solo_until) else {
        return Ok(None);
    };
    let day = crate::account_time::day(&until);
    w.get(
        "usage.company_billed_kiff_solo_bought",
        &[("time", &long_date(w.language(), day))],
    )
    .map(Some)
}

/// `UsageView.asks`: what someone who doesn't manage billing asks an admin for: a raise on
/// Company (`team`), a pack on Solo while packs are on sale; nothing on others. `true` is a raise.
pub fn asks(u: &KiffUsage) -> Option<bool> {
    match u.plan.as_deref() {
        Some("team") => Some(true),
        Some("solo") => match &u.store {
            Some(s) if !s.offered(false).is_empty() => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// `UsageView.waiting`: the member's own request still open.
pub fn waiting(u: &KiffUsage, manages_billing: bool) -> Option<&PackRequest> {
    if manages_billing {
        return None;
    }
    u.requests.as_ref()?.iter().find(|r| r.status == "open")
}

/// `UsageView.askedLine`: the member's request while it waits.
pub fn asked_line(w: &WordBook, r: &PackRequest) -> Result<String, WordsError> {
    w.line(if r.kind == "raise" {
        "billing.ask.asked_raise"
    } else {
        "billing.ask.asked_pack"
    })
}

/// `UsageView.lastAnswer`: the member's latest answered request.
pub fn last_answer(
    w: &WordBook,
    u: &KiffUsage,
    manages_billing: bool,
) -> Result<Option<String>, WordsError> {
    if manages_billing {
        return Ok(None);
    }
    let Some(r) = u.requests.as_ref().and_then(|r| r.first()) else {
        return Ok(None);
    };
    let raise = r.kind == "raise";
    Ok(Some(match r.status.as_str() {
        "approved" => w.line(if raise {
            "billing.ask.raised"
        } else {
            "billing.ask.added_pack"
        })?,
        "declined" => match r.note.as_deref() {
            Some(note) if !note.is_empty() => {
                w.get("billing.ask.declined_note", &[("note", note)])?
            }
            _ => w.line("billing.ask.declined")?,
        },
        "expired" => w.line("billing.ask.expired")?,
        _ => return Ok(None),
    }))
}

/// `UsageView.openRequests`: the open requests, for someone who manages billing.
pub fn open_requests(u: &KiffUsage, manages_billing: bool) -> Vec<&PackRequest> {
    if !manages_billing {
        return Vec::new();
    }
    u.requests
        .iter()
        .flatten()
        .filter(|r| r.status == "open")
        .collect()
}

/// `UsageView.packLine`: a pack as KIFF sells it; "a pack of credits" without one, its id
/// capitalised when it isn't on sale.
pub fn pack_line(w: &WordBook, id: Option<&str>, u: &KiffUsage) -> Result<String, WordsError> {
    let Some(id) = id else {
        return w.line("usage.pack_credits");
    };
    Ok(u.store
        .as_ref()
        .and_then(|s| s.packs.iter().find(|p| p.id == id))
        .map(|p| p.line.clone())
        .unwrap_or_else(|| capitalized(id)))
}

/// Swift's `capitalized`: each word's first letter up, the rest down.
fn capitalized(s: &str) -> String {
    let mut out = String::new();
    let mut start = true;
    for c in s.chars() {
        if c.is_alphanumeric() {
            if start {
                out.extend(c.to_uppercase());
            } else {
                out.extend(c.to_lowercase());
            }
            start = false;
        } else {
            out.push(c);
            start = true;
        }
    }
    out
}

/// `UsageView.requestLine`: an open request, as someone who manages billing reads it.
pub fn request_line(w: &WordBook, r: &PackRequest, u: &KiffUsage) -> Result<String, WordsError> {
    if r.kind == "raise" {
        return w.line("billing.ask.someone_raise");
    }
    w.get(
        "billing.ask.someone_pack",
        &[("pack", &pack_line(w, r.pack.as_deref(), u)?)],
    )
}

/// What a member asks for (`askAdmin`), unsigned as the session: a raise, or a pack by its id,
/// with the reason they gave (its first 500 characters, trimmed). None when it asks for nothing.
pub fn ask_request(
    raise: bool,
    pack: Option<&str>,
    reason: &str,
) -> Option<crate::signed::Unsigned> {
    let reason: String = reason.chars().take(500).collect();
    let mut body = serde_json::Map::new();
    body.insert("reason".into(), Value::String(reason.trim().to_string()));
    if raise {
        body.insert("kind".into(), Value::String("raise".into()));
    } else {
        body.insert("pack".into(), Value::String(pack?.to_string()));
    }
    crate::signed::Unsigned::new(
        "POST",
        PACK_REQUESTS_PATH.into(),
        serde_json::to_vec(&body).ok()?,
    )
}

/// `POST /v1/me/pack-requests` at KIFF.
pub const PACK_REQUESTS_PATH: &str = "/v1/me/pack-requests";

/// The member takes their request back (`withdrawRequest`), unsigned as the session.
pub fn withdraw_request(id: &str) -> Option<crate::signed::Unsigned> {
    crate::signed::Unsigned::new(
        "POST",
        format!("{PACK_REQUESTS_PATH}/{}/withdraw", escaped(id)),
        b"{}".to_vec(),
    )
}

/// What the security key's sheet says before Raise the limit's touch: tafs cloud's offer (the new
/// limit, "Raise the limit to €300") and the limit it's raised from ("The spend limit is €200
/// now."), the signed `from_cents` formatted here in the currency tafs cloud names, never a guessed
/// one. None without both: nothing is raised then.
pub fn raise_lines(w: &WordBook, offer: &Offer) -> Result<Option<Vec<String>>, WordsError> {
    let Some(from) = offer
        .from_cents
        .zip(offer.currency.as_deref())
        .and_then(|(c, unit)| {
            crate::money::Money::new(c, Some(unit), crate::money::minor_digits(unit))
        })
    else {
        return Ok(None);
    };
    let amount = from.formatted(w)?;
    Ok(Some(vec![
        offer.words.clone(),
        w.get("usage.raise_limit.from", &[("amount", &amount)])?,
    ]))
}

/// Declining a member's request (`declineRequest`) with the admin's note to them, which the
/// device key signs once the security key checked the person (`device_signed`).
pub fn decline_act(r: &PackRequest, note: &str) -> crate::signed::Act {
    crate::signed::Act::DeclineRequest {
        request: r.id.clone(),
        note: note.trim().to_string(),
    }
}

/// `offeredPacks`: the packs a member may ask for, the First month pack first while tafs cloud
/// says it can be bought.
pub fn offered_packs<'a>(u: &'a KiffUsage, balance: Option<&Balance>) -> Vec<&'a Pack> {
    let first_month = balance
        .and_then(|b| b.balance.buy.as_ref())
        .and_then(|b| b.first_month_ready)
        == Some(true);
    u.store
        .as_ref()
        .map(|s| s.offered(first_month))
        .unwrap_or_default()
}

/// `AskAdminView`'s words: Ask an admin, what asking does (for a raise or a pack), Which pack,
/// Why (optional) and its hint, Ask (Asking… while it's sent), and Cancel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskSheet {
    pub title: String,
    pub line: String,
    pub which_pack: String,
    pub why: String,
    pub hint: String,
    pub ask: String,
    pub asking: String,
    pub cancel: String,
}

pub fn ask_sheet(w: &WordBook, raise: bool) -> Result<AskSheet, WordsError> {
    Ok(AskSheet {
        title: w.line("usage.requests.ask_admin")?,
        line: w.line(if raise {
            "billing.ask.line_raise"
        } else {
            "billing.ask.line_pack"
        })?,
        which_pack: w.line("usage.requests.which_pack")?,
        why: w.line("usage.requests.why_optional")?,
        hint: w.line("billing.what_credits")?,
        ask: w.line("usage.requests.ask")?,
        asking: w.line("usage.requests.asking")?,
        cancel: w.line("common.cancel")?,
    })
}

/// Whether Ask may be tapped: the plan asks for something, a pack is chosen when it's a pack,
/// and nothing is on its way.
pub fn can_ask(raise: Option<bool>, pack: Option<&str>, sending: bool) -> bool {
    match raise {
        None => false,
        Some(true) => !sending,
        Some(false) => pack.is_some() && !sending,
    }
}

/// `DeclineRequestView`'s words: its question, Note (optional) and its hint, Decline (Declining…
/// while it's sent), and Cancel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclineSheet {
    pub title: String,
    pub question: String,
    pub note: String,
    pub hint: String,
    pub decline: String,
    pub cancel: String,
}

pub fn decline_sheet(
    w: &WordBook,
    r: &PackRequest,
    u: &KiffUsage,
) -> Result<DeclineSheet, WordsError> {
    Ok(DeclineSheet {
        title: w.line("coach.approval.decline")?,
        question: if r.kind == "raise" {
            w.line("billing.request.decline_raise_title")?
        } else {
            w.get(
                "billing.request.decline_pack_title",
                &[("pack", &pack_line(w, r.pack.as_deref(), u)?)],
            )?
        },
        note: w.line("usage.requests.note_optional")?,
        hint: w.line("usage.requests.note_hint")?,
        decline: w.line("coach.approval.decline")?,
        cancel: w.line("common.cancel")?,
    })
}

/// Why asking didn't go (`notSent`), or withdrawing didn't (`notWithdrawn`).
pub fn not_sent(w: &WordBook, why: &str) -> Result<String, WordsError> {
    w.get("billing.request.not_sent", &[("why", why)])
}

pub fn not_withdrawn(w: &WordBook, why: &str) -> Result<String, WordsError> {
    w.get("billing.request.not_withdrawn", &[("why", why)])
}

/// `Date.shown(date: .long)`: the long date in each shipped language ("December 31, 2026",
/// "31 décembre 2026").
pub fn long_date(language: &str, day: chrono::NaiveDate) -> String {
    crate::locale::long_date(language, day)
}

/// Where Company (its id `team`) is bought on the web: KIFF's checkout, which signs the person
/// in first.
pub const TEAM_CHECKOUT: &str = "https://kiff.dev/dashboard/checkout";

/// Where a computer buys: Solo and credit packs only in the tafs app on the
/// phone, through its store, and Company on kiff.dev. kiff.dev sells neither Solo nor credit
/// packs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Buying {
    /// "Buy Solo or credits in the tafs app on your phone."
    pub on_phone: String,
    /// The web plan's link (`billing.team_on_web`), to `TEAM_CHECKOUT`.
    pub team: String,
}

/// Shown where the iPad sells (`BalancePanel`'s Buy credits and Solo): signed in with KIFF, when
/// tafs cloud's balance offers packs or Solo. Nothing is bought on this computer.
pub fn buying(w: &WordBook, buy: Option<&Buy>) -> Result<Option<Buying>, WordsError> {
    if !buy.is_some_and(|b| b.packs || b.solo) {
        return Ok(None);
    }
    Ok(Some(Buying {
        on_phone: w.line("billing.buy_on_phone")?,
        team: w.line("billing.team_on_web")?,
    }))
}

/// `POST /v1/me/billing/checkout` at KIFF: its checkout on kiff.dev, as the session.
pub const CHECKOUT_PATH: &str = "/v1/me/billing/checkout";

/// The Solo plans kiff.dev sells, by KIFF's id, with the plan its checkout names: a closed set,
/// and a plan that isn't in it is never sent.
const WEB_PLANS: &[(&str, &str)] = &[("solo", "solo"), ("plus", "solo_plus"), ("max", "solo_max")];

/// `webPlan`: the checkout's plan for a plan KIFF lists; none for any other.
pub fn web_plan(id: &str) -> Option<&'static str> {
    WEB_PLANS
        .iter()
        .find(|(plan, _)| *plan == id)
        .map(|(_, checkout)| *checkout)
}

/// What KIFF's checkout is opened for (`WebCheckout`): each kind writes its own body, and
/// nothing else is ever sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Checkout {
    /// A plan, as the checkout names it (`{"plan": "solo_plus"}`), from the closed set.
    Plan(&'static str),
    /// A credit pack, by KIFF's id (`{"pack": "credits-500"}`), in KIFF's shape.
    Pack(String),
}

impl Checkout {
    /// A Solo plan's checkout; none for a plan kiff.dev doesn't sell.
    pub fn plan(id: &str) -> Option<Checkout> {
        web_plan(id).map(Checkout::Plan)
    }

    /// A credit pack's checkout; none for an id that isn't KIFF's shape.
    pub fn pack(id: &str) -> Option<Checkout> {
        pack_id(id).then(|| Checkout::Pack(id.to_string()))
    }

    /// The body sent, and nothing else.
    pub fn body(&self) -> Vec<u8> {
        let body = match self {
            Checkout::Plan(plan) => serde_json::json!({ "plan": plan }),
            Checkout::Pack(id) => serde_json::json!({ "pack": id }),
        };
        serde_json::to_vec(&body).unwrap_or_default()
    }

    /// The call, as the session, unsigned.
    pub fn call(&self) -> Option<crate::signed::Unsigned> {
        crate::signed::Unsigned::new("POST", CHECKOUT_PATH.to_string(), self.body())
    }
}

/// `soloOnWeb`: Solo on kiff.dev, when KIFF says its checkout sells it (`can_buy.web.solo`,
/// exactly `true`), by KIFF's store's name for it; none when the store doesn't name it or the
/// account is on it, or before KIFF has said. KIFF checks it all again at checkout.
pub fn solo_on_web<'a>(u: &'a KiffUsage, web: Option<&WebBuy>) -> Option<&'a Plan> {
    if !web.is_some_and(|w| w.solo) {
        return None;
    }
    u.store
        .as_ref()?
        .plans
        .iter()
        .find(|p| p.id == "solo" && !p.current && !p.name.trim().is_empty())
}

/// `tiersOnWeb`: Solo Plus and Max on kiff.dev, when KIFF says its checkout sells them
/// (`can_buy.web.tiers`, exactly `true`); KIFF's store gives the list, less the one the account
/// is on. Solo is never among them: it has its own flag.
pub fn tiers_on_web<'a>(u: &'a KiffUsage, web: Option<&WebBuy>) -> Vec<&'a Plan> {
    match (&u.store, web.is_some_and(|w| w.tiers)) {
        (Some(store), true) => store
            .tiers()
            .iter()
            .filter(|p| {
                !p.current
                    && p.id != "solo"
                    && web_plan(&p.id).is_some()
                    && !p.name.trim().is_empty()
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `packsOnWeb`: the credit packs on kiff.dev, each one KIFF's checkout says it sells
/// (`can_buy.web.packs`) that KIFF's store also lists, named as the store names it, in the
/// store's order. Never the First month pack, which is bought once in the app stores.
pub fn packs_on_web<'a>(u: &'a KiffUsage, web: Option<&WebBuy>) -> Vec<&'a Pack> {
    let sold: &[String] = web.map_or(&[], |w| &w.packs);
    match &u.store {
        Some(store) => store
            .packs
            .iter()
            .filter(|p| {
                !p.once && pack_id(&p.id) && sold.contains(&p.id) && !p.name.trim().is_empty()
            })
            .collect(),
        None => Vec::new(),
    }
}

/// "Get Solo Plus on kiff.dev" (`billing.tier_on_web`), with KIFF's name for the plan or pack.
pub fn on_web(w: &WordBook, name: &str) -> Result<String, WordsError> {
    w.get(
        "billing.tier_on_web",
        &[("plan", &crate::held::visible(name))],
    )
}

/// The page opened in the browser: only Stripe's own checkout (`https://checkout.stripe.com/…`,
/// that exact host, its default port, no user in the link); none for any other link.
pub fn stripe_checkout(link: &str) -> Option<String> {
    let url = url::Url::parse(link).ok()?;
    (url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.host_str() == Some("checkout.stripe.com"))
    .then(|| url.to_string())
}

/// Why a checkout didn't open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckoutError {
    /// KIFF refused: its status, its code (`tiers_not_sold`, `billed_by_apple`, …) and its
    /// words, in the person's language, when it sent them.
    Refused {
        status: u16,
        code: String,
        message: Option<String>,
    },
    /// It didn't reach KIFF, or the answer couldn't be read, or its link isn't Stripe's.
    Failed(crate::signin::KiffError),
}

/// KIFF's answer to a checkout: Stripe's page to open, or why not.
pub fn checkout_answer(answer: &Answer) -> Result<String, CheckoutError> {
    let v: Option<Value> = serde_json::from_slice(&answer.body).ok();
    if !(200..300).contains(&answer.status) {
        let said = |k: &str| v.as_ref().and_then(|v| text(v, k));
        return Err(CheckoutError::Refused {
            status: answer.status,
            code: said("error").unwrap_or_default(),
            message: said("message")
                .map(|m| crate::held::visible(&m))
                .filter(|m| !m.trim().is_empty()),
        });
    }
    v.as_ref()
        .and_then(|v| text(v, "url"))
        .and_then(|u| stripe_checkout(&u))
        .ok_or(CheckoutError::Failed(crate::signin::KiffError::Unreadable))
}

/// The line under the plan for a checkout that didn't open: KIFF's own words when it sent them;
/// else "The request didn't go." with the app's line for why, never a code.
pub fn checkout_line(w: &WordBook, e: &CheckoutError) -> Result<String, WordsError> {
    use crate::signin::KiffError;
    let why = match e {
        CheckoutError::Refused {
            message: Some(m), ..
        } => return Ok(m.clone()),
        CheckoutError::Refused { status: 401, .. } => KiffError::Unauthorized.words(w)?,
        CheckoutError::Refused { status, code, .. } => KiffError::Server {
            status: *status,
            message: code.clone(),
        }
        .words(w)?,
        CheckoutError::Failed(e) => e.words(w)?,
    };
    not_sent(w, &why)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_balance_reads_leniently() {
        let b = Balance::read(
            br#"{"balance":{"words":"Solo","meter_pct":140,"detail":"","state":"warning","raise":{"nope":1},"buy":{"solo":["x"],"packs":false,"coach":"  "}},"plan_tone":null}"#,
        )
        .unwrap();
        assert_eq!(b.balance.meter_pct, Some(100));
        assert_eq!(b.balance.detail, None);
        assert_eq!(b.balance.raise, None);
        let buy = b.balance.buy.unwrap();
        assert!(buy.solo && !buy.packs && buy.coach.is_none());
        assert_eq!(b.plan_tone, "ok");
        assert!(b.balance.credits_panel);
        assert_eq!(Balance::read(br#"{"balance":{"state":"ok"}}"#), None);
    }

    #[test]
    fn credits_leave_out_what_cant_be_read() {
        let c = Credits::read(
            br#"{"credits":5,"words":"W","period":{"start":"x","end":"y"},"tafs":[{"taf":"a","credits":1,"runs":1,"words":"A"},{"credits":"bad"}],"not_counted":{"lines":[{"why":"trial","runs":2,"words":"T"},{}]},"note":""}"#,
        )
        .unwrap();
        assert_eq!(c.period, None);
        assert_eq!(c.tafs.len(), 1);
        assert_eq!(c.not_counted.as_ref().unwrap().lines.len(), 1);
        assert!(c.shows_not_counted().is_some());
        assert_eq!(c.note, None);
        assert_eq!(Credits::read(br#"{"words":"W"}"#), None);
    }

    #[test]
    fn a_tafs_runs_add_a_page_once() {
        let page = |runs: &[&str], next: Option<&str>| TafCredits {
            credits: 1,
            runs: 1,
            words: "w".into(),
            items: runs
                .iter()
                .map(|r| Run {
                    run: r.to_string(),
                    at: DateTime::parse_from_rfc3339("2026-11-15T10:00:00Z").unwrap(),
                    credits: 1,
                    counted: true,
                    why: None,
                    words: r.to_string(),
                    opens: false,
                })
                .collect(),
            next: next.map(str::to_string),
        };
        let mut known = page(&["a", "b"], Some("c1"));
        known.add(page(&["b", "c"], None));
        let runs: Vec<_> = known.items.iter().map(|r| r.run.as_str()).collect();
        assert_eq!(runs, ["a", "b", "c"]);
        assert_eq!(known.next, None);
    }

    #[test]
    fn paths_escape_their_parts() {
        assert_eq!(credits_path(true), "/v1/usage/credits?period=previous");
        assert_eq!(
            taf_credits_path("a/b c", true, Some("x&y=z")),
            "/v1/usage/credits/tafs/a%2Fb%20c?period=previous&after=x%26y%3Dz"
        );
        assert_eq!(
            taf_credits_path("t", false, None),
            "/v1/usage/credits/tafs/t"
        );
    }

    #[test]
    fn tones() {
        assert_eq!(tone("waiting"), Tone::No);
        assert_eq!(tone("warning"), Tone::Amber);
        assert_eq!(tone("anything"), Tone::Calm);
    }

    #[test]
    fn kiffs_usage_reads_each_part_alone() {
        let u = KiffUsage::read(
            br#"{"plan":"solo","billing":{"source":"stripe","apple_solo_until":"2026-12-03T10:00:00Z"},"store":{"solo_product":"s","packs":[{"id":"rayo","name":"Rayo","line":"Rayo, 1,000 credits","apple_product":"p"},{"id":"bad"}]},"requests":[{"id":"r1","asked_by":"u","status":"open","created_at":"2026-11-01T00:00:00Z","expires_at":"2026-11-30T00:00:00Z"},{"id":"r2"}]}"#,
        )
        .unwrap();
        assert_eq!(u.store.as_ref().unwrap().packs.len(), 1);
        let requests = u.requests.as_ref().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].kind, "pack");
        assert_eq!(asks(&u), Some(false));
        assert!(waiting(&u, false).is_some() && waiting(&u, true).is_none());
        assert_eq!(open_requests(&u, true).len(), 1);
        assert!(open_requests(&u, false).is_empty());
        // A store without its Solo product isn't read; the rest still is.
        let u = KiffUsage::read(br#"{"plan":"team","store":{"packs":[]},"billing":"x"}"#).unwrap();
        assert_eq!(u.store, None);
        assert_eq!(u.billing, None);
        assert_eq!(asks(&u), Some(true));
        assert_eq!(KiffUsage::read(b"[]"), None);
    }

    #[test]
    fn the_first_month_pack_is_listed_first_and_only_while_offered() {
        let pack = |id: &str, once| Pack {
            id: id.into(),
            name: id.into(),
            line: id.into(),
            once,
        };
        let s = Store {
            packs: vec![pack("a", false), pack("first", true), pack("b", false)],
            ..Store::default()
        };
        let ids = |f| {
            s.offered(f)
                .iter()
                .map(|p| p.id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(true), ["first", "a", "b"]);
        assert_eq!(ids(false), ["a", "b"]);
    }

    #[test]
    fn capitalized_is_swifts() {
        assert_eq!(capitalized("rayo"), "Rayo");
        assert_eq!(capitalized("big-PACK two"), "Big-Pack Two");
    }

    #[test]
    fn long_dates() {
        let d = chrono::NaiveDate::from_ymd_opt(2026, 12, 3).unwrap();
        assert_eq!(long_date("en", d), "December 3, 2026");
        assert_eq!(long_date("fr", d), "3 décembre 2026");
        assert_eq!(long_date("de", d), "3. Dezember 2026");
        assert_eq!(long_date("pt", d), "3 de dezembro de 2026");
        assert_eq!(long_date("pl", d), "3 grudnia 2026");
    }

    #[test]
    fn asking_an_admin_and_withdrawing_are_sent_unsigned() {
        let raise = ask_request(true, None, "  For the month end  ").unwrap();
        assert_eq!(
            (raise.method(), raise.path()),
            ("POST", "/v1/me/pack-requests")
        );
        let body: Value = serde_json::from_slice(raise.body()).unwrap();
        assert_eq!(body["kind"], "raise");
        assert_eq!(body["reason"], "For the month end");
        assert!(body.get("pack").is_none());
        let pack = ask_request(false, Some("rayo"), &"x".repeat(600)).unwrap();
        let body: Value = serde_json::from_slice(pack.body()).unwrap();
        assert_eq!(body["pack"], "rayo");
        assert_eq!(body["reason"].as_str().unwrap().len(), 500);
        assert!(body.get("kind").is_none());
        // A pack request names its pack.
        assert_eq!(ask_request(false, None, ""), None);
        let w = withdraw_request("r 1").unwrap();
        assert_eq!(
            (w.method(), w.path(), w.body()),
            ("POST", "/v1/me/pack-requests/r%201/withdraw", &b"{}"[..])
        );
        assert!(can_ask(Some(true), None, false));
        assert!(!can_ask(Some(true), None, true));
        assert!(!can_ask(Some(false), None, false));
        assert!(can_ask(Some(false), Some("rayo"), false));
        assert!(!can_ask(None, Some("rayo"), false));
    }

    #[test]
    fn raising_and_declining_are_signed() {
        let u = KiffUsage::read(
            br#"{"plan":"solo","store":{"solo_product":"s","packs":[{"id":"rayo","name":"Rayo","line":"Rayo, 1,000 credits","apple_product":"p"}]},"requests":[{"id":"r1","asked_by":"u","kind":"pack","pack":"rayo","status":"open","created_at":"2026-11-01T00:00:00Z","expires_at":"2026-11-30T00:00:00Z"}]}"#,
        )
        .unwrap();
        let r = &u.requests.as_ref().unwrap()[0];
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let d = decline_sheet(&w, r, &u).unwrap();
        assert_eq!(d.question, "Decline the request for Rayo, 1,000 credits?");
        assert_eq!(
            (d.title.as_str(), d.decline.as_str()),
            ("Decline", "Decline")
        );
        for act in [
            decline_act(r, ""),
            crate::signed::Act::RaiseLimit { from_cents: 1 },
        ] {
            let (method, path) = act.route();
            assert!(crate::signed::Unsigned::new(method, path, vec![]).is_none());
        }
        let a = ask_sheet(&w, false).unwrap();
        assert_eq!(a.title, "Ask an admin");
        assert_eq!(a.hint, "What the credits are for");
        assert_eq!(offered_packs(&u, None).len(), 1);
    }

    #[test]
    fn raising_shows_the_new_limit_and_the_one_it_is_raised_from() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let offer = Offer {
            words: "Raise the limit to €300".into(),
            from_cents: Some(20_000),
            currency: Some("EUR".into()),
        };
        assert_eq!(
            raise_lines(&w, &offer).unwrap(),
            Some(vec![
                "Raise the limit to €300".to_string(),
                "The spend limit is €200 now.".to_string()
            ])
        );
        // No limit to raise from: nothing to raise.
        let none = Offer {
            from_cents: None,
            ..offer.clone()
        };
        assert_eq!(raise_lines(&w, &none).unwrap(), None);
        // No currency named: never a guessed one, so nothing to raise.
        let unnamed = Offer {
            currency: None,
            ..offer.clone()
        };
        assert_eq!(raise_lines(&w, &unnamed).unwrap(), None);
        // Each currency at its own decimals: yen has none, dinars three.
        let line = |cents, unit: &str| {
            raise_lines(
                &w,
                &Offer {
                    from_cents: Some(cents),
                    currency: Some(unit.into()),
                    ..offer.clone()
                },
            )
            .unwrap()
            .unwrap()[1]
                .clone()
        };
        assert_eq!(line(20_000, "USD"), "The spend limit is $200 now.");
        assert_eq!(
            line(20_000, "JPY"),
            "The spend limit is JPY\u{a0}20,000 now."
        );
        assert_eq!(
            line(20_500, "KWD"),
            "The spend limit is KWD\u{a0}20.500 now."
        );
        // As tafs cloud sends it, and refused when it isn't a currency code.
        let b = Balance::read(
            br#"{"balance":{"words":"Company","raise":{"words":"Raise the limit to 300 EUR","from_cents":20000,"currency":"EUR"}}}"#,
        )
        .unwrap();
        assert_eq!(
            b.balance.raise.as_ref().and_then(|r| r.currency.as_deref()),
            Some("EUR")
        );
        for bad in [r#""eur""#, r#""EURO""#, "1", "null"] {
            let b = Balance::read(
                format!(r#"{{"balance":{{"words":"Company","raise":{{"words":"R","from_cents":1,"currency":{bad}}}}}}}"#)
                    .as_bytes(),
            )
            .unwrap();
            assert_eq!(b.balance.raise.unwrap().currency, None, "{bad}");
        }
    }

    #[test]
    fn a_computer_says_where_to_buy_never_sells() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let offer = |solo, packs| Buy {
            solo,
            packs,
            ..Buy::default()
        };
        let b = buying(&w, Some(&offer(true, false))).unwrap().unwrap();
        assert_eq!(
            b.on_phone,
            "Buy Solo or credits in the tafs app on your phone."
        );
        // The web plan's link, in the shared words (Company on kiff.dev).
        assert_eq!(b.team, w.line("billing.team_on_web").unwrap());
        assert!(buying(&w, Some(&offer(false, true))).unwrap().is_some());
        // Nothing offered, or no offer at all: no lines.
        assert_eq!(buying(&w, Some(&offer(false, false))).unwrap(), None);
        assert_eq!(buying(&w, None).unwrap(), None);
        assert_eq!(TEAM_CHECKOUT, "https://kiff.dev/dashboard/checkout");
        // Every shipped language has both lines.
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            assert!(
                buying(&w, Some(&offer(true, true))).unwrap().is_some(),
                "{lang}"
            );
        }
    }

    /// A store with Solo, Plus and Max listed, the account on `current` (`none` for no plan),
    /// and the credit packs, the First month one too.
    fn tiered(current: &str) -> KiffUsage {
        let plans: Vec<String> = ["solo", "plus", "max"]
            .iter()
            .map(|id| {
                format!(
                    r#"{{"id":"{id}","name":"N {id}","line":"l","current":{}}}"#,
                    *id == current
                )
            })
            .collect();
        let packs: Vec<String> = [
            ("credits-firstmonth", true),
            ("credits-500", false),
            ("credits-1500", false),
        ]
        .iter()
        .map(|(id, once)| {
            format!(
                r#"{{"id":"{id}","name":"N {id}","line":"l","apple_product":"a","once":{once}}}"#
            )
        })
        .collect();
        let plan = if current == "none" {
            String::new()
        } else {
            r#""plan":"solo","#.to_string()
        };
        let body = format!(
            r#"{{{plan}"store":{{"solo_product":"s","plans":[{}],"packs":[{}]}}}}"#,
            plans.join(","),
            packs.join(",")
        );
        KiffUsage::read(body.as_bytes()).unwrap()
    }

    /// KIFF's answer to `GET /v1/me/usage/credits`, read for what kiff.dev sells.
    fn kiff(status: u16, body: &str) -> Option<WebBuy> {
        WebBuy::from_kiff(&Answer {
            status,
            body: body.as_bytes().to_vec(),
        })
    }

    /// `can_buy` with only `web` set, as given.
    fn web(web: &str) -> WebBuy {
        kiff(200, &format!(r#"{{"can_buy":{{"web":{web}}}}}"#)).unwrap()
    }

    fn contract(name: &str) -> Value {
        let path = format!(
            "{}/../../shared/contracts/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    /// KIFF's answer to `GET /v1/me/usage/credits` with `can_buy.web`: the shared tiers
    /// contract's KIFF side with `web` added, kept with the app's test fixtures.
    fn web_fixture() -> Value {
        let path = format!(
            "{}/../tafs-app/fixtures/kiff-usage-credits-web.json",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn ids<T>(listed: Vec<&T>, id: fn(&T) -> &str) -> Vec<String> {
        listed.iter().map(|p| id(p).to_string()).collect()
    }

    fn plan_ids(listed: Vec<&Plan>) -> Vec<String> {
        ids(listed, |p| &p.id)
    }

    fn pack_ids(listed: Vec<&Pack>) -> Vec<String> {
        ids(listed, |p| &p.id)
    }

    #[test]
    fn the_web_fixture_is_kiffs_credits_answer_with_web_added() {
        let fixture = web_fixture();
        let mut answer = fixture["answer"].clone();
        let web = answer["can_buy"].as_object_mut().unwrap().remove("web");
        assert!(web.is_some_and(|w| w.is_object()));
        assert_eq!(answer, contract("tafs-balance-buy-tiers.json")["kiff"]);
        // The app stores' flags say yes, kiff.dev's say no plan: only kiff.dev's are read.
        let said = kiff(200, &fixture["answer"].to_string()).unwrap();
        assert!(!said.solo && !said.tiers);
        assert_eq!(said.packs, ["credits-500", "credits-1500", "credits-5000"]);
        assert!(solo_on_web(&tiered("none"), Some(&said)).is_none());
        assert!(tiers_on_web(&tiered("solo"), Some(&said)).is_empty());
        assert_eq!(
            pack_ids(packs_on_web(&tiered("solo"), Some(&said))),
            ["credits-500", "credits-1500"]
        );
    }

    #[test]
    fn kiffs_web_word_is_read_leniently_and_anything_else_is_none() {
        let all = r#"{"can_buy":{"solo":false,"web":{"solo":true,"tiers":true,"packs":["credits-500"]}}}"#;
        assert_eq!(
            kiff(200, all),
            Some(WebBuy {
                solo: true,
                tiers: true,
                packs: vec!["credits-500".into()],
            })
        );
        // A refusal, whatever it says: none.
        for status in [401, 403, 404, 409, 500, 503, 302, 199] {
            assert_eq!(kiff(status, all), None, "{status}");
        }
        // The app stores' flags all say yes; with no `can_buy.web`, or one that isn't an
        // object, or an answer that isn't JSON: none.
        for body in [
            r#"{"can_buy":{"solo":true,"tiers":true,"packs":true}}"#,
            r#"{"can_buy":{"solo":true,"tiers":true,"packs":true,"web":null}}"#,
            r#"{"can_buy":{"solo":true,"tiers":true,"packs":true,"web":true}}"#,
            r#"{"can_buy":{"solo":true,"tiers":true,"packs":true,"web":["credits-500"]}}"#,
            r#"{"can_buy":{"solo":true,"tiers":true,"packs":true,"web":"solo"}}"#,
            r#"{"web":{"solo":true,"tiers":true,"packs":["credits-500"]}}"#,
            r#"{"can_buy":null}"#,
            r#"{"can_buy":[{"web":{"solo":true}}]}"#,
            r#"{"can_buy":"web"}"#,
            r#"{}"#,
            r#"[]"#,
            r#"null"#,
            "",
            "<html>",
            r#"{"can_buy":{"web":{"solo":true}"#,
        ] {
            assert_eq!(kiff(200, body), None, "{body}");
        }
        // The shared tiers contract's KIFF side (can_buy.tiers true, no web): none.
        let older = contract("tafs-balance-buy-tiers.json")["kiff"].to_string();
        assert_eq!(kiff(200, &older), None);
    }

    #[test]
    fn nothing_is_offered_on_the_web_without_kiffs_web_word() {
        // KIFF not read yet, its read failed, or it said no web: nothing.
        for u in [tiered("none"), tiered("solo"), tiered("plus")] {
            assert!(solo_on_web(&u, None).is_none());
            assert!(tiers_on_web(&u, None).is_empty());
            assert!(packs_on_web(&u, None).is_empty());
        }
        // An empty `web` sells nothing either.
        let empty = web("{}");
        assert!(solo_on_web(&tiered("none"), Some(&empty)).is_none());
        assert!(tiers_on_web(&tiered("solo"), Some(&empty)).is_empty());
        assert!(packs_on_web(&tiered("solo"), Some(&empty)).is_empty());
        // No store: nothing, whatever web says.
        let all = web(r#"{"solo":true,"tiers":true,"packs":["credits-500"]}"#);
        assert!(solo_on_web(&KiffUsage::default(), Some(&all)).is_none());
        assert!(tiers_on_web(&KiffUsage::default(), Some(&all)).is_empty());
        assert!(packs_on_web(&KiffUsage::default(), Some(&all)).is_empty());
    }

    #[test]
    fn solo_is_offered_on_the_web_only_when_web_solo_is_true() {
        let yes = web(r#"{"solo":true}"#);
        assert_eq!(
            solo_on_web(&tiered("none"), Some(&yes)).map(|p| p.name.clone()),
            Some("N solo".into())
        );
        // On Solo already: not offered.
        assert!(solo_on_web(&tiered("solo"), Some(&yes)).is_none());
        for other in [
            r#"{"solo":false}"#,
            r#"{}"#,
            r#"{"solo":null}"#,
            r#"{"solo":"true"}"#,
            r#"{"solo":1}"#,
            r#"{"solo":{}}"#,
            r#"{"solo":["solo"]}"#,
            r#"{"tiers":true,"packs":["credits-500"]}"#,
        ] {
            assert!(
                solo_on_web(&tiered("none"), Some(&web(other))).is_none(),
                "{other}"
            );
        }
        // KIFF's store doesn't name Solo, or names it with nothing: not shown.
        let unnamed = KiffUsage::read(
            br#"{"store":{"solo_product":"s","plans":[{"id":"solo","name":"  ","line":"l"},{"id":"plus","name":"Solo Plus","line":"l"}]}}"#,
        )
        .unwrap();
        assert!(solo_on_web(&unnamed, Some(&yes)).is_none());
        let unlisted = KiffUsage::read(br#"{"store":{"solo_product":"s"}}"#).unwrap();
        assert!(solo_on_web(&unlisted, Some(&yes)).is_none());
    }

    #[test]
    fn solo_plus_and_max_are_offered_on_the_web_only_when_web_tiers_is_true() {
        let yes = web(r#"{"tiers":true}"#);
        assert_eq!(
            plan_ids(tiers_on_web(&tiered("solo"), Some(&yes))),
            ["plus", "max"]
        );
        // The tier the account is on isn't offered; Solo is never among the tiers.
        assert_eq!(plan_ids(tiers_on_web(&tiered("plus"), Some(&yes))), ["max"]);
        assert_eq!(plan_ids(tiers_on_web(&tiered("max"), Some(&yes))), ["plus"]);
        // KIFF's own plans contract: Plus and Max, named as KIFF names them.
        let plans = contract("kiff-usage-plans.json")["answer"].to_string();
        let u =
            KiffUsage::read(format!(r#"{{"plan":"solo","store":{plans}}}"#).as_bytes()).unwrap();
        let names: Vec<_> = tiers_on_web(&u, Some(&yes))
            .iter()
            .map(|p| p.name.clone())
            .collect();
        assert_eq!(names, ["Solo Plus", "Solo Max"]);
        // Only true offers them.
        for other in [
            r#"{"tiers":false}"#,
            r#"{}"#,
            r#"{"tiers":null}"#,
            r#"{"tiers":"yes"}"#,
            r#"{"tiers":{}}"#,
            r#"{"tiers":1}"#,
            r#"{"tiers":["plus"]}"#,
            r#"{"solo":true,"packs":["credits-500"]}"#,
        ] {
            assert!(
                tiers_on_web(&tiered("solo"), Some(&web(other))).is_empty(),
                "web {other}"
            );
        }
        // While KIFF's tiers are off (Solo alone), or none is marked current: nothing listed.
        let off = KiffUsage::read(
            br#"{"store":{"solo_product":"s","plans":[{"id":"solo","name":"Solo","line":"l","current":true}]}}"#,
        )
        .unwrap();
        assert!(tiers_on_web(&off, Some(&yes)).is_empty());
        let unmarked = KiffUsage::read(
            br#"{"store":{"solo_product":"s","plans":[{"id":"solo","name":"Solo","line":"l"},{"id":"plus","name":"Solo Plus","line":"l"}]}}"#,
        )
        .unwrap();
        assert!(tiers_on_web(&unmarked, Some(&yes)).is_empty());
        // A tier outside the closed set is never listed.
        let ultra = KiffUsage::read(
            br#"{"store":{"solo_product":"s","plans":[{"id":"solo","name":"Solo","line":"l","current":true},{"id":"ultra","name":"Ultra","line":"l"},{"id":"max","name":"Solo Max","line":"l"}]}}"#,
        )
        .unwrap();
        assert_eq!(plan_ids(tiers_on_web(&ultra, Some(&yes))), ["max"]);
    }

    #[test]
    fn packs_are_offered_on_the_web_only_listed_and_in_the_store() {
        let listed = |packs: &str| {
            pack_ids(packs_on_web(
                &tiered("solo"),
                Some(&web(&format!(r#"{{"packs":{packs}}}"#))),
            ))
        };
        assert_eq!(
            listed(r#"["credits-500","credits-1500"]"#),
            ["credits-500", "credits-1500"]
        );
        // In the store's order, each once.
        assert_eq!(
            listed(r#"["credits-1500","credits-500","credits-500"]"#),
            ["credits-500", "credits-1500"]
        );
        assert_eq!(listed(r#"["credits-1500"]"#), ["credits-1500"]);
        // Listed but not in KIFF's store: not shown.
        assert_eq!(listed(r#"["credits-9000","credits-500"]"#), ["credits-500"]);
        // The First month pack never, even listed.
        assert_eq!(
            listed(r#"["credits-firstmonth","credits-500"]"#),
            ["credits-500"]
        );
        // Ids out of KIFF's shape are dropped; anything but a list of strings is none.
        assert_eq!(
            listed(r#"["Credits-1500","credits 500","../x","","credits-500"]"#),
            ["credits-500"]
        );
        for other in [
            r#"[]"#,
            r#"true"#,
            r#"null"#,
            r#""credits-500""#,
            r#"{"credits-500":true}"#,
            r#"["credits-500",7]"#,
            r#"[["credits-500"]]"#,
        ] {
            assert!(listed(other).is_empty(), "packs {other}");
        }
        let long = "a".repeat(41);
        assert!(listed(&format!(r#"["{long}"]"#)).is_empty());
        assert!(pack_id(&"a".repeat(40)) && !pack_id(&long) && !pack_id(""));
        // No packs in web: none, whatever can_buy.packs says.
        let said = kiff(
            200,
            r#"{"can_buy":{"packs":true,"web":{"solo":true,"tiers":true}}}"#,
        );
        assert!(packs_on_web(&tiered("solo"), said.as_ref()).is_empty());
    }

    #[test]
    fn a_plan_or_a_pack_is_checked_out_by_its_body_and_nothing_else() {
        assert_eq!(web_plan("solo"), Some("solo"));
        assert_eq!(web_plan("plus"), Some("solo_plus"));
        assert_eq!(web_plan("max"), Some("solo_max"));
        for other in ["ultra", "team", "company", "Solo", "solo_plus", ""] {
            assert_eq!(web_plan(other), None, "{other}");
            assert_eq!(Checkout::plan(other), None, "{other}");
        }
        for (plan, sent) in [
            ("solo", br#"{"plan":"solo"}"#.as_slice()),
            ("plus", br#"{"plan":"solo_plus"}"#),
            ("max", br#"{"plan":"solo_max"}"#),
        ] {
            let call = Checkout::plan(plan).unwrap().call().unwrap();
            assert_eq!(call.method(), "POST");
            assert_eq!(call.path(), "/v1/me/billing/checkout");
            assert_eq!(call.body(), sent);
        }
        let call = Checkout::pack("credits-500").unwrap().call().unwrap();
        assert_eq!(call.method(), "POST");
        assert_eq!(call.path(), "/v1/me/billing/checkout");
        assert_eq!(call.body(), br#"{"pack":"credits-500"}"#);
        for other in [
            "Credits-500",
            "credits 500",
            "../x",
            "",
            "credits_500",
            "crédits",
            "a\"b",
        ] {
            assert_eq!(Checkout::pack(other), None, "{other}");
        }
        assert_eq!(Checkout::pack(&"a".repeat(41)), None);
        // The button's words, with KIFF's name, in every shipped language.
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        assert_eq!(
            on_web(&w, "Solo Plus").unwrap(),
            "Get Solo Plus on kiff.dev"
        );
        assert_eq!(on_web(&w, "Solo").unwrap(), "Get Solo on kiff.dev");
        assert_eq!(
            on_web(&w, "500 credits").unwrap(),
            "Get 500 credits on kiff.dev"
        );
        assert_eq!(on_web(&w, "a\u{202e}b").unwrap(), "Get ab on kiff.dev");
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            assert!(
                on_web(&w, "Solo Plus").unwrap().contains("Solo Plus"),
                "{lang}"
            );
        }
    }

    #[test]
    fn only_stripes_own_checkout_page_is_opened() {
        let ok = |status, body: &str| Answer {
            status,
            body: body.as_bytes().to_vec(),
        };
        assert_eq!(
            checkout_answer(&ok(
                200,
                r#"{"url":"https://checkout.stripe.com/c/pay/cs_live_1"}"#
            )),
            Ok("https://checkout.stripe.com/c/pay/cs_live_1".into())
        );
        for other in [
            "https://evil.example/pay",
            "http://checkout.stripe.com/c/pay/x",
            "https://checkout.stripe.com.evil.example/x",
            "https://evilcheckout.stripe.com/x",
            "https://stripe.com/x",
            "https://checkout.stripe.com@evil.example/x",
            "https://user@checkout.stripe.com/x",
            "https://user:pw@checkout.stripe.com/x",
            "https://checkout.stripe.com:8443/x",
            "javascript:alert(1)",
            "checkout.stripe.com/x",
            "",
        ] {
            let body = serde_json::json!({ "url": other }).to_string();
            assert_eq!(
                checkout_answer(&ok(200, &body)),
                Err(CheckoutError::Failed(crate::signin::KiffError::Unreadable)),
                "{other}"
            );
        }
        // No link, or no JSON: unreadable, with the app's line.
        for body in [r#"{}"#, r#"{"url":7}"#, "not json"] {
            let e = checkout_answer(&ok(200, body)).unwrap_err();
            assert_eq!(
                e,
                CheckoutError::Failed(crate::signin::KiffError::Unreadable)
            );
        }
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        assert_eq!(
            checkout_line(
                &w,
                &CheckoutError::Failed(crate::signin::KiffError::Unreadable)
            )
            .unwrap(),
            not_sent(&w, &w.line("error.ours").unwrap()).unwrap()
        );
    }

    #[test]
    fn a_refusal_is_kiffs_words_else_the_apps_line_for_its_status() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let refused = |status, body: &str| {
            checkout_answer(&Answer {
                status,
                body: body.as_bytes().to_vec(),
            })
            .unwrap_err()
        };
        let e = refused(
            409,
            r#"{"error":"billed_by_apple","message":"Apple bills this account's plan. Change it there."}"#,
        );
        assert_eq!(
            e,
            CheckoutError::Refused {
                status: 409,
                code: "billed_by_apple".into(),
                message: Some("Apple bills this account's plan. Change it there.".into()),
            }
        );
        assert_eq!(
            checkout_line(&w, &e).unwrap(),
            "Apple bills this account's plan. Change it there."
        );
        // KIFF's words are drawn with no direction mark.
        let marked = refused(409, "{\"error\":\"x\",\"message\":\"a\\u202eb\"}");
        assert_eq!(checkout_line(&w, &marked).unwrap(), "ab");
        // No words: the app's line for the status, never the code.
        let line = |status, key: &str| {
            let said =
                checkout_line(&w, &refused(status, r#"{"error":"tiers_not_sold"}"#)).unwrap();
            assert_eq!(
                said,
                not_sent(&w, &w.line(key).unwrap()).unwrap(),
                "{status}"
            );
            assert!(!said.contains("tiers_not_sold"));
        };
        line(409, "error.changed");
        line(503, "error.down");
        line(403, "error.not_allowed");
        line(401, "error.signed_out");
        line(400, "error.ours");
        // Empty words, or none that read: the same.
        let blank = checkout_line(&w, &refused(409, r#"{"message":"  "}"#)).unwrap();
        assert_eq!(
            blank,
            not_sent(&w, &w.line("error.changed").unwrap()).unwrap()
        );
        let unread = checkout_line(&w, &refused(500, "<html>")).unwrap();
        assert_eq!(
            unread,
            not_sent(&w, &w.line("error.down").unwrap()).unwrap()
        );
        // It didn't reach KIFF.
        assert_eq!(
            checkout_line(
                &w,
                &CheckoutError::Failed(crate::signin::KiffError::Offline)
            )
            .unwrap(),
            not_sent(&w, &w.line("error.offline").unwrap()).unwrap()
        );
    }
}
