//! With no internet, a message written in a chat waits there, plainly not sent yet, and goes by itself once it's back:
//! once, in the order written. Don't send puts its words back in the box. An approval never waits and never goes by itself.

use crate::coach_send::{new_message_id, too_long};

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

/// A message that waits, with its files `F`. Its id is its own from the start, so however often it's tried it's one message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message<F> {
    pub id: String,
    pub text: String,
    pub files: Vec<F>,
    /// It was on its way when the internet went: tafs cloud may have it, under its id.
    pub tried: bool,
}

/// What waits in one conversation, in the order written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting<F>(Vec<Message<F>>);

impl<F> Default for Waiting<F> {
    fn default() -> Self {
        Waiting(Vec::new())
    }
}

impl<F: Clone> Waiting<F> {
    pub fn all(&self) -> &[Message<F>] {
        &self.0
    }

    /// Whether what's written now waits too: with no internet, or behind what still waits, so nothing overtakes.
    pub fn waits(&self, here: bool) -> bool {
        !here || !self.0.is_empty()
    }

    /// Written with no internet. Nothing written and no file is no message.
    pub fn write(&mut self, text: &str, files: Vec<F>) -> bool {
        if text.trim().is_empty() && files.is_empty() {
            return false;
        }
        self.0.push(Message {
            id: new_message_id(),
            text: text.trim().to_string(),
            files,
            tried: false,
        });
        true
    }

    /// Cut off on its way: it waits before all others, under the id it went under.
    pub fn cut_off(&mut self, id: &str, text: &str, files: Vec<F>) {
        self.0.retain(|m| m.id != id);
        let message = Message {
            id: id.to_string(),
            text: text.to_string(),
            files,
            tried: true,
        };
        self.0.insert(0, message);
    }

    /// Don't send: the message leaves, for its words and files to go back in the box.
    pub fn dont_send(&mut self, id: &str) -> Option<Message<F>> {
        let at = self.0.iter().position(|m| m.id == id)?;
        Some(self.0.remove(at))
    }

    /// The next to go: the first that waits, with those after it that fit beside it, `most` files at most, under the first's
    /// id, since one sent behind another would find a run at work. One tried before goes as it was: tafs cloud may have it.
    pub fn next(&mut self, here: bool, most: usize) -> Option<Message<F>> {
        if !here || self.0.is_empty() {
            return None;
        }
        let mut whole = self.0.remove(0);
        while !whole.tried {
            let Some(then) = self.0.first().filter(|m| !m.tried) else {
                break;
            };
            let text = [whole.text.as_str(), then.text.as_str()]
                .into_iter()
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            if too_long(&text) || whole.files.len() + then.files.len() > most {
                break;
            }
            whole.files.extend(self.0.remove(0).files);
            whole.text = text;
        }
        Some(whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(w: &Waiting<u8>) -> Vec<&str> {
        w.all().iter().map(|m| m.text.as_str()).collect()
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
        let mut w = Waiting::default();
        assert!(!w.waits(true) && w.waits(false));
        assert!(!w.write("  ", vec![]));
        assert!(
            w.write("Add the plumber ", vec![1])
                && w.write("", vec![2])
                && w.write("for tomorrow", vec![])
        );
        assert!(w.waits(true), "what's written now doesn't overtake");
        let first = w.all()[0].id.clone();
        assert_eq!(w.next(false, 5), None);
        let m = w.next(true, 5).unwrap();
        assert_eq!(
            (m.id, m.text.as_str(), m.files),
            (first, "Add the plumber\nfor tomorrow", vec![1, 2])
        );
        assert_eq!(w.next(true, 5), None);
    }

    #[test]
    fn one_that_doesnt_fit_beside_the_first_goes_after_it() {
        let mut w = Waiting::default();
        w.write("a", vec![1, 2]);
        w.write("b", vec![3]);
        assert_eq!(w.next(true, 2).unwrap().text, "a");
        assert_eq!(w.next(true, 2).unwrap().text, "b");
        w.write(&"x".repeat(1500), vec![]);
        w.write(&"y".repeat(500), vec![]);
        assert_eq!(
            w.next(true, 5).unwrap().text.len(),
            1500,
            "2,001 with the line between"
        );
        assert_eq!(texts(&w), ["y".repeat(500)]);
    }

    #[test]
    fn one_cut_off_on_its_way_goes_first_and_as_it_was() {
        let mut w = Waiting::<u8>::default();
        w.write("then this", vec![]);
        w.cut_off("m1", "this", vec![]);
        w.cut_off("m1", "this", vec![]);
        assert_eq!(texts(&w), ["this", "then this"]);
        let m = w.next(true, 5).unwrap();
        assert_eq!((m.id.as_str(), m.text.as_str()), ("m1", "this"));
        assert_eq!(w.next(true, 5).unwrap().text, "then this");
    }

    #[test]
    fn dont_send_gives_back_the_words_and_nothing_goes() {
        let mut w = Waiting::default();
        w.write("no", vec![7]);
        w.write("yes", vec![]);
        let id = w.all()[0].id.clone();
        let back = w.dont_send(&id).unwrap();
        assert_eq!((back.text.as_str(), back.files), ("no", vec![7]));
        assert_eq!(w.dont_send(&id), None);
        assert_eq!(w.next(true, 5).unwrap().text, "yes");
    }
}
