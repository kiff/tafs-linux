//! The guide that adds a phone, for a computer that can't take the yes that's wanted: its steps, their order, words and ways
//! out, read from the shared flow (`contracts/flows/welcome.json`, `pages.guide`). No step's words or order are written here
//! or in the app.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::words::{WordBook, WordsError};

const FLOW: &str = include_str!("../../../shared/contracts/flows/welcome.json");

/// Where a step's button, or what it waits for, leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum To {
    /// The step after it.
    Next,
    /// Closed, with nothing approved.
    Back,
    /// What wanted a yes goes on.
    Approve,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Button {
    pub words: String,
    pub to: To,
}

/// A line of a step's list: `with` names what fills it, by the keys of the words.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Line {
    pub words: String,
    #[serde(default)]
    pub with: BTreeMap<String, String>,
}

/// The code to compare on both screens.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Check {
    pub words: String,
    pub with: Vec<String>,
}

/// What a step waits for, and where it leads once it's there.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Waits {
    pub words: Option<String>,
    pub to: To,
}

/// The line on what wanted a yes when the guide opened.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Waited {
    pub words: String,
    pub with: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Step {
    pub id: String,
    pub picture: String,
    pub title: String,
    #[serde(default)]
    pub body: Vec<String>,
    #[serde(default)]
    pub list: Vec<Line>,
    pub check: Option<Check>,
    pub back: Option<String>,
    pub leave: Option<Button>,
    pub go: Option<Button>,
    pub waits: Option<Waits>,
    pub waited: Option<Waited>,
}

#[derive(Deserialize)]
struct Guide {
    device: Device,
    read_just_now: ReadJustNow,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Device {
    phone_signs: Vec<String>,
}

#[derive(Deserialize)]
struct ReadJustNow {
    leaves_out: String,
}

fn guide() -> &'static Guide {
    #[derive(Deserialize)]
    struct Pages {
        guide: Guide,
    }
    #[derive(Deserialize)]
    struct Flow {
        pages: Pages,
    }
    static GUIDE: OnceLock<Guide> = OnceLock::new();
    GUIDE.get_or_init(|| {
        serde_json::from_str::<Flow>(FLOW)
            .expect("contracts/flows/welcome.json")
            .pages
            .guide
    })
}

/// The steps this computer shows, in order: their phone signs. Somebody who read what a yes is a moment ago (`read_just_now`)
/// begins at the step after it.
pub fn steps(read_just_now: bool) -> Vec<&'static Step> {
    let g = guide();
    g.device
        .phone_signs
        .iter()
        .filter(|id| !(read_just_now && **id == g.read_just_now.leaves_out))
        .filter_map(|id| g.steps.iter().find(|s| s.id == *id))
        .collect()
}

impl Line {
    /// The line, filled with the words it names.
    pub fn said(&self, w: &WordBook) -> Result<String, WordsError> {
        let with = self
            .with
            .iter()
            .map(|(hole, key)| Ok((hole.as_str(), w.line(key)?)))
            .collect::<Result<Vec<_>, WordsError>>()?;
        let with: Vec<(&str, &str)> = with.iter().map(|(h, s)| (*h, s.as_str())).collect();
        w.get(&self.words, &with)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(read_just_now: bool) -> Vec<&'static str> {
        steps(read_just_now).iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn a_computer_shows_the_four_steps_and_three_to_somebody_who_just_read_the_first() {
        assert_eq!(ids(false), ["yes", "phone", "add", "done"]);
        assert_eq!(ids(true), ["phone", "add", "done"]);
    }

    /// Attack: Later, or a wait that ends, approves something. Only the last step's button goes on to the approval.
    #[test]
    fn only_the_last_steps_button_goes_on_to_what_wanted_a_yes() {
        for s in steps(false) {
            let last = s.id == "done";
            assert_eq!(
                s.leave.as_ref().map(|b| b.to),
                (!last).then_some(To::Back),
                "{}",
                s.id
            );
            let on =
                s.go.as_ref()
                    .map(|b| b.to)
                    .or(s.waits.as_ref().map(|x| x.to));
            assert_eq!(
                on,
                Some(if last { To::Approve } else { To::Next }),
                "{}",
                s.id
            );
        }
    }

    /// Attack: a phone is added with no code to compare, and it's somebody else's computer.
    #[test]
    fn the_step_with_the_pairing_code_has_the_code_to_compare() {
        let add = steps(false).into_iter().find(|s| s.id == "add").unwrap();
        assert_eq!(add.check.as_ref().unwrap().words, "pair.check_code_lead");
        assert!(add.waits.is_some() && add.go.is_none());
    }

    #[test]
    fn every_line_is_said_whole_in_every_language() {
        let root = WordBook::default_root();
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&root, lang).unwrap();
            for s in steps(false) {
                for k in std::iter::once(&s.title).chain(&s.body) {
                    assert!(!w.line(k).unwrap().is_empty(), "{lang} {k}");
                }
                for l in &s.list {
                    let said = l.said(&w).unwrap();
                    assert!(!said.is_empty() && !said.contains('{'), "{lang}: {said}");
                }
            }
        }
    }
}
