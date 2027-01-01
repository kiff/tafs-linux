//! The first screens, "First you understand. Then you're asked.": their pages, order, words and
//! where each button leads, read from the shared flow (`contracts/flows/welcome.json`, `pages`).
//! No page's words or order are written here or in the app.

use std::sync::OnceLock;

use serde::Deserialize;

const FLOW: &str = include_str!("../../../shared/contracts/flows/welcome.json");

/// When a page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum When {
    /// Right after a sign-in, when tafs cloud says so (`first_welcome::decide`).
    SignedIn,
    /// The Card of their first taf is about to be approved, whatever they've read ([`card_goes`]).
    FirstCard,
    /// Before the first fingerprint, passkey or key asked for.
    FirstYes,
}

/// Where a button leads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub enum To {
    /// Coach's own box.
    Coach,
    /// What they were about to approve, with that sheet's own button.
    Approve,
    /// Where they were, with nothing approved.
    Back,
    /// Another page, by its id.
    Page(String),
}

impl From<String> for To {
    fn from(s: String) -> To {
        match s.as_str() {
            "coach" => To::Coach,
            "approve" => To::Approve,
            "back" => To::Back,
            _ => To::Page(s),
        }
    }
}

/// A button: its words' key (none where the sheet has its own) and where it leads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Button {
    pub words: Option<String>,
    pub to: To,
    /// Where it leads instead once the page on the yes is read.
    pub read: Option<To>,
}

impl Button {
    pub fn leads(&self, yes_read: bool) -> &To {
        self.read.as_ref().filter(|_| yes_read).unwrap_or(&self.to)
    }
}

/// A line of the example chat, by who says it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Said {
    pub from: String,
    pub words: String,
}

/// The note under a page's words.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Note {
    pub title: String,
    pub body: String,
}

/// A page's words, by their keys.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Words {
    pub title: String,
    pub body: Vec<String>,
    pub note: Option<Note>,
}

/// The page on the yes says its words for the device that will sign.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct BySigner {
    pub phone: Words,
    pub computer: Words,
    pub key: Words,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Page {
    pub id: String,
    pub when: When,
    pub picture: String,
    #[serde(default)]
    pub chat: Vec<Said>,
    title: Option<String>,
    #[serde(default)]
    body: Vec<String>,
    on: Option<BySigner>,
    pub back: Option<String>,
    pub leave: Button,
    pub go: Button,
    pub other: Option<Button>,
}

/// What signs a yes given from this computer: the person's phone, or their security key here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signer {
    Phone,
    Key,
}

impl Page {
    /// The page's words, for the device that will sign.
    pub fn words(&self, signer: Signer) -> Words {
        match (&self.on, signer) {
            (Some(on), Signer::Phone) => on.phone.clone(),
            (Some(on), Signer::Key) => on.key.clone(),
            (None, _) => Words {
                title: self.title.clone().unwrap_or_default(),
                body: self.body.clone(),
                note: None,
            },
        }
    }
}

/// Every page, in the file's order.
pub fn all() -> &'static [Page] {
    #[derive(Deserialize)]
    struct Pages {
        order: Vec<Page>,
    }
    #[derive(Deserialize)]
    struct Flow {
        pages: Pages,
    }
    static PAGES: OnceLock<Vec<Page>> = OnceLock::new();
    PAGES.get_or_init(|| {
        serde_json::from_str::<Flow>(FLOW)
            .expect("contracts/flows/welcome.json")
            .pages
            .order
    })
}

/// The pages shown at one moment, in order.
pub fn at(when: When) -> Vec<&'static Page> {
    all().iter().filter(|p| p.when == when).collect()
}

/// Where "Looks right" leads on a taf's own Card, when that page shows: only for the first taf they approve, whatever
/// they've read before it. `tafs_approved`: how many the app's list says they approved already.
pub fn card_goes(tafs_approved: usize, yes_read: bool) -> Option<&'static To> {
    match card(tafs_approved, yes_read, false) {
        (true, to) => to,
        _ => None,
    }
}

static APPROVE: To = To::Approve;

/// Whether a taf's own Card gets its page, and where Approve goes (the shared flow's `first_card`):
/// a draft KIFF reads with no Card to issue (its `no_tools`, a taf with no app) gets no page, and
/// Approve goes straight to the approval, whose own words say it has none. Otherwise the page is
/// the first taf's alone, as `card_goes`.
pub fn card(tafs_approved: usize, yes_read: bool, no_card: bool) -> (bool, Option<&'static To>) {
    if no_card {
        return (false, Some(&APPROVE));
    }
    match at(When::FirstCard).into_iter().next() {
        Some(page) if tafs_approved == 0 => (true, Some(page.go.leads(yes_read))),
        _ => (false, None),
    }
}

/// A page by its id.
pub fn page(id: &str) -> Option<&'static Page> {
    all().iter().find(|p| p.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::{WordBook, SHIPPED};

    #[test]
    fn two_pages_after_a_sign_in_then_coach() {
        let first = at(When::SignedIn);
        assert_eq!(
            first.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            ["taf", "coach_page"]
        );
        // Each leads to the next, and the last, like Skip on either, to Coach's box.
        assert_eq!(first[0].go.to, To::Page(first[1].id.clone()));
        assert_eq!(first[1].go.to, To::Coach);
        assert!(first.iter().all(|p| p.leave.to == To::Coach));
        assert_eq!(first[1].back.as_deref(), Some("taf"));
        assert_eq!(first[1].chat.len(), 3);
    }

    #[test]
    fn every_button_leads_to_a_page_that_is_there() {
        for p in all() {
            let mut to = vec![&p.leave.to, &p.go.to];
            to.extend(p.other.as_ref().map(|b| &b.to));
            for t in to {
                if let To::Page(id) = t {
                    assert!(page(id).is_some(), "{} leads to {id}", p.id);
                }
            }
            assert!(p.back.as_deref().is_none_or(|b| page(b).is_some()));
        }
    }

    /// Nobody is asked for a yes before they've been told what it is: no page before the one on
    /// the yes leads to an approval.
    #[test]
    fn only_the_page_on_the_yes_goes_on_to_approve() {
        for p in all() {
            let asks = [Some(&p.leave), Some(&p.go), p.other.as_ref()]
                .into_iter()
                .flatten()
                .any(|b| b.to == To::Approve);
            assert_eq!(asks, p.when == When::FirstYes, "{}", p.id);
        }
    }

    #[test]
    fn every_language_has_every_page() {
        for lang in SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            for p in all() {
                for signer in [Signer::Phone, Signer::Key] {
                    let said = p.words(signer);
                    let mut keys = vec![said.title];
                    keys.extend(said.body);
                    keys.extend(said.note.into_iter().flat_map(|n| [n.title, n.body]));
                    keys.extend(p.chat.iter().map(|c| c.words.clone()));
                    keys.extend(
                        [Some(&p.leave), Some(&p.go), p.other.as_ref()]
                            .into_iter()
                            .flatten()
                            .filter_map(|b| b.words.clone()),
                    );
                    for k in keys {
                        let line = w
                            .line(&k)
                            .unwrap_or_else(|e| panic!("{lang} {}: {e}", p.id));
                        assert!(!line.is_empty(), "{lang}: {k}");
                    }
                }
            }
        }
    }
}
