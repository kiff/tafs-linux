//! What a held money call moves, as KIFF read it (`moves`, cloud#736), as Android's `HeldMoves`
//! and the iPhone's: `read` with KIFF's own `text` ("€20.00"), or not read, when KIFF couldn't
//! read an amount in a currency. Read only in KIFF's shape: anything else is none, and the card
//! is as before. A held call's amount is then KIFF's own, never a figure worked out here.

use serde_json::Value;

/// KIFF's `moves` on a held call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldMoves {
    pub read: bool,
    /// KIFF's text for the amount, without direction characters; set only when `read`.
    pub text: Option<String>,
}

/// KIFF's `moves` object, or none for any other shape: `read` a boolean; when true, `minor` and
/// `scale` whole numbers from 0, `currency` three capital letters, and `text` that isn't blank.
pub fn read(v: &Value) -> Option<HeldMoves> {
    let o = v.as_object()?;
    let read = o.get("read")?.as_bool()?;
    if !read {
        return Some(HeldMoves {
            read: false,
            text: None,
        });
    }
    o.get("minor")?.as_u64()?;
    o.get("scale")?.as_u64()?;
    let currency = o.get("currency")?.as_str()?;
    if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let text = crate::held::visible(o.get("text")?.as_str()?)
        .trim()
        .to_string();
    (!text.is_empty()).then_some(HeldMoves {
        read: true,
        text: Some(text),
    })
}

#[cfg(test)]
mod tests;
