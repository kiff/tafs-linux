//! What a held money call moves, as KIFF read it (`moves`, cloud#736), as Android's `HeldMoves`
//! and the iPhone's: `read` with KIFF's own `text` ("€20.00"), or not read, when KIFF couldn't
//! read an amount in a currency. Fails closed (the Money ruling 7789898845): a `moves` KIFF sent
//! that doesn't read in its shape is not read too, so the parameters' figure never comes back by
//! way of a shape the app can't read. Only no `moves`, or a JSON null, is none, for an older KIFF,
//! and the card is then as before. A held call's amount is otherwise KIFF's own, never a figure
//! worked out here.

use serde_json::Value;

/// KIFF's `moves` on a held call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldMoves {
    pub read: bool,
    /// KIFF's text for the amount, without direction characters; set only when `read`.
    pub text: Option<String>,
}

impl HeldMoves {
    /// A `moves` that says, or by its shape shows, that KIFF's amount can't be read.
    pub fn unread() -> Self {
        HeldMoves {
            read: false,
            text: None,
        }
    }
}

/// The `moves` on a hold or a brief decision, read apart, never a failed hold: none when there's
/// none or it is null; else KIFF's own, and not read for any shape [`read`] doesn't read.
pub fn of(v: &Value) -> Option<HeldMoves> {
    if v.is_null() {
        return None;
    }
    Some(read(v).unwrap_or_else(HeldMoves::unread))
}

/// KIFF's `moves` object in its shape, or none for any other: `read` a boolean; when true, `minor` and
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
