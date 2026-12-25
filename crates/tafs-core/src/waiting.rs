//! With no internet, a message written in a chat waits there, plainly not sent yet, and goes by itself once it's back:
//! once, in the order written. Don't send puts its words back in the box. An approval never waits and never goes by itself.
//! What waits is kept with the messages that didn't go ([`Unsent`]), so it stays with its conversation.

use chrono::{DateTime, Utc};

use crate::attach::Pending;
use crate::coach_send::{new_message_id, too_long, Unsent, Waits};

/// The one quiet line above a chat's box while there's no internet, by its words' key.
pub fn line(here: bool, waiting: usize) -> Option<&'static str> {
    match (here, waiting) {
        (true, _) => None,
        (false, 0) => Some("chat.offline.line"),
        (false, _) => Some("chat.offline.waiting"),
    }
}

/// Approve is off with no internet: the words under it, by their key.
pub fn approve_off(here: bool) -> Option<&'static str> {
    (!here).then_some("chat.offline.approve")
}

/// What closing tafs asks first while something waits (`waiting`: in any chat): its sentence, the button that keeps it open, which
/// is the one Return presses, and the one that closes. What waits is kept in the running app alone, so closed, it isn't sent.
pub fn on_closing(waiting: usize) -> Option<[&'static str; 3]> {
    (waiting > 0).then_some([
        "chat.offline.close_waiting",
        "chat.offline.keep_open",
        "chat.offline.close_anyway",
    ])
}

/// How many of a chat's rows wait for the internet.
pub fn count(rows: &[Unsent]) -> usize {
    rows.iter().filter(|u| u.waits != Waits::No).count()
}

/// Whether what's written now waits too: with no internet, or behind what still waits, so nothing overtakes.
pub fn waits(here: bool, rows: &[Unsent]) -> bool {
    !here || count(rows) > 0
}

/// A row for `text`, written with no internet. Its id is its own from the start, so however often it's tried it's one message.
pub fn row(id: u64, text: &str, files: Vec<Pending>, now: DateTime<Utc>) -> Unsent {
    Unsent {
        id,
        text: text.trim().into(),
        why: String::new(),
        at: now,
        halted: None,
        settle: None,
        busy: false,
        client_id: Some(new_message_id()),
        waits: Waits::Written,
        files,
    }
}

/// The next to go, out of `rows`: the first that waits, with those after it that fit beside it, under the first's id, since
/// one sent behind another would find a run at work. One tried before goes as it was: tafs cloud may have it under its id. One with
/// files goes alone, and only once they're all up: what's written after it waits with it.
pub fn next(here: bool, rows: &mut Vec<Unsent>) -> Option<Unsent> {
    if !here {
        return None;
    }
    let first = rows.iter().position(|u| u.waits != Waits::No)?;
    rows[first].attachments()?;
    let mut whole = rows.remove(first);
    while whole.waits == Waits::Written && whole.files.is_empty() {
        let Some(at) = rows.iter().position(|u| u.waits != Waits::No) else {
            break;
        };
        let text = format!("{}\n{}", whole.text, rows[at].text);
        if rows[at].waits == Waits::Tried || !rows[at].files.is_empty() || too_long(&text) {
            break;
        }
        rows.remove(at);
        whole.text = text;
    }
    Some(whole)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: i64) -> DateTime<Utc> {
        DateTime::from_timestamp(s, 0).unwrap()
    }

    fn rows(texts: &[&str]) -> Vec<Unsent> {
        texts
            .iter()
            .zip(1..)
            .map(|(t, n)| row(n, t, vec![], at(n as i64)))
            .collect()
    }

    #[test]
    fn the_line_says_what_waits_and_goes_when_the_internet_is_back() {
        assert_eq!(line(true, 0), None);
        assert_eq!(line(true, 2), None);
        assert_eq!(line(false, 0), Some("chat.offline.line"));
        assert_eq!(line(false, 1), Some("chat.offline.waiting"));
        assert_eq!(approve_off(true), None);
        assert_eq!(approve_off(false), Some("chat.offline.approve"));
    }

    #[test]
    fn what_waits_goes_once_in_order_as_one_message() {
        let mut r = rows(&["Add the plumber ", "for tomorrow"]);
        assert!(waits(false, &[]) && !waits(true, &[]));
        assert!(waits(true, &r), "what's written now doesn't overtake");
        let id = r[0].client_id.clone();
        assert!(id.is_some() && id != r[1].client_id);
        assert_eq!(next(false, &mut r), None);
        let m = next(true, &mut r).unwrap();
        assert_eq!(
            (m.text.as_str(), m.client_id),
            ("Add the plumber\nfor tomorrow", id)
        );
        assert_eq!(next(true, &mut r), None);
    }

    #[test]
    fn one_that_was_refused_waits_for_its_person_alone() {
        let mut r = rows(&["refused", "this one"]);
        r[0].waits = Waits::No;
        assert_eq!(count(&r), 1);
        assert_eq!(next(true, &mut r).unwrap().text, "this one");
        assert_eq!(next(true, &mut r), None);
        assert_eq!(r.len(), 1);
        assert!(!waits(true, &r));
    }

    #[test]
    fn one_cut_off_on_its_way_goes_as_it_was() {
        let mut r = rows(&["this", "then this", "and this"]);
        r[0].waits = Waits::Tried;
        assert_eq!(next(true, &mut r).unwrap().text, "this");
        assert_eq!(next(true, &mut r).unwrap().text, "then this\nand this");
        let mut r = rows(&["first", "cut off"]);
        r[1].waits = Waits::Tried;
        assert_eq!(next(true, &mut r).unwrap().text, "first");
    }

    /// Attack: somebody writes on a train, closes tafs and thinks it went. Asked once, in every language, and only while
    /// something waits.
    #[test]
    fn closing_asks_only_while_something_waits_and_says_that_it_wont_be_sent() {
        use crate::words::{WordBook, SHIPPED};
        assert_eq!(on_closing(0), None);
        let [line, keep, close] = on_closing(1).unwrap();
        assert_eq!(on_closing(3), Some([line, keep, close]));
        let en = WordBook::load(&WordBook::default_root(), "en").unwrap();
        assert!(en.line(line).unwrap().contains("it won't be sent"));
        for lang in SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            assert!(w.line(line).unwrap().contains("tafs"), "{lang}");
            assert_ne!(w.line(keep).unwrap(), w.line(close).unwrap(), "{lang}");
        }
    }

    #[test]
    fn a_photo_goes_with_its_message_once_its_up_and_nothing_overtakes_it() {
        let up = Pending::up(&crate::coach::Attachment {
            id: "att1".into(),
            kind: "image".into(),
            media_type: "image/jpeg".into(),
            name: "lunch.jpg".into(),
            size: 3,
        });
        let mut going = up.clone();
        going.state = crate::attach::State::Uploading;
        let mut r = rows(&["Lunch on Friday", "and this"]);
        r[0].files = vec![up.clone(), going];
        assert_eq!(next(true, &mut r), None);
        assert_eq!(count(&r), 2);
        r[0].files = vec![up.clone()];
        let m = next(true, &mut r).unwrap();
        assert_eq!(
            (m.text.as_str(), m.attachments().unwrap()[0].id.as_str()),
            ("Lunch on Friday", "att1")
        );
        assert_eq!(next(true, &mut r).unwrap().text, "and this");
        let mut r = rows(&["first", "with a photo"]);
        r[1].files = vec![up];
        assert_eq!(next(true, &mut r).unwrap().text, "first");
    }

    #[test]
    fn two_too_long_together_go_apart() {
        let mut r = rows(&[&"x".repeat(1500), &"y".repeat(500)]);
        assert_eq!(next(true, &mut r).unwrap().text.len(), 1500);
        assert_eq!(next(true, &mut r).unwrap().text.len(), 500);
    }
}
