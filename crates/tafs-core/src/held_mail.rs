//! A held mail send as it will leave, as the iPad's `HeldMail` (kiff/tafs docs/approvals.md, the
//! held mail card): KIFF's `mail` on the held call, read from the call's own arguments. Every
//! field is drawn as sent: the app works nothing out, and an address, subject or body never reads
//! as checked beyond what KIFF says. And whether a held call reads whole (`partlyRead`): one where
//! something the owner must see before saying yes was sent but can't be read is Refuse only.

use crate::held::{taf_words, visible, CardException};
use crate::words::{WordBook, WordsError};
use serde_json::Value;

/// A file on a held mail send: the taf's own label for it, the file the mail app actually attaches
/// (`s3key`), and its size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldMailFile {
    pub name: String,
    pub file: String,
    pub size: Option<i64>,
}

/// `HeldMail`: To, Cc, Bcc and From whole, the subject on one line, the body with its breaks, the
/// files, and KIFF's three flags. `html` is shown as written, never rendered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldMail {
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub from: Option<String>,
    pub subject: Option<String>,
    pub body: String,
    pub html: bool,
    pub attachments: Vec<HeldMailFile>,
    pub reply: bool,
    pub draft: bool,
    pub signature: bool,
}

/// A field as Swift's decoder checks an optional one: absent, null, or of its shape.
fn optional(o: &serde_json::Map<String, Value>, name: &str, fits: impl Fn(&Value) -> bool) -> bool {
    o.get(name).is_none_or(|v| v.is_null() || fits(v))
}

/// Text with something left to draw.
fn shown_text(v: &Value) -> bool {
    v.as_str()
        .is_some_and(|s| taf_words(Some(s), usize::MAX).is_some())
}

/// A size as KIFF writes it: a whole number not below zero, or its digits in a string.
fn size_reads(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_i64().is_some_and(|n| n >= 0),
        Value::String(s) => digits(s).is_some(),
        _ => false,
    }
}

fn digits(s: &str) -> Option<i64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}

/// `MailBlock`, read whole or not at all: To with at least one address and none empty, Cc and Bcc
/// as lists of text, From, Subject and the format as text, the body, each file with its name and
/// the file it sends (and a size that's a count), and the three flags as yes or no.
pub fn mail_reads(v: &Value) -> bool {
    let Some(m) = v.as_object() else {
        return false;
    };
    let file = |f: &Value| {
        f.as_object().is_some_and(|f| {
            f.get("name").is_some_and(shown_text)
                && f.get("s3key").is_some_and(shown_text)
                && optional(f, "size", size_reads)
        })
    };
    let texts = |l: &Value| l.as_array().is_some_and(|a| a.iter().all(Value::is_string));
    m.get("to")
        .and_then(Value::as_array)
        .is_some_and(|to| !to.is_empty() && to.iter().all(shown_text))
        && ["cc", "bcc"].iter().all(|f| optional(m, f, texts))
        && ["from", "subject", "format"]
            .iter()
            .all(|f| optional(m, f, Value::is_string))
        && m.get("body").is_some_and(Value::is_string)
        && optional(m, "attachments", |l| {
            l.as_array().is_some_and(|a| a.iter().all(file))
        })
        && ["reply", "draft", "signature"]
            .iter()
            .all(|f| optional(m, f, Value::is_boolean))
}

/// `visibleLines`: [`visible`], keeping the text's line breaks. "\r\n" and "\r" are one break;
/// every other control character still becomes a space.
pub fn visible_lines(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .split('\n')
        .map(visible)
        .collect::<Vec<_>>()
        .join("\n")
}

impl HeldMail {
    /// The hold's `mail`, read whole or not at all ([`mail_reads`]): none when it isn't sent or
    /// doesn't read, never the hold. Each address, From and file line without direction marks and
    /// trimmed; the subject on one line, its breaks as spaces; the body with its breaks.
    pub fn of(mail: &Value) -> Option<HeldMail> {
        if !mail_reads(mail) {
            return None;
        }
        let shown = |s: &str| visible(s).trim().to_string();
        let text = |name: &str| mail.get(name).and_then(Value::as_str);
        let flag = |name: &str| mail.get(name).and_then(Value::as_bool).unwrap_or(false);
        let list = |name: &str| -> Vec<String> {
            mail.get(name)
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(shown).collect())
                .unwrap_or_default()
        };
        let attachments = mail
            .get("attachments")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|f| HeldMailFile {
                        name: shown(f["name"].as_str().unwrap_or_default()),
                        file: shown(f["s3key"].as_str().unwrap_or_default()),
                        size: match &f["size"] {
                            Value::Number(n) => n.as_i64(),
                            Value::String(s) => digits(s),
                            _ => None,
                        },
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(HeldMail {
            to: list("to"),
            cc: list("cc"),
            bcc: list("bcc"),
            from: text("from").map(shown),
            subject: text("subject")
                .map(|s| shown(&s.replace("\r\n", " ").replace(['\n', '\r'], " "))),
            body: visible_lines(text("body").unwrap_or_default()),
            html: text("format") == Some("html"),
            attachments,
            reply: flag("reply"),
            draft: flag("draft"),
            signature: flag("signature"),
        })
    }

    /// To, and Cc, Bcc and From when sent, then the subject: each its label, its value whole, and
    /// the name of its widget.
    pub fn fields(&self, w: &WordBook) -> Result<Vec<(String, String, &'static str)>, WordsError> {
        let mut fields = vec![(w.line("needs_you.mail.to")?, self.to.join(", "), "to")];
        if !self.cc.is_empty() {
            fields.push((w.line("needs_you.mail.cc")?, self.cc.join(", "), "cc"));
        }
        if !self.bcc.is_empty() {
            fields.push((w.line("needs_you.mail.bcc")?, self.bcc.join(", "), "bcc"));
        }
        if let Some(from) = &self.from {
            fields.push((w.line("needs_you.mail.from")?, from.clone(), "from"));
        }
        if let Some(subject) = &self.subject {
            fields.push((
                w.line("needs_you.mail.subject")?,
                subject.clone(),
                "subject",
            ));
        }
        Ok(fields)
    }

    /// What the call does besides send, in the card's words, when KIFF says so.
    pub fn flags(&self, w: &WordBook) -> Result<Vec<String>, WordsError> {
        [
            (self.reply, "needs_you.mail.reply"),
            (self.draft, "needs_you.mail.draft"),
            (self.signature, "needs_you.mail.signature"),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, key)| w.line(key))
        .collect()
    }
}

/// A file's two lines: the taf's own label ("Attached by the taf: agenda.pdf"), then the file it
/// sends, whole, with its size in the person's language after it ("File it sends: … · 2 kB").
/// Never drawn as a checked file.
pub fn file_lines(w: &WordBook, file: &HeldMailFile) -> Result<(String, String), WordsError> {
    let sends = w.get("needs_you.mail.attached_file", &[("file", &file.file)])?;
    Ok((
        w.get("needs_you.mail.attached_by_taf", &[("name", &file.name)])?,
        match file.size {
            Some(size) => format!("{sends} · {}", crate::files::size(w.language(), size)),
            None => sends,
        },
    ))
}

/// `partlyRead`, by the same field list on every app, from KIFF's `withHeldWords`: something the
/// owner must see before saying yes was sent but can't be read here. KIFF's line for the call
/// (`summary`), the amount and its text, every argument written out (`details`, where a send's
/// recipient is), the mail, and whether KIFF could read the arguments at all. A field that's absent
/// or null is no field. KIFF's argument lines with no arguments to match count too; arguments that
/// aren't an object leave the hold unread already. The taf's own words count neither way. KIFF's
/// words for why it's held (`reason_text`) must be there too: a hold without them, or with none
/// that show once drawn (`held::shown`), is Refuse only, as on the iPhone (`partlyRead`'s `kiffReason == nil`), since the
/// owner can't read why.
pub fn partly_read(e: &CardException) -> bool {
    let unread = |v: &Value, reads: &dyn Fn(&Value) -> bool| !v.is_null() && !reads(v);
    unread(&e.summary, &Value::is_string)
        || unread(&e.held_amount, &amount_reads)
        || unread(&e.amount_text, &Value::is_string)
        || unread(&e.details, &|v| {
            v.as_array().is_some_and(|a| a.iter().all(Value::is_string))
        })
        || unread(&e.mail, &mail_reads)
        || unread(&e.arguments_unavailable, &Value::is_boolean)
        || e.arguments_unavailable == Value::Bool(true)
        || e.details.as_array().is_some_and(|a| !a.is_empty()) && e.arguments.is_none()
        || crate::held::shown(e.reason_text.as_deref()).is_none()
}

/// KIFF's amount as it sends it, as the iPad's `HeldAmount`: the minor units, their unit (none or
/// text), and decimal places, each a whole number.
fn amount_reads(v: &Value) -> bool {
    let whole = |v: &Value| v.as_f64().is_some_and(|d| d == d.floor() && d.abs() < 9e15);
    v.as_object().is_some_and(|o| {
        o.get("minor").is_some_and(whole)
            && optional(o, "unit", Value::is_string)
            && o.get("scale").is_some_and(whole)
    })
}

#[cfg(test)]
mod tests;
