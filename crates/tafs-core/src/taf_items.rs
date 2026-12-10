//! A taf's items (kiff/tafs `contracts/taf-item.json`, `served`): what a taf made and keeps up to
//! date, as tafs cloud serves it to every app (`GET /v1/tafs/{id}/items`). Linux draws each with
//! one generic card, as the Mac's `TafItemsPanel` does, and decides nothing: every word and every
//! value's `display` comes in the viewer's language. An item's kind and look are kept as read and
//! never used to pick a drawing (the contract's "no kind switch"; `tests/taf_items.rs` checks it
//! on the sources).

use serde_json::Value;

/// A line and whose words it is: `taf` (the taf's own), `them` (someone else's, which the taf
/// quoted) or `tafs` (tafs cloud's own word).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub text: String,
    pub by: String,
}

impl Said {
    /// Someone else's words the taf quoted: drawn as a quotation, never in a state's place.
    pub fn quoted(&self) -> bool {
        self.by == "them"
    }
}

/// An item's state, or a step's: its code, its label in the viewer's language, its tone, and a
/// note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct State {
    pub code: String,
    pub label: Option<String>,
    pub tone: String,
    pub note: Option<Said>,
}

/// A labelled value: tafs cloud's `display` is drawn exactly as served, never formatted here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemValue {
    pub label: Said,
    pub display: String,
    pub by: Option<String>,
}

impl ItemValue {
    pub fn quoted(&self) -> bool {
        self.by.as_deref() == Some("them")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub text: String,
    pub by: String,
    pub state: State,
    pub at_display: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub text: String,
    pub host: String,
    pub url: String,
}

/// A producer's action (a case's, a purchase's), from tafs cloud's own list. A taf's item never
/// has one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub id: String,
    pub label: String,
}

/// What an item shows under its facts: plain text, a small table, a picture the taf made, tafs
/// cloud's products, or a type this app doesn't know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Preview {
    Text(Said),
    Table {
        columns: Vec<String>,
        rows: Vec<Vec<String>>,
        by: String,
    },
    Picture {
        src: String,
        alt: String,
    },
    /// tafs cloud's products (a search it ran for the taf): the picks in rank order, then the late
    /// finds, and its one line on how they were picked. No Buy button: buying is the taf's offer
    /// in the chat.
    Products {
        how: Said,
        items: Vec<Product>,
    },
    Unknown,
}

/// One product of a `products` preview, as the shop gave it: its words quoted (`them`), its price's
/// `display` as served, and its picture only through tafs cloud (`/v1/thumbs/`), never a shop's
/// address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Product {
    pub id: String,
    /// 1 to 8, fixed once shown; `None` for a late find, drawn after the picks.
    pub rank: Option<u8>,
    pub title: Said,
    /// The picture's path on tafs cloud and its words, which stand for it while it loads or when
    /// it doesn't.
    pub thumb: Option<(String, String)>,
    pub price: String,
    /// The price depends on a choice: drawn "from {price}".
    pub from: bool,
    /// The shop's own earlier price, in the price's currency: drawn as the shop's words, never as a
    /// saving.
    pub was: Option<String>,
    pub shop: String,
}

impl Product {
    /// The words under its title, in the viewer's language: the price ("from" when a choice
    /// changes it), then the shop's earlier price as its claim. `words` is `WordBook::get`.
    pub fn price_lines(
        &self,
        words: impl Fn(&str, &[(&str, &str)]) -> Option<String>,
    ) -> (String, Option<String>) {
        let price = if self.from {
            words("commerce.price_from", &[("price", &self.price)])
                .unwrap_or_else(|| self.price.clone())
        } else {
            self.price.clone()
        };
        let was = self
            .was
            .as_ref()
            .and_then(|w| words("commerce.price_was", &[("price", w)]));
        (price, was)
    }
}

/// At most 8 picks and the late finds after them (`maxItems`).
pub const MOST_PRODUCTS: usize = 12;

/// A thumbnail's path, as the contract allows it: `/v1/thumbs/` and a reference of 1 to 128 letters,
/// digits, `_` or `-`. Anything else is never read.
pub fn thumb_path(src: &str) -> bool {
    src.strip_prefix("/v1/thumbs/").is_some_and(|r| {
        (1..=128).contains(&r.len())
            && r.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

/// A picture preview's path, as tafs cloud serves it: `/v1/tafs/{taf}/items/{item}/preview`, the
/// taf's id in letters, digits and `-`, the item's id percent-encoded (letters, digits, `%`, `_`,
/// `.`, `~`, `-`). The item's id is read decoded too, as a URL parser reads it: one that decodes to
/// `.` or `..`, holds a `/`, `\`, `?`, `#` or a control character, or has a `%` not followed by two
/// hex digits, is refused, so the path can never step out of the item. Anything else is never read:
/// its words stand for it.
pub fn preview_path(src: &str) -> bool {
    let Some(rest) = src.strip_prefix("/v1/tafs/") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    let [taf, "items", item, "preview"] = parts.as_slice() else {
        return false;
    };
    let taf_ok = (1..=64).contains(&taf.len())
        && taf.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let item_ok = (1..=512).contains(&item.len())
        && item
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"%_.~-".contains(&b));
    taf_ok
        && item_ok
        && decoded(item).is_some_and(|d| {
            d != "." && d != ".." && !d.chars().any(|c| "/\\?#".contains(c) || c.is_control())
        })
}

/// The shared picture-preview rules, as pinned (`shared-pin.json`).
const PREVIEW_VECTOR: &str = include_str!("../../../shared/vectors/item-preview.json");

/// The most a picture preview is read at its address: the shared vector's `most_bytes`, the same
/// in every app (what a file a taf delivers may weigh, 10 MiB). It's the picture's own cap, never
/// the one a file sent in a chat is read with (`attach::READ_AT_MOST`). An answer that says it's
/// longer isn't read, and one that turns out longer stops there; either way the words stand.
pub fn preview_most_bytes() -> u64 {
    static MOST: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| {
        serde_json::from_str::<Value>(PREVIEW_VECTOR)
            .ok()
            .and_then(|v| v.get("most_bytes")?.as_u64())
            .expect("item-preview.json names most_bytes")
    })
}

/// Where tafs cloud's answer for a preview (`{url, url_expires}`) says the picture is, for a
/// minute: an address storage may be reached at (HTTPS, with a host and no credentials in it), or
/// none. It's read bare (`kiff::download`): no session goes to it, and no redirect is followed.
pub fn preview_url(body: &[u8]) -> Option<String> {
    crate::attach::file_url(body)
}

/// A path segment with its `%XX` escapes decoded, or `None` when a `%` isn't followed by two hex
/// digits or the bytes aren't UTF-8.
fn decoded(segment: &str) -> Option<String> {
    let b = segment.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            // Two hex digits, and only those: `from_str_radix` alone takes a leading `+`.
            let hex = b.get(i + 1..i + 3)?;
            if !hex.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            out.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn money(v: &Value) -> Option<(i64, String)> {
    if v.get("type").and_then(Value::as_str) != Some("money") {
        return None;
    }
    Some((v.get("amount_minor")?.as_i64()?, text(v, "currency")?))
}

fn product(o: &Value) -> Option<Product> {
    let rank = match (o.get("rank"), o.get("late").and_then(Value::as_bool)) {
        (Some(r), None) => Some(
            u8::try_from(r.as_u64()?)
                .ok()
                .filter(|r| (1..=8).contains(r))?,
        ),
        (None, Some(true)) => None,
        _ => return None,
    };
    let title = said(o, "title")?;
    let price = o.get("price").filter(|p| p.is_object())?;
    let (_, currency) = money(&price["value"])?;
    // The shop's earlier price is drawn only in the price's own currency, as tafs cloud serves it.
    let was = o.get("was").filter(|w| w.is_object()).and_then(|w| {
        let (_, c) = money(&w["value"])?;
        (c == currency).then(|| text(w, "display")).flatten()
    });
    let thumb = o.get("thumb").filter(|t| t.is_object()).and_then(|t| {
        let src = text(t, "src").filter(|s| thumb_path(s))?;
        Some((src, text(t, "alt")?))
    });
    Some(Product {
        id: text(o, "product")?,
        rank,
        title,
        thumb,
        price: text(price, "display")?,
        from: price.get("from").and_then(Value::as_bool) == Some(true),
        was,
        shop: text(o, "shop_domain")?,
    })
}

/// The products in the order they're drawn: the picks by rank, then the late finds as served. One
/// that doesn't read, or a second with a rank already drawn, is left out, never the preview.
fn products(p: &Value) -> Vec<Product> {
    let read: Vec<Product> = list(p, "items")
        .iter()
        .take(MOST_PRODUCTS)
        .filter_map(product)
        .collect();
    let mut picks: Vec<Product> = vec![];
    for r in read.iter().filter(|p| p.rank.is_some()) {
        if !picks.iter().any(|d| d.rank == r.rank) {
            picks.push(r.clone());
        }
    }
    picks.sort_by_key(|p| p.rank);
    picks.extend(read.into_iter().filter(|p| p.rank.is_none()));
    picks
}

/// One served item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub kind_label: Said,
    pub icon: String,
    pub look: Option<String>,
    pub taf: String,
    pub title: Said,
    pub state: State,
    pub source_line: String,
    pub headline: Option<ItemValue>,
    pub facts: Vec<ItemValue>,
    pub preview: Option<Preview>,
    pub steps: Vec<Step>,
    pub steps_line: Option<String>,
    pub links: Vec<Link>,
    pub actions: Vec<Action>,
}

/// One page of a taf's items, newest change first, and the cursor of the next page when there is
/// one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Page {
    pub items: Vec<Item>,
    pub next: Option<String>,
}

/// What the generic card draws, in order, made from a served item and nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Card {
    pub icon: String,
    pub tone: String,
    pub kind_label: Said,
    pub title: Said,
    pub state_label: Option<String>,
    pub note: Option<Said>,
    pub source: String,
    pub headline: Option<ItemValue>,
    pub facts: Vec<ItemValue>,
    pub preview: Option<Preview>,
    pub steps: Vec<Step>,
    pub steps_line: Option<String>,
    pub links: Vec<Link>,
    pub actions: Vec<Action>,
}

/// The icons the contract names (`icons`); any other is drawn as `item`, the generic card's
/// fallback.
pub const ICONS: [&str; 30] = [
    "item",
    "receipt",
    "cart",
    "plane",
    "train",
    "car",
    "bed",
    "calendar",
    "clock",
    "document",
    "signature",
    "person",
    "people",
    "chat",
    "mail",
    "phone",
    "ticket",
    "chart",
    "image",
    "money",
    "box",
    "truck",
    "pin",
    "star",
    "bell",
    "check",
    "flag",
    "tag",
    "link",
    "folder",
];

/// The tones the contract names (`tones`); any other is drawn as `neutral`.
pub const TONES: [&str; 5] = ["done", "waiting_on_you", "in_progress", "failed", "neutral"];

/// The action ids this app answers. None yet: a taf's item never carries one, and a producer's is
/// answered on its own screen. An id outside this list draws no button.
pub const KNOWN_ACTIONS: [&str; 0] = [];

pub fn drawn_icon(icon: &str) -> &str {
    if ICONS.contains(&icon) {
        icon
    } else {
        "item"
    }
}

pub fn drawn_tone(tone: &str) -> &str {
    if TONES.contains(&tone) {
        tone
    } else {
        "neutral"
    }
}

fn escaped(v: &str) -> String {
    url::form_urlencoded::byte_serialize(v.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

/// `GET /v1/tafs/{id}/items`, and with a cursor the page after it.
pub fn path(taf: &str, cursor: Option<&str>) -> String {
    match cursor {
        Some(c) => format!("/v1/tafs/{}/items?cursor={}", escaped(taf), escaped(c)),
        None => format!("/v1/tafs/{}/items", escaped(taf)),
    }
}

/// What a read of the items comes to: a page; no items (a 404: none kept here, its switch off, an
/// older tafs cloud), drawn as nothing so the taf's page draws as before; or a failure, which
/// keeps what was drawn.
pub fn answer(status: u16, body: &[u8]) -> Option<Page> {
    match status {
        200 => serde_json::from_slice::<Value>(body).ok().map(|v| page(&v)),
        404 => Some(Page::default()),
        _ => None,
    }
}

/// What More draws: the items already drawn, then this page's others. Items come newest change
/// first, so one that changed between two reads can come back on the next page though it's drawn;
/// it stays where it was and is never drawn twice, as the Mac's More.
pub fn after(drawn: &[Item], page: &Page) -> Vec<Item> {
    let ids: std::collections::HashSet<&str> = drawn.iter().map(|i| i.id.as_str()).collect();
    drawn
        .iter()
        .chain(page.items.iter().filter(|i| !ids.contains(i.id.as_str())))
        .cloned()
        .collect()
}

/// A page's items; one that doesn't read as an item is left out, never the page.
pub fn page(answer: &Value) -> Page {
    Page {
        items: answer["items"]
            .as_array()
            .map(|a| a.iter().filter_map(read).collect())
            .unwrap_or_default(),
        next: text(answer, "next"),
    }
}

fn text(o: &Value, name: &str) -> Option<String> {
    o.get(name)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn list<'a>(o: &'a Value, name: &str) -> &'a [Value] {
    o.get(name)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

fn said(o: &Value, name: &str) -> Option<Said> {
    let s = o.get(name).filter(|s| s.is_object())?;
    Some(Said {
        text: text(s, "text")?,
        by: text(s, "by").unwrap_or_else(|| "taf".into()),
    })
}

fn state_of(o: &Value) -> Option<State> {
    let s = o.get("state").filter(|s| s.is_object())?;
    Some(State {
        code: text(s, "code")?,
        label: text(s, "label"),
        tone: text(s, "tone")?,
        note: said(s, "note"),
    })
}

fn value(v: &Value) -> Option<ItemValue> {
    Some(ItemValue {
        label: said(v, "label")?,
        display: text(v, "display")?,
        by: text(v, "by"),
    })
}

fn cells(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|c| c.as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn preview(o: &Value) -> Option<Preview> {
    let p = o.get("preview").filter(|p| p.is_object())?;
    let by = text(p, "by").unwrap_or_else(|| "taf".into());
    Some(match p.get("type").and_then(Value::as_str) {
        Some("text") => match text(p, "text") {
            Some(t) => Preview::Text(Said { text: t, by }),
            None => Preview::Unknown,
        },
        Some("table") => Preview::Table {
            columns: cells(&p["columns"]),
            rows: list(p, "rows")
                .iter()
                .filter(|r| r.is_array())
                .map(cells)
                .collect(),
            by,
        },
        Some("image" | "chart") => match (text(p, "src"), text(p, "alt")) {
            (Some(src), Some(alt)) => Preview::Picture { src, alt },
            _ => Preview::Unknown,
        },
        Some("products") => match (said(p, "how"), products(p)) {
            (Some(how), items) if !items.is_empty() => Preview::Products { how, items },
            _ => Preview::Unknown,
        },
        _ => Preview::Unknown,
    })
}

/// One served item, or `None` when what every card needs (its id, title, state, source line)
/// isn't there.
pub fn read(o: &Value) -> Option<Item> {
    let id = text(o, "id")?;
    let title = said(o, "title")?;
    let state = state_of(o)?;
    let source_line = text(&o["source"], "line")?;
    Some(Item {
        id,
        kind: text(o, "kind").unwrap_or_default(),
        kind_label: said(o, "kind_label").unwrap_or(Said {
            text: String::new(),
            by: "tafs".into(),
        }),
        icon: text(o, "icon").unwrap_or_default(),
        look: text(o, "look"),
        taf: text(o, "taf").unwrap_or_default(),
        title,
        state,
        source_line,
        headline: o.get("headline").filter(|h| h.is_object()).and_then(value),
        facts: list(o, "facts").iter().filter_map(value).collect(),
        preview: preview(o),
        steps: list(o, "steps")
            .iter()
            .filter_map(|s| {
                Some(Step {
                    text: text(s, "text")?,
                    by: text(s, "by").unwrap_or_else(|| "taf".into()),
                    state: state_of(s)?,
                    at_display: text(s, "at_display"),
                })
            })
            .collect(),
        steps_line: text(o, "steps_line"),
        links: list(o, "links")
            .iter()
            .filter_map(|l| {
                Some(Link {
                    text: text(l, "text")?,
                    host: text(l, "host")?,
                    url: text(l, "url")?,
                })
            })
            .collect(),
        actions: list(o, "actions")
            .iter()
            .filter_map(|a| {
                Some(Action {
                    id: text(a, "id")?,
                    label: text(a, "label")?,
                })
            })
            .collect(),
    })
}

/// The generic card an item makes: the one place an item becomes the card's parts. Its kind and
/// look are never read here, so two items that differ only there make the same card. An icon or
/// tone the contract doesn't name falls back, a preview of a type this app doesn't know is drawn
/// as nothing, and an action id this app doesn't answer draws no button.
pub fn card(item: &Item) -> Card {
    Card {
        icon: drawn_icon(&item.icon).to_string(),
        tone: drawn_tone(&item.state.tone).to_string(),
        kind_label: item.kind_label.clone(),
        title: item.title.clone(),
        state_label: item.state.label.clone(),
        note: item.state.note.clone(),
        source: item.source_line.clone(),
        headline: item.headline.clone(),
        facts: item.facts.clone(),
        preview: item
            .preview
            .clone()
            .filter(|p| !matches!(p, Preview::Unknown)),
        steps: item.steps.clone(),
        steps_line: item.steps_line.clone(),
        links: item.links.clone(),
        actions: item
            .actions
            .iter()
            .filter(|a| KNOWN_ACTIONS.contains(&a.id.as_str()))
            .cloned()
            .collect(),
    }
}

/// The address a link opens, as it was checked: https, to exactly the host the item names, with no
/// user info or port. Anything else is `None`: drawn as text, never opened. What opens is this
/// parsed address, never the served string, so the check and the launch read it the same way.
pub fn opened(link: &Link) -> Option<url::Url> {
    let u = url::Url::parse(&link.url).ok()?;
    let fits = u.scheme() == "https"
        && u.port().is_none()
        && u.username().is_empty()
        && u.password().is_none()
        && u.host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(&link.host));
    fits.then_some(u)
}

/// Whether a link opens (`opened`).
pub fn opens(link: &Link) -> bool {
    opened(link).is_some()
}

/// One part of a card, in the order it's drawn. Which parts a card has, and where, comes from the
/// fields its item fills (`layout`), never from its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The icon, the kind's label and the state's pill.
    Head,
    Title,
    /// The state's note, under the title.
    Note,
    /// A money, date or count, drawn large: its label small over its `display`.
    Headline,
    /// The quote, the table, the picture or the products, at the card's full width.
    Preview,
    /// The steps folded into a bar, one segment each in its tone, with `steps_line` and the
    /// current step's words: on the card.
    Progress,
    /// The facts in two columns, each label small over its `display`.
    Facts,
    /// Every step with its time: once the item is opened.
    Steps,
    /// Its links: once the item is opened.
    Links,
    /// The source line, last and small.
    Source,
}

/// How a card is laid out: its parts in order, and whether it's outlined because it waits on the
/// person. Made from the card alone, so two items that differ only in their kind or look are laid
/// out the same (the typed items mockup: "the card's layout follows its fields, never its kind").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub parts: Vec<Part>,
    pub outlined: bool,
}

/// The card's parts in the mockup's order (`design/typed-items-mockup`, frames 2 and 3), only the
/// ones its item fills. A picture leads, right under the title and note, as a file's first page
/// does; any other preview comes after the headline. On the card the steps fold into a bar and the
/// links wait for the opened item; `opened` draws every step with its time, then the links. Every
/// fact is on the card until tafs cloud serves which ones the card shows; the order is the one
/// served. An item that fills only a title and a state is drawn with its head, its title and its
/// source line, as before.
pub fn layout(card: &Card, opened: bool) -> Layout {
    let mut parts = vec![Part::Head, Part::Title];
    if card.note.is_some() {
        parts.push(Part::Note);
    }
    let picture = matches!(card.preview, Some(Preview::Picture { .. }));
    if picture {
        parts.push(Part::Preview);
    }
    if card.headline.is_some() {
        parts.push(Part::Headline);
    }
    if card.preview.is_some() && !picture {
        parts.push(Part::Preview);
    }
    if opened {
        if !card.facts.is_empty() {
            parts.push(Part::Facts);
        }
        if !card.steps.is_empty() {
            parts.push(Part::Steps);
        }
        if !card.links.is_empty() {
            parts.push(Part::Links);
        }
    } else {
        if !card.steps.is_empty() {
            parts.push(Part::Progress);
        }
        if !card.facts.is_empty() {
            parts.push(Part::Facts);
        }
    }
    parts.push(Part::Source);
    Layout {
        parts,
        outlined: card.tone == "waiting_on_you",
    }
}

/// The steps folded into a bar: each segment's tone, as drawn (`drawn_tone`), in the served order,
/// and the words under it, tafs cloud's `steps_line` then the current step's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    pub segments: Vec<String>,
    pub line: Option<String>,
    pub current: Option<Said>,
}

/// The card's bar, or `None` with no steps. The current step is the first that isn't done; when
/// every step is done, `steps_line` says so alone.
pub fn progress(card: &Card) -> Option<Progress> {
    if card.steps.is_empty() {
        return None;
    }
    let current = card
        .steps
        .iter()
        .find(|s| drawn_tone(&s.state.tone) != "done")
        .map(|s| Said {
            text: s.text.clone(),
            by: s.by.clone(),
        });
    Some(Progress {
        segments: card
            .steps
            .iter()
            .map(|s| drawn_tone(&s.state.tone).to_string())
            .collect(),
        line: card.steps_line.clone(),
        current,
    })
}
