//! What kiff.dev sells the account, read from KIFF (`GET /v1/offering?channel=web`), and Choose a
//! plan's single list drawn from it (`vectors/plan-cards.json`): one column of plan cards, then
//! the credit packs. Every figure is KIFF's; the app computes none. The price per 1,000, the bar,
//! the badge and `featured` are read but never drawn. An item draws a Buy only as the shared rule says (`Offering::draw`, the same one
//! kiff/tafs's `vectors/offering-buy.json` walks): with KIFF's `buy`, a `product`, and not
//! current; a plan also not while another channel bills the account's plan, and never where it
//! would replace one, since checkout on kiff.dev doesn't change plans.

use serde_json::Value;

use crate::signin::Answer;
use crate::usage::{pack_id, plan_id, Upgrade};
use crate::words::{WordBook, WordsError};

/// `GET /v1/offering?channel=web` at KIFF, as the session.
pub const PATH: &str = "/v1/offering?channel=web";

/// What an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plan,
    Pack,
}

/// Its price on the web, as KIFF wrote it (`price`): never computed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Price {
    pub cents: i64,
    pub currency: String,
    /// "€49", in the reader's language.
    pub text: String,
    /// "€16.33", the price per 1,000 credits.
    pub per_thousand: Option<String>,
    /// `vat` is `included`.
    pub vat_included: bool,
}

/// A plan or a pack (`items[]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub who: Option<String>,
    /// "3,000 credits a month".
    pub line: Option<String>,
    /// The bar's length, as KIFF says (Max's 12,000 is 100).
    pub bar_pct: Option<u8>,
    /// What you get, in KIFF's words.
    pub included: Vec<String>,
    pub price: Option<Price>,
    pub current: bool,
    pub badge: Option<String>,
    pub featured: bool,
    /// `buy` is exactly `true`: KIFF says this account can buy it here now.
    pub buy: bool,
    /// The store's or kiff.dev's product it is bought as (`kiff_solo_plus_monthly`); an item
    /// without one draws no Buy.
    pub product: Option<String>,
    /// `change` (`upgrade`, `downgrade`): a plan that would replace the account's plan.
    pub change: Option<String>,
    /// A plan's `scheduled` is exactly `true`: the account moves to it at the renewal (a
    /// downgrade chosen in the period), as KIFF read it from the store's own record.
    pub scheduled: bool,
    /// A plan's `scheduled_line`, KIFF's words for when it moves: "You'll move to Solo Plus at
    /// your next renewal, on 9 January 2027.".
    pub scheduled_line: Option<String>,
}

/// What an item draws, as the shared rule says (`vectors/offering-buy.json`'s `expect.draw`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Draw {
    /// A Buy.
    Choose,
    /// The account's plan: Current plan, no Buy.
    Current,
    /// No Buy.
    None,
}

/// `words`: the lines that depend on the account, the channel or the country, each absent unless
/// sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words {
    /// What follows each plan's price: "a month, VAT included" or "a month", as KIFF decides
    /// for the channel and the country, so the app holds no tax rule.
    pub per_month: Option<String>,
    pub renews: Option<String>,
    pub packs_title: Option<String>,
    pub packs_sub: Option<String>,
    pub cancel_first: Option<String>,
    pub billed_elsewhere: Option<String>,
    pub none: Option<String>,
}

/// KIFF's offering.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offering {
    /// `store`: whose store the answer is for, `web` for kiff.dev; absent reads as `web`, the
    /// only channel this app asks for.
    pub store: Option<String>,
    /// `billed_by`: who bills the account's plan (`stripe` for kiff.dev, `apple`, `google`);
    /// absent when nothing does.
    pub billed_by: Option<String>,
    pub items: Vec<Item>,
    pub words: Words,
}

/// A string that isn't empty, with no direction or control character.
fn said(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(crate::held::visible)
        .filter(|t| crate::held::has_words(t))
}

fn read_price(v: &Value) -> Option<Price> {
    Some(Price {
        cents: v.get("cents")?.as_i64()?,
        currency: said(v, "currency")?,
        text: said(v, "text")?,
        per_thousand: said(v, "per_thousand"),
        vat_included: v.get("vat").and_then(Value::as_str) == Some("included"),
    })
}

fn read_item(v: &Value) -> Option<Item> {
    let id = v.get("id")?.as_str()?.to_string();
    let kind = match v.get("kind")?.as_str()? {
        "plan" if plan_id(&id) => Kind::Plan,
        "pack" if pack_id(&id) => Kind::Pack,
        _ => return None,
    };
    let flag = |k: &str| v.get(k).and_then(Value::as_bool) == Some(true);
    Some(Item {
        name: said(v, "name")?,
        who: said(v, "who"),
        line: said(v, "line"),
        bar_pct: v
            .get("bar_pct")
            .and_then(Value::as_u64)
            .filter(|p| *p <= 100)
            .map(|p| p as u8),
        included: v
            .get("included")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|l| l.as_str().map(crate::held::visible))
                    .filter(|l| crate::held::has_words(l))
                    .collect()
            })
            .unwrap_or_default(),
        price: v.get("price").and_then(read_price),
        current: flag("current"),
        badge: said(v, "badge"),
        featured: flag("featured"),
        buy: flag("buy"),
        product: said(v, "product"),
        change: said(v, "change"),
        scheduled: kind == Kind::Plan && flag("scheduled"),
        scheduled_line: if kind == Kind::Plan {
            said(v, "scheduled_line")
        } else {
            None
        },
        id,
        kind,
    })
}

impl Offering {
    /// KIFF's answer, read leniently: none for a refusal, an answer that isn't JSON, or one
    /// without `items` as a list. None draws no plan and no Buy, and shows no error; nothing
    /// else (the app stores' flags) stands in for it. An item that doesn't read, or whose kind
    /// or id isn't KIFF's, is left out.
    pub fn from_kiff(answer: &Answer) -> Option<Offering> {
        if !(200..300).contains(&answer.status) {
            return None;
        }
        Offering::read(&serde_json::from_slice(&answer.body).ok()?)
    }

    /// The answer's JSON.
    pub fn read(v: &Value) -> Option<Offering> {
        let items = v.get("items")?.as_array()?;
        let words = v.get("words").cloned().unwrap_or(Value::Null);
        Some(Offering {
            store: said(v, "store"),
            billed_by: said(v, "billed_by"),
            items: items.iter().filter_map(read_item).collect(),
            words: Words {
                per_month: said(&words, "per_month"),
                renews: said(&words, "renews"),
                packs_title: said(&words, "packs_title"),
                packs_sub: said(&words, "packs_sub"),
                cancel_first: said(&words, "cancel_first"),
                billed_elsewhere: said(&words, "billed_elsewhere"),
                none: said(&words, "none"),
            },
        })
    }

    pub fn plans(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.kind == Kind::Plan)
    }

    pub fn packs(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.kind == Kind::Pack)
    }

    /// Who bills a plan bought where the answer is for: the store's own, `stripe` on the web (an
    /// answer that names no store is kiff.dev's, which is the only one this app asks for). A
    /// store this app doesn't know bills nothing of its own, so any `billed_by` is elsewhere, as
    /// on Windows and the iPhone.
    fn own_biller(&self) -> Option<&str> {
        match self.store.as_deref() {
            Some("apple") => Some("apple"),
            Some("google") => Some("google"),
            Some("web") | None => Some("stripe"),
            Some(_) => None,
        }
    }

    /// Another channel bills the account's plan: `billed_by` is sent and isn't this store's
    /// own, whether or not `words.billed_elsewhere` is.
    fn billed_elsewhere(&self) -> bool {
        self.billed_by
            .as_deref()
            .is_some_and(|b| Some(b) != self.own_biller())
    }

    /// A plan that would replace the account's plan: it names a change, the account's plan is
    /// billed, or a plan is current.
    fn replaces(&self, item: &Item) -> bool {
        item.kind == Kind::Plan
            && (item.change.is_some()
                || self.billed_by.is_some()
                || self.plans().any(|p| p.current))
    }

    /// What an item draws, the shared rule (`vectors/offering-buy.json`): the current plan as
    /// current; a Buy only with KIFF's `buy` and a `product`; a plan none while another channel
    /// bills the account's plan, whatever `buy` says; and none where it would replace a plan,
    /// since this app buys only on kiff.dev, whose checkout never changes one.
    pub fn draw(&self, item: &Item) -> Draw {
        if item.current {
            return Draw::Current;
        }
        let on_sale = item.buy && item.product.is_some();
        let billed_elsewhere = item.kind == Kind::Plan && self.billed_elsewhere();
        // kiff.dev can't replace a plan, whichever store the answer is for.
        let can_replace = false;
        if !on_sale || billed_elsewhere || (self.replaces(item) && !can_replace) {
            Draw::None
        } else {
            Draw::Choose
        }
    }

    /// What an item's Buy opens kiff.dev's upgrade page for: only an item that draws one, by its
    /// own id in KIFF's shape; none otherwise.
    pub fn upgrade(&self, item: &Item) -> Option<Upgrade> {
        if self.draw(item) != Draw::Choose {
            return None;
        }
        match item.kind {
            Kind::Plan => Upgrade::plan(&item.id),
            Kind::Pack => Upgrade::pack(&item.id),
        }
    }
}

/// Why a plan's card has no Buy, said in the button's place: never a disabled button or a
/// blank card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoBuy {
    /// The account's plan: "Current plan".
    Current,
    /// The account already moves to it at the renewal, and KIFF sent its `scheduled_line`: a
    /// Buy would ask the store for the same change twice.
    Scheduled,
    /// Another channel bills the account's plan, and KIFF sent its `billed_elsewhere`.
    BilledElsewhere,
    /// The account holds a plan kiff.dev bills, its checkout only starts one, and KIFF sent its
    /// `cancel_first`.
    CancelFirst,
    /// On sale here, but KIFF sent no period for its price (`words.per_month`): no price is
    /// drawn without its period, and no Buy; the app's own line.
    NotPriced,
    /// Any other card with no Buy: the app's own line (`vectors/plan-cards.json`'s
    /// `not_available`).
    NotAvailable,
}

/// One plan's card, full width, in the owner's single list: its name and who it's for, the
/// price and KIFF's line after it, one filled Get {plan} on kiff.dev, or in its place why not,
/// then what it adds to the plan before. No "Cancel anytime" on a card: the renewal line under
/// the cards says how, once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanCard {
    pub id: String,
    pub name: String,
    pub who: Option<String>,
    /// "€49", then KIFF's `per_month` under it when it sends it; nothing when it doesn't.
    pub price: Option<String>,
    pub price_note: Option<String>,
    /// "Get Solo Plus on kiff.dev" and what it opens kiff.dev's upgrade page for, only where the
    /// plan draws a Buy (`Offering::draw`).
    pub buy: Option<(String, Upgrade)>,
    /// "Choose Solo Plus · €49 a month": what the Buy is, said to a screen reader with it.
    pub choose: Option<String>,
    /// Why there's no Buy, when there's none.
    pub why_not: Option<NoBuy>,
    /// The line drawn in the Buy's place: "Current plan", or KIFF's line for why.
    pub why: Option<String>,
    /// The plan before it, by id, when this plan builds on it.
    pub builds_on: Option<String>,
    /// "Everything in Solo, plus:", when the plan builds on the one before it.
    pub everything_in: Option<String>,
    /// The lines under it: what the plan adds to the one before, or all it includes.
    pub lines: Vec<String>,
}

/// One pack's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackCard {
    pub id: String,
    pub name: String,
    pub price: Option<String>,
    pub buy: Option<(String, Upgrade)>,
}

/// Choose a plan (Change plan when KIFF marks the account's plan), every line in the reader's
/// language. Once under the cards: KIFF's renewal line, then the Terms and Privacy links, which
/// the page draws whenever there's a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlansView {
    pub title: String,
    pub plans: Vec<PlanCard>,
    pub renews: Option<String>,
    pub packs_title: Option<String>,
    pub packs_sub: Option<String>,
    pub packs: Vec<PackCard>,
    /// `words.none`, with nothing on sale.
    pub none: Option<String>,
}

/// Buy's label, "Get {plan} on kiff.dev" (`billing.tier_on_web`, at the pin), filled with the
/// item's own name as KIFF sends it, a plan's or a pack's, as on the Mac and Windows.
fn buy(w: &WordBook, o: &Offering, item: &Item) -> Result<Option<(String, Upgrade)>, WordsError> {
    match o.upgrade(item) {
        Some(c) => Ok(Some((
            w.get("billing.tier_on_web", &[("plan", &item.name)])?,
            c,
        ))),
        None => Ok(None),
    }
}

/// Whether a plan builds on the one before it, so its card can say "Everything in {before},
/// plus:": every line KIFF gives the plan before is this plan's too, but at most its credits
/// line (the included line that starts with KIFF's own `line` for it), which a larger plan
/// replaces. Otherwise the card lists all the plan includes, with no heading. As on the iPhone.
pub fn builds(plan: &Item, before: &Item) -> bool {
    let missing: Vec<&String> = before
        .included
        .iter()
        .filter(|l| !plan.included.contains(l))
        .collect();
    // The plan before must have lines and a credits line of its own, even when nothing is missing: without one there's
    // no credits line to replace, and no heading (the reference and iOS, plan-cards.json's `line: ""`).
    let Some(line) = before.line.as_deref().filter(|c| !c.is_empty()) else {
        return false;
    };
    !before.included.is_empty() && missing.len() <= 1 && missing.iter().all(|l| l.starts_with(line))
}

impl Offering {
    /// Why a plan has no Buy, whatever its `buy` says (`vectors/plan-cards.json`'s `slot`): the
    /// account's plan; the plan the account already moves to at the renewal, with KIFF's
    /// `scheduled_line`; another channel bills the account's plan, with KIFF's line for it; the
    /// account holds a plan (or the plan names a change) and kiff.dev's checkout only starts
    /// one, with KIFF's line for it; else not available here, in the app's words.
    pub fn no_buy(&self, item: &Item) -> Option<NoBuy> {
        if item.current {
            return Some(NoBuy::Current);
        }
        if self.upgrade(item).is_some() {
            // No price without its period, for a plan: a pack isn't priced per month, so it stays
            // on sale without KIFF's `per_month`, as on Windows.
            return if item.kind == Kind::Plan && self.words.per_month.is_none() {
                Some(NoBuy::NotPriced)
            } else {
                None
            };
        }
        // The change the store already holds for the renewal, in KIFF's words: before any other
        // reason, since it's what is true of this plan. Marked with no line, it's drawn as any
        // other card with no Buy.
        if item.kind == Kind::Plan && item.scheduled && item.scheduled_line.is_some() {
            return Some(NoBuy::Scheduled);
        }
        if item.kind == Kind::Plan && self.billed_elsewhere() {
            if self.words.billed_elsewhere.is_some() {
                Some(NoBuy::BilledElsewhere)
            } else {
                Some(NoBuy::NotAvailable)
            }
        } else if self.replaces(item) && self.words.cancel_first.is_some() {
            Some(NoBuy::CancelFirst)
        } else {
            Some(NoBuy::NotAvailable)
        }
    }
}

/// The view drawn from KIFF's offering, its words for what it sent and the app's own for the
/// fixed labels. The line after a plan's price is KIFF's `per_month`; an offering without it
/// has the price alone, with nothing after it: the app never says "a month" or VAT itself.
pub fn view(w: &WordBook, o: &Offering) -> Result<PlansView, WordsError> {
    let mut plans = Vec::new();
    let listed: Vec<&Item> = o.plans().collect();
    for (n, p) in listed.iter().enumerate() {
        // No price without its period: KIFF's `per_month`, else none at all.
        let (price, price_note) = match (&p.price, &o.words.per_month) {
            (Some(pr), Some(per)) => (Some(pr.text.clone()), Some(per.clone())),
            _ => (None, None),
        };
        let why_not = o.no_buy(p);
        let bought = if why_not.is_none() {
            buy(w, o, p)?
        } else {
            None
        };
        let why = match why_not {
            Some(NoBuy::Current) => Some(w.get("plans.current", &[])?),
            Some(NoBuy::Scheduled) => p.scheduled_line.clone(),
            Some(NoBuy::BilledElsewhere) => o.words.billed_elsewhere.clone(),
            Some(NoBuy::CancelFirst) => o.words.cancel_first.clone(),
            // The app's own line ("Not available here right now.").
            Some(NoBuy::NotAvailable | NoBuy::NotPriced) => {
                Some(w.get("plans.not_available", &[])?)
            }
            None => None,
        };
        let before = n.checked_sub(1).map(|b| listed[b]).filter(|b| builds(p, b));
        let builds_on = before.map(|b| b.id.clone());
        let (everything_in, lines) = match before {
            Some(b) => (
                Some(w.get("plans.everything_in", &[("plan", &b.name)])?),
                p.included
                    .iter()
                    .filter(|l| !b.included.contains(l))
                    .cloned()
                    .collect(),
            ),
            None => (None, p.included.clone()),
        };
        let lines: Vec<String> = lines;
        // Never a heading over no lines.
        let everything_in = everything_in.filter(|_| !lines.is_empty());
        plans.push(PlanCard {
            id: p.id.clone(),
            name: p.name.clone(),
            who: p.who.clone(),
            price,
            price_note,
            choose: match &p.price {
                Some(pr) if bought.is_some() => Some(w.get(
                    "plans.choose_price",
                    &[("plan", &p.name), ("price", &pr.text)],
                )?),
                _ => None,
            },
            buy: bought,
            why_not,
            why,
            builds_on,
            everything_in,
            lines,
        });
    }
    let mut packs = Vec::new();
    for p in o.packs() {
        packs.push(PackCard {
            id: p.id.clone(),
            name: p.name.clone(),
            price: p.price.as_ref().map(|p| p.text.clone()),
            buy: buy(w, o, p)?,
        });
    }
    let has_packs = !packs.is_empty();
    let current = o.plans().any(|p| p.current);
    Ok(PlansView {
        title: w.line(if current {
            "usage.change_plan"
        } else {
            "usage.choose_plan"
        })?,
        renews: if plans.is_empty() {
            None
        } else {
            o.words.renews.clone()
        },
        packs_title: o.words.packs_title.clone().filter(|_| has_packs),
        packs_sub: o.words.packs_sub.clone().filter(|_| has_packs),
        // KIFF's "nothing can be bought here" line, drawn instead of any Buy: whenever nothing
        // listed draws one (nothing listed, or only the account's current plan, which KIFF lists
        // even when it isn't on sale), never beside an item that has one.
        none: if o.items.iter().any(|i| o.draw(i) == Draw::Choose) {
            None
        } else {
            o.words.none.clone()
        },
        plans,
        packs,
    })
}

#[cfg(test)]
mod tests {
    /// Served words that draw nothing are none (table B, B2g/B2h): no name, so no item to buy.
    #[test]
    fn words_that_draw_nothing_are_not_said() {
        let v = serde_json::json!({"name": "Solo", "h": "\u{200B}\u{2060}", "d": "\u{200E}"});
        assert_eq!(said(&v, "name").as_deref(), Some("Solo"));
        assert_eq!(said(&v, "h"), None);
        assert_eq!(said(&v, "d"), None);
    }

    use super::*;

    /// An offering contract at the pin (`shared/contracts`).
    fn contract(name: &str) -> Value {
        let path = format!(
            "{}/../../shared/contracts/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn offering(name: &str) -> Offering {
        let body = serde_json::to_vec(&contract(name)["answer"]).unwrap();
        Offering::from_kiff(&Answer { status: 200, body }).unwrap()
    }

    fn en() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    fn drawn(name: &str) -> PlansView {
        view(&en(), &offering(name)).unwrap()
    }

    fn names(v: &PlansView) -> Vec<&str> {
        v.plans.iter().map(|p| p.name.as_str()).collect()
    }

    fn bought(v: &PlansView) -> Vec<&str> {
        v.plans
            .iter()
            .filter(|p| p.buy.is_some())
            .map(|p| p.id.as_str())
            .collect()
    }

    #[test]
    fn on_solo_billed_by_kiff_dev_no_other_plan_is_bought_and_cancel_first_says_why() {
        let v = drawn("kiff-offering-web.json");
        assert_eq!(names(&v), ["Solo", "Solo Plus", "Solo Max"]);
        assert!(bought(&v).is_empty());
        // Why not, in the button's place on each card.
        assert_eq!(v.plans[0].why_not, Some(NoBuy::Current));
        assert_eq!(v.plans[0].why.as_deref(), Some("Current plan"));
        for p in &v.plans[1..] {
            assert_eq!(p.why_not, Some(NoBuy::CancelFirst));
            assert_eq!(
                p.why.as_deref(),
                Some("Cancel your current plan in the billing portal. Once it ends, choose the new plan here.")
            );
        }
        // The packs can be bought, each by its own id.
        assert_eq!(v.packs_title.as_deref(), Some("Packs of credits"));
        assert_eq!(
            v.packs_sub.as_deref(),
            Some("For when a month runs out, on any Solo plan. Packs never expire.")
        );
        let packs: Vec<_> = v
            .packs
            .iter()
            .map(|p| (p.id.as_str(), p.buy.as_ref().map(|b| b.1.body())))
            .collect();
        assert_eq!(
            packs,
            [
                ("credits-500", Some(br#"{"pack":"credits-500"}"#.to_vec())),
                ("credits-1500", Some(br#"{"pack":"credits-1500"}"#.to_vec())),
            ]
        );
        let labels: Vec<&str> = v
            .packs
            .iter()
            .map(|p| p.buy.as_ref().unwrap().0.as_str())
            .collect();
        assert_eq!(
            labels,
            [
                "Get 500 credits on kiff.dev",
                "Get 1,500 credits on kiff.dev",
            ]
        );
        assert_eq!(
            v.renews.as_deref(),
            Some("Renews monthly until you cancel in kiff.dev's billing portal. Unused credits don't roll over; packs never expire.")
        );
        assert_eq!(v.none, None);
        // KIFF marks the account's plan: Change plan.
        assert_eq!(v.title, "Change plan");
    }

    #[test]
    fn billed_elsewhere_says_where_on_each_other_card_and_the_packs_stay_on_sale() {
        let v = drawn("kiff-offering-web-billed-elsewhere.json");
        assert_eq!(names(&v), ["Solo", "Solo Plus", "Solo Max"]);
        assert!(bought(&v).is_empty());
        for p in &v.plans[1..] {
            assert_eq!(p.why_not, Some(NoBuy::BilledElsewhere));
            assert_eq!(
                p.why.as_deref(),
                Some("Your plan is billed by Google Play. Change it in the tafs app on Android.")
            );
        }
        // Without KIFF's line, the app's own: never a blank place.
        let mut o = offering("kiff-offering-web-billed-elsewhere.json");
        o.words.billed_elsewhere = None;
        let v = view(&en(), &o).unwrap();
        assert!(v.plans[1..]
            .iter()
            .all(|p| p.why_not == Some(NoBuy::NotAvailable)));
        // The 5,000 pack is off sale: the contract lists the two left.
        assert_eq!(v.packs.len(), 2);
        assert!(v.packs.iter().all(|p| p.buy.is_some()));
    }

    #[test]
    fn with_no_plan_the_three_plans_are_bought_by_their_ids_and_no_pack_is_listed() {
        let v = drawn("kiff-offering-web-no-plan.json");
        assert_eq!(bought(&v), ["solo", "solo_plus", "solo_max"]);
        let bodies: Vec<Vec<u8>> = v
            .plans
            .iter()
            .map(|p| p.buy.as_ref().unwrap().1.body())
            .collect();
        assert_eq!(
            bodies,
            [
                br#"{"plan":"solo"}"#.to_vec(),
                br#"{"plan":"solo_plus"}"#.to_vec(),
                br#"{"plan":"solo_max"}"#.to_vec(),
            ]
        );
        let labels: Vec<&str> = v
            .plans
            .iter()
            .map(|p| p.buy.as_ref().unwrap().0.as_str())
            .collect();
        assert_eq!(
            labels,
            [
                "Get Solo on kiff.dev",
                "Get Solo Plus on kiff.dev",
                "Get Solo Max on kiff.dev",
            ]
        );
        assert!(v.packs.is_empty());
        assert_eq!(v.packs_title, None);
        assert!(v
            .plans
            .iter()
            .all(|p| p.why_not.is_none() && p.why.is_none()));
        assert_eq!(v.title, "Choose a plan");
    }

    #[test]
    fn nothing_on_sale_draws_words_none_alone() {
        let v = drawn("kiff-offering-none.json");
        assert!(v.plans.is_empty() && v.packs.is_empty());
        assert_eq!(
            v.none.as_deref(),
            Some("Nothing can be bought here right now. Your plan and credits keep working.")
        );
        assert_eq!(v.renews, None);
    }

    #[test]
    fn each_plan_lists_what_it_adds_to_the_one_before() {
        let v = drawn("kiff-offering-web.json");
        let o = offering("kiff-offering-web.json");
        let plans: Vec<&Item> = o.plans().collect();
        assert_eq!(v.plans[0].builds_on, None);
        assert_eq!(v.plans[0].everything_in, None);
        assert_eq!(v.plans[0].lines, plans[0].included);
        assert_eq!(v.plans[1].builds_on.as_deref(), Some("solo"));
        assert_eq!(
            v.plans[1].everything_in.as_deref(),
            Some("Everything in Solo, plus:")
        );
        assert_eq!(
            v.plans[1].lines,
            ["3,000 credits a month for your tafs' runs"]
        );
        assert_eq!(
            v.plans[2].everything_in.as_deref(),
            Some("Everything in Solo Plus, plus:")
        );
        // A plan that lacks more than the credits line of the one before lists all it has.
        let mut o = offering("kiff-offering-web.json");
        o.items[1].included.remove(1);
        let v = view(&en(), &o).unwrap();
        assert_eq!(v.plans[1].builds_on, None);
        assert_eq!(v.plans[1].everything_in, None);
        assert_eq!(v.plans[1].lines, o.items[1].included);
        // A plan before with no credits line, empty or absent, gives no heading, even with nothing missing.
        for line in [Some(String::new()), None] {
            let mut o = offering("kiff-offering-web.json");
            o.items[0].line = line;
            let mut more = o.items[0].included.clone();
            more.push("More".into());
            o.items[1].included = more.clone();
            let v = view(&en(), &o).unwrap();
            assert_eq!(v.plans[1].builds_on, None);
            assert_eq!(v.plans[1].lines, more);
        }
        // A plan before with no lines: nothing to build on.
        let mut o = offering("kiff-offering-web.json");
        o.items[0].included.clear();
        assert_eq!(view(&en(), &o).unwrap().plans[1].builds_on, None);
    }

    #[test]
    fn prices_are_kiffs_as_given() {
        let v = drawn("kiff-offering-web.json");
        let cards: Vec<_> = v
            .plans
            .iter()
            .map(|p| {
                (
                    p.price.as_deref().unwrap(),
                    p.price_note.as_deref().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            cards,
            [
                ("€12.49", "a month, VAT included"),
                ("€49", "a month, VAT included"),
                ("€149", "a month, VAT included"),
            ]
        );
        assert_eq!(
            v.plans[1].who.as_deref(),
            Some("For one person whose tafs run every day.")
        );
        assert_eq!(v.packs[1].price.as_deref(), Some("€29.99"));
    }

    #[test]
    fn the_line_after_the_price_is_kiffs_per_month() {
        // KIFF decides it for the channel and the country: "a month" where VAT isn't included.
        let mut o = offering("kiff-offering-web.json");
        assert_eq!(o.words.per_month.as_deref(), Some("a month, VAT included"));
        o.words.per_month = Some("a month".into());
        let v = view(&en(), &o).unwrap();
        assert!(v
            .plans
            .iter()
            .all(|p| p.price_note.as_deref() == Some("a month")));
        assert_eq!(v.plans[0].price.as_deref(), Some("€12.49"));
        // `vat` doesn't overrule it.
        o.items[0].price.as_mut().unwrap().vat_included = false;
        o.words.per_month = Some("a month, VAT included".into());
        let v = view(&en(), &o).unwrap();
        assert_eq!(
            v.plans[0].price_note.as_deref(),
            Some("a month, VAT included")
        );
        // Without it, no price is drawn, never one without its period, whatever `vat` says; and
        // a plan on sale has no Buy, the app's line in its place.
        o.words.per_month = None;
        for vat in [true, false] {
            o.items[0].price.as_mut().unwrap().vat_included = vat;
            let v = view(&en(), &o).unwrap();
            assert!(v
                .plans
                .iter()
                .all(|p| p.price.is_none() && p.price_note.is_none()));
        }
        let mut o = offering("kiff-offering-web-no-plan.json");
        o.words.per_month = None;
        let v = view(&en(), &o).unwrap();
        assert!(v.plans.iter().all(|p| p.buy.is_none()
            && p.why_not == Some(NoBuy::NotPriced)
            && p.why.as_deref() == Some("Not available here right now.")));
    }

    #[test]
    fn who_is_drawn_as_sent_the_badge_never_and_the_country_aside() {
        let c = contract("kiff-offering-web.json");
        let items = c["answer"]["items"].as_array().unwrap();
        let keys: Vec<_> = items
            .iter()
            .flat_map(|i| [&i["who_key"], &i["badge_key"]])
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(
            keys,
            [
                "plans.who_solo",
                "plans.who_solo_plus",
                "plans.badge_new",
                "plans.who_solo_max",
                "plans.badge_best_value"
            ]
        );
        assert_eq!(c["answer"]["country"], "FR");
        let v = drawn("kiff-offering-web.json");
        for (card, item) in v.plans.iter().zip(items) {
            assert_eq!(card.who.as_deref(), item["who"].as_str());
            // KIFF's badge is never drawn on the single list.
            assert!(item["badge"].is_null() || item["badge"].is_string());
        }
        // Another country, or none, draws the same view.
        let mut answer = c["answer"].clone();
        answer["country"] = "US".into();
        let with_us = view(&en(), &Offering::read(&answer).unwrap()).unwrap();
        answer.as_object_mut().unwrap().remove("country");
        let without = view(&en(), &Offering::read(&answer).unwrap()).unwrap();
        assert_eq!(with_us, v);
        assert_eq!(without, v);
    }

    #[test]
    fn a_plans_buy_says_what_it_chooses() {
        let v = drawn("kiff-offering-web-no-plan.json");
        let chooses: Vec<_> = v.plans.iter().map(|p| p.choose.as_deref()).collect();
        assert_eq!(
            chooses,
            [
                Some("Choose Solo · €12.49 a month"),
                Some("Choose Solo Plus · €49 a month"),
                Some("Choose Solo Max · €149 a month"),
            ]
        );
        // No Buy, nothing to choose.
        assert!(drawn("kiff-offering-web.json")
            .plans
            .iter()
            .all(|p| p.choose.is_none()));
    }

    #[test]
    fn without_per_month_a_plan_has_no_buy_and_a_pack_stays_on_sale() {
        let mut answer = contract("kiff-offering-web-no-plan.json")["answer"].clone();
        answer["words"].as_object_mut().unwrap().remove("per_month");
        let o = Offering::read(&answer).unwrap();
        let plans: Vec<&Item> = o.plans().collect();
        assert!(!plans.is_empty());
        assert!(plans
            .iter()
            .all(|p| p.current || o.no_buy(p) == Some(NoBuy::NotPriced)));
        let mut answer = contract("kiff-offering-web.json")["answer"].clone();
        answer["words"].as_object_mut().unwrap().remove("per_month");
        let o = Offering::read(&answer).unwrap();
        let packs: Vec<&Item> = o.items.iter().filter(|i| i.kind == Kind::Pack).collect();
        assert!(!packs.is_empty());
        assert!(packs.iter().all(|p| o.no_buy(p).is_none()), "{packs:?}");
    }

    #[test]
    fn no_buy_without_buy_true_and_no_odd_id_is_ever_posted() {
        let mut answer = contract("kiff-offering-web-no-plan.json")["answer"].clone();
        answer["items"][0]["buy"] = "true".into();
        answer["items"][1]["buy"] = 1.into();
        answer["items"][2].as_object_mut().unwrap().remove("buy");
        let o = Offering::read(&answer).unwrap();
        assert!(view(&en(), &o)
            .unwrap()
            .plans
            .iter()
            .all(|p| p.buy.is_none()));
        // An id out of KIFF's shape, or an unknown kind, is left out whole.
        let mut answer = contract("kiff-offering-web-no-plan.json")["answer"].clone();
        answer["items"][0]["id"] = "Solo Plus".into();
        answer["items"][1]["kind"] = "bundle".into();
        let o = Offering::read(&answer).unwrap();
        assert_eq!(
            o.items.iter().map(|i| i.id.as_str()).collect::<Vec<_>>(),
            ["solo_max"]
        );
    }

    #[test]
    fn a_failed_read_offers_nothing() {
        let body =
            serde_json::to_vec(&contract("kiff-offering-web-no-plan.json")["answer"]).unwrap();
        for status in [401, 403, 404, 409, 500, 503, 302, 199] {
            let a = Answer {
                status,
                body: body.clone(),
            };
            assert_eq!(Offering::from_kiff(&a), None, "{status}");
        }
        for body in [
            "",
            "<html>",
            "null",
            "[]",
            "{}",
            r#"{"items":null}"#,
            r#"{"items":{}}"#,
        ] {
            let a = Answer {
                status: 200,
                body: body.as_bytes().to_vec(),
            };
            assert_eq!(Offering::from_kiff(&a), None, "{body}");
        }
    }

    #[test]
    fn kiffs_words_are_drawn_with_no_direction_mark() {
        let mut answer = contract("kiff-offering-web.json")["answer"].clone();
        answer["items"][1]["name"] = "Solo\u{202e} Plus".into();
        let o = Offering::read(&answer).unwrap();
        assert_eq!(o.items[1].name, "Solo Plus");
    }

    #[test]
    fn buy_reads_get_the_item_on_kiff_dev_in_every_language() {
        let plans = view(&en(), &offering("kiff-offering-web-no-plan.json")).unwrap();
        let packs = view(&en(), &offering("kiff-offering-web.json")).unwrap();
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            // The pin's own line, the same one the Mac and Windows read.
            let Some(Value::String(at_pin)) = w.raw("billing.tier_on_web") else {
                panic!("{lang}: no billing.tier_on_web at the pin");
            };
            let v = view(&w, &offering("kiff-offering-web-no-plan.json")).unwrap();
            let p = view(&w, &offering("kiff-offering-web.json")).unwrap();
            for (name, label) in [
                (&plans.plans[1].name, &v.plans[1].buy.as_ref().unwrap().0),
                (&packs.packs[0].name, &p.packs[0].buy.as_ref().unwrap().0),
            ] {
                let want = at_pin.replace("{plan}", &crate::words::isolated(name, lang));
                assert_eq!(label, &want, "{lang}");
                assert!(
                    !label.contains('{') && label.contains(name.as_str()),
                    "{lang}"
                );
            }
        }
        // In English, a plan's name and a pack's, as KIFF sends them.
        assert_eq!(
            plans.plans[1].buy.as_ref().unwrap().0,
            "Get Solo Plus on kiff.dev"
        );
        assert_eq!(
            packs.packs[0].buy.as_ref().unwrap().0,
            "Get 500 credits on kiff.dev"
        );
    }

    #[test]
    fn a_current_plan_alone_says_kiff_s_none_line_and_offers_no_choose() {
        let mut answer = contract("kiff-offering-web.json")["answer"].clone();
        let items = answer["items"].as_array_mut().unwrap();
        items.retain(|i| i["id"] == "solo");
        items[0]["current"] = serde_json::Value::Bool(true);
        items[0]["buy"] = serde_json::Value::Bool(false);
        items[0].as_object_mut().unwrap().remove("price");
        answer["words"]["none"] = serde_json::Value::from(
            "Nothing can be bought here right now. Your plan and credits keep working.",
        );
        let body = serde_json::to_vec(&answer).unwrap();
        let o = Offering::from_kiff(&Answer { status: 200, body }).unwrap();
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let v = view(&w, &o).unwrap();
        assert_eq!(v.plans.len(), 1);
        assert_eq!(v.plans[0].why.as_deref(), Some("Current plan"));
        assert!(v.plans[0].buy.is_none() && v.plans[0].choose.is_none());
        assert_eq!(v.plans[0].price, None);
        assert_eq!(
            v.none.as_deref(),
            Some("Nothing can be bought here right now. Your plan and credits keep working.")
        );
        // Beside an item on sale, the line isn't drawn.
        let v = view(&w, &offering("kiff-offering-web.json")).unwrap();
        assert_eq!(v.none, None);
    }

    /// KIFF's mark on a plan the account already moves to at the renewal: its `scheduled_line` in
    /// the Buy's place, before any other reason, and no Buy. A mark with no line, a blank line or
    /// one of only marks draws the card as if unmarked; a pack's mark is no mark.
    #[test]
    fn a_plan_the_account_already_moves_to_shows_kiff_s_scheduled_line_in_the_buy_s_place() {
        const LINE: &str = "You'll move to Solo Plus at your next renewal, on 9 January 2027.";
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let base = contract("kiff-offering-web.json")["answer"].clone();
        let plan = |a: &mut Value, id: &str| -> usize {
            a["items"]
                .as_array()
                .unwrap()
                .iter()
                .position(|i| i["id"] == id)
                .unwrap()
        };
        let drawn = |a: &Value| view(&w, &Offering::read(a).unwrap()).unwrap();
        let reasons = |v: &PlansView| v.plans.iter().map(|p| p.why_not).collect::<Vec<_>>();

        let mut marked = base.clone();
        let i = plan(&mut marked, "solo_plus");
        marked["items"][i]["scheduled"] = true.into();
        marked["items"][i]["scheduled_line"] = LINE.into();
        let v = drawn(&marked);
        assert_eq!(
            reasons(&v),
            [
                Some(NoBuy::Current),
                Some(NoBuy::Scheduled),
                Some(NoBuy::CancelFirst)
            ]
        );
        assert_eq!(v.plans[1].why.as_deref(), Some(LINE));
        assert!(v.plans[1].buy.is_none());

        // While a store bills the plan, the change it holds is still what is true of that card.
        let mut store = marked.clone();
        store["billed_by"] = "apple".into();
        store["words"]["billed_elsewhere"] =
            "Your plan is billed by the App Store. Change it there.".into();
        let v = drawn(&store);
        assert_eq!(v.plans[1].why_not, Some(NoBuy::Scheduled));
        assert_eq!(v.plans[2].why_not, Some(NoBuy::BilledElsewhere));

        // A mark with no line, a blank line or one of only marks: as if unmarked.
        for said in [None, Some(""), Some("   "), Some("\u{200f}\u{200e}")] {
            let mut bare = base.clone();
            let i = plan(&mut bare, "solo_plus");
            bare["items"][i]["scheduled"] = true.into();
            if let Some(t) = said {
                bare["items"][i]["scheduled_line"] = t.into();
            }
            assert_eq!(
                reasons(&drawn(&bare)),
                [
                    Some(NoBuy::Current),
                    Some(NoBuy::CancelFirst),
                    Some(NoBuy::CancelFirst)
                ],
                "{said:?}"
            );
        }

        // A line without the mark draws nothing of it.
        let mut unmarked = base.clone();
        let i = plan(&mut unmarked, "solo_plus");
        unmarked["items"][i]["scheduled_line"] = LINE.into();
        assert_eq!(drawn(&unmarked).plans[1].why_not, Some(NoBuy::CancelFirst));

        // Only KIFF's own `true` is the mark: a string, a number, null or false with the line is
        // no mark, so the card draws as if unmarked.
        for not_true in [
            Value::from("true"),
            Value::from(1),
            Value::Null,
            Value::from(false),
            Value::from("yes"),
        ] {
            let mut loose = base.clone();
            let i = plan(&mut loose, "solo_plus");
            loose["items"][i]["scheduled"] = not_true.clone();
            loose["items"][i]["scheduled_line"] = LINE.into();
            assert_eq!(
                drawn(&loose).plans[1].why_not,
                Some(NoBuy::CancelFirst),
                "{not_true}"
            );
        }

        // The account's own plan stays Current.
        let mut current = base.clone();
        let i = plan(&mut current, "solo");
        current["items"][i]["scheduled"] = true.into();
        current["items"][i]["scheduled_line"] = LINE.into();
        assert_eq!(drawn(&current).plans[0].why_not, Some(NoBuy::Current));

        // A plan on sale keeps its Buy: the mark never takes one away.
        let mut on_sale = contract("kiff-offering-web-no-plan.json")["answer"].clone();
        let i = plan(&mut on_sale, "solo_plus");
        on_sale["items"][i]["scheduled"] = true.into();
        on_sale["items"][i]["scheduled_line"] = LINE.into();
        let v = drawn(&on_sale);
        assert_eq!(v.plans[1].why_not, None);
        assert!(v.plans[1].buy.is_some());

        // A pack's mark is no mark.
        let mut pack = base.clone();
        let p = pack["items"]
            .as_array()
            .unwrap()
            .iter()
            .position(|i| i["kind"] == "pack")
            .unwrap();
        pack["items"][p]["scheduled"] = true.into();
        pack["items"][p]["scheduled_line"] = LINE.into();
        let o = Offering::read(&pack).unwrap();
        assert!(o
            .items
            .iter()
            .filter(|i| i.kind == Kind::Pack)
            .all(|i| !i.scheduled && i.scheduled_line.is_none()));
    }

    #[test]
    fn a_buy_needs_a_product_and_never_changes_a_plan() {
        let base = contract("kiff-offering-web-no-plan.json")["answer"].clone();
        let o = Offering::read(&base).unwrap();
        assert_eq!(o.store.as_deref(), Some("web"));
        assert_eq!(o.billed_by, None);
        assert_eq!(
            o.items[1].product.as_deref(),
            Some("kiff_solo_plus_monthly")
        );
        assert!(o.items.iter().all(|i| o.draw(i) == Draw::Choose));
        // No product: no Buy, a plan's or a pack's.
        let mut answer = base.clone();
        answer["items"][0]
            .as_object_mut()
            .unwrap()
            .remove("product");
        answer["items"][1]["product"] = "".into();
        let o = Offering::read(&answer).unwrap();
        assert_eq!(o.draw(&o.items[0]), Draw::None);
        assert_eq!(o.draw(&o.items[1]), Draw::None);
        assert_eq!(o.draw(&o.items[2]), Draw::Choose);
        let mut pack = contract("kiff-offering-web.json")["answer"].clone();
        pack["items"][3].as_object_mut().unwrap().remove("product");
        let o = Offering::read(&pack).unwrap();
        assert_eq!(o.draw(&o.items[3]), Draw::None);
        assert_eq!(o.draw(&o.items[4]), Draw::Choose);
        // A plan that names a change, or with the account's plan billed by kiff.dev itself,
        // would replace one: checkout doesn't, so no Buy, and the note says why.
        let mut answer = base.clone();
        answer["items"][1]["change"] = "upgrade".into();
        let o = Offering::read(&answer).unwrap();
        assert_eq!(o.items[1].change.as_deref(), Some("upgrade"));
        assert_eq!(o.draw(&o.items[1]), Draw::None);
        assert_eq!(o.draw(&o.items[2]), Draw::Choose);
        let mut answer = base.clone();
        answer["billed_by"] = "stripe".into();
        let o = Offering::read(&answer).unwrap();
        assert!(o.items.iter().all(|i| o.draw(i) == Draw::None));
        // Stripe is kiff.dev's own biller, a missing store reads as kiff.dev, and a store this
        // app doesn't know bills nothing of its own: any billed_by is then elsewhere.
        assert!(!o.billed_elsewhere());
        let mut unknown = answer.clone();
        unknown["store"] = "somewhere".into();
        assert!(Offering::read(&unknown).unwrap().billed_elsewhere());
        let mut absent = answer.clone();
        absent.as_object_mut().unwrap().remove("store");
        assert!(!Offering::read(&absent).unwrap().billed_elsewhere());
        let v = view(&en(), &o).unwrap();
        assert!(v
            .plans
            .iter()
            .all(|p| p.buy.is_none() && p.choose.is_none()));
    }
}
