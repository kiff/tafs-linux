//! What's written in Coach's box, kept for the conversation it was written in. A conversation has
//! one box from the moment it opens; the id tafs cloud gives it later is noted beside the box and
//! never moves it, so words typed after Send stay. Whoever holds a box, a page or a send on its way,
//! holds its `BoxId`: none of this knows which box is on screen. Two boxes that turn out to be the
//! same chat's become one, and an id of either finds it.

use crate::coach::Attachment;
use crate::coach_send::{ChatTarget, Unsent};

/// A message whose words came back, as it was sent. It may have arrived all the same (a connection
/// lost before the answer), so the same words and files go again under its own id, which tafs cloud
/// acts on once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CameBack {
    pub text: String,
    pub files: Vec<Attachment>,
    /// Its `client_message_id`.
    pub id: String,
}

/// Where a box was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// Coach as it was, before its latest chat is known.
    Latest,
    /// A new conversation, on no taf.
    New,
    /// A new conversation that improves the taf of this id.
    Improve(String),
    /// One of Coach's chats, by its session.
    Chat(String),
}

#[derive(Debug, Clone)]
enum Slot {
    Kept {
        place: Place,
        /// Its first message is on its way: the next new conversation is another one.
        sending: bool,
        words: String,
        /// The message these words are, until they're edited.
        came_back: Option<CameBack>,
        /// What was sent from here and didn't go: its rows under the thread, until each is sent or deleted.
        unsent: Vec<Unsent>,
    },
    /// The same chat as another box, which has its words.
    Joined(usize),
    /// Its chat was deleted for good.
    Gone,
}

/// One conversation's box, in one sign-in's run of them: after a sign-out it names none.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct BoxId {
    run: u64,
    at: usize,
}

/// Coach's boxes while a person is signed in.
#[derive(Debug, Clone, Default)]
pub struct Boxes {
    run: u64,
    kept: Vec<Slot>,
}

/// Both, the first written first: nothing the person wrote goes without them seeing it.
fn both(first: String, then: &str) -> String {
    match (first.trim().is_empty(), then.trim().is_empty()) {
        (true, _) => then.to_string(),
        (_, true) => first,
        _ => format!("{first}\n{then}"),
    }
}

impl Boxes {
    /// The conversation opened at `place`: its own box as it was left, or an empty one.
    pub fn open(&mut self, place: Place) -> BoxId {
        let at = self.waiting(&place, None).unwrap_or_else(|| {
            self.kept.push(Slot::Kept {
                place,
                sending: false,
                words: String::new(),
                came_back: None,
                unsent: Vec::new(),
            });
            self.kept.len() - 1
        });
        self.id(at)
    }

    /// The box `id` is now, once joined with another; none after a sign-out, or once its chat is deleted.
    pub fn now(&self, id: BoxId) -> Option<BoxId> {
        self.at(id).map(|at| self.id(at))
    }

    pub fn words(&self, id: BoxId) -> &str {
        match self.at(id).map(|at| &self.kept[at]) {
            Some(Slot::Kept { words, .. }) => words,
            _ => "",
        }
    }

    /// The messages of box `id` that didn't go.
    pub fn unsent(&self, id: BoxId) -> &[Unsent] {
        match self.at(id).map(|at| &self.kept[at]) {
            Some(Slot::Kept { unsent, .. }) => unsent,
            _ => &[],
        }
    }

    /// The conversations in which a message waits for the internet, `but` for the one on screen, whose page sends its own; each
    /// with where it goes. An improvement's first message never waits: it has no id of its own.
    pub fn waiting_away(&self, but: Option<BoxId>) -> Vec<(BoxId, ChatTarget)> {
        let shown = but.and_then(|b| self.at(b));
        self.kept
            .iter()
            .enumerate()
            .filter_map(|(at, s)| match s {
                Slot::Kept { place, unsent, .. }
                    if Some(at) != shown && crate::waiting::count(unsent) > 0 =>
                {
                    let target = match place {
                        Place::Chat(session) => ChatTarget::coach(false, Some(session)),
                        Place::New => ChatTarget::coach(true, None),
                        Place::Latest => ChatTarget::coach(false, None),
                        Place::Improve(_) => return None,
                    };
                    Some((self.id(at), target))
                }
                _ => None,
            })
            .collect()
    }

    /// The conversation in box `id` shows `rows` as not sent now.
    pub fn keep_unsent(&mut self, id: BoxId, rows: &[Unsent]) {
        if let Some(Slot::Kept { unsent, .. }) = self.at(id).map(|at| &mut self.kept[at]) {
            if unsent != rows {
                *unsent = rows.to_vec();
            }
        }
    }

    /// What the person typed, or an opener's words for it: once edited, a new message.
    pub fn write(&mut self, id: BoxId, to: &str) {
        if let Some(Slot::Kept {
            words, came_back, ..
        }) = self.at(id).map(|at| &mut self.kept[at])
        {
            if words != to {
                *came_back = None;
            }
            *words = to.to_string();
        }
    }

    /// The id to send `text` and `files` under, where they're a message that came back to box `id` and
    /// wasn't touched since.
    pub fn again(&self, id: BoxId, text: &str, files: &[Attachment]) -> Option<String> {
        match self.at(id).map(|at| &self.kept[at]) {
            Some(Slot::Kept {
                came_back: Some(m), ..
            }) if m.text == text.trim() && m.files == files => Some(m.id.clone()),
            _ => None,
        }
    }

    /// A message leaves box `id`: what's typed there now is this conversation's, and the next new one
    /// has a box of its own.
    pub fn sending(&mut self, id: BoxId) {
        let Some(at) = self.at(id) else { return };
        if let Slot::Kept { place, sending, .. } = &mut self.kept[at] {
            *sending = matches!(place, Place::New | Place::Improve(_));
        }
    }

    /// The conversation in box `id` is tafs cloud's chat `session`. Where that chat has a box already,
    /// it's the one that stays: what was written here since goes after what it held.
    pub fn named(&mut self, id: BoxId, session: &str) {
        let Some(at) = self.at(id) else { return };
        let chat = Place::Chat(session.to_string());
        if let Some(noted) = self.waiting(&chat, Some(at)) {
            let (since, rows) = self.join(at, noted);
            if let Slot::Kept { words, unsent, .. } = &mut self.kept[noted] {
                *words = both(std::mem::take(words), &since);
                unsent.extend(rows);
            }
        } else if let Slot::Kept { place, sending, .. } = &mut self.kept[at] {
            (*place, *sending) = (chat, false);
        }
    }

    /// The message that left box `id` made no chat: the box is again where it was opened, before what's
    /// in one opened there since.
    pub fn not_sent(&mut self, id: BoxId) {
        let Some(at) = self.at(id) else { return };
        let place = match &mut self.kept[at] {
            Slot::Kept { place, sending, .. } if *sending => {
                *sending = false;
                place.clone()
            }
            _ => return,
        };
        if let Some(since) = self.waiting(&place, Some(at)) {
            let (before, rows) = self.join(at, since);
            if let Slot::Kept { words, unsent, .. } = &mut self.kept[since] {
                *words = both(before, words);
                unsent.splice(0..0, rows);
            }
        }
    }

    /// The words a send didn't take, back in the box they came from, before what's been written since.
    /// `message`: what it was, where it was tried.
    pub fn give_back(&mut self, id: BoxId, sent: &str, message: Option<CameBack>) {
        if let Some(Slot::Kept {
            words, came_back, ..
        }) = self.at(id).map(|at| &mut self.kept[at])
        {
            *words = both(sent.to_string(), words);
            *came_back = message;
        }
    }

    /// The chat `session` deleted for good: its box goes with what was in it. The box it was, if any.
    pub fn deleted(&mut self, session: &str) -> Option<BoxId> {
        let at = self.waiting(&Place::Chat(session.to_string()), None)?;
        self.kept[at] = Slot::Gone;
        Some(self.id(at))
    }

    /// Signed out: nothing written for the last account stays, and nothing still on its way to one of
    /// its boxes reaches the next account's.
    pub fn forget(&mut self) {
        *self = Boxes {
            run: self.run + 1,
            kept: Vec::new(),
        };
    }

    fn id(&self, at: usize) -> BoxId {
        BoxId { run: self.run, at }
    }

    /// Where box `id` is kept, while its sign-in lasts.
    fn at(&self, id: BoxId) -> Option<usize> {
        let mut at = (id.run == self.run && id.at < self.kept.len()).then_some(id.at)?;
        while let Slot::Joined(to) = self.kept[at] {
            at = to;
        }
        (!matches!(self.kept[at], Slot::Gone)).then_some(at)
    }

    /// The box a conversation opened at `wanted` has, `but` for one.
    fn waiting(&self, wanted: &Place, but: Option<usize>) -> Option<usize> {
        self.kept.iter().enumerate().position(|(at, s)| {
            Some(at) != but
                && matches!(s, Slot::Kept { place, sending: false, .. } if place == wanted)
        })
    }

    /// Box `at` is box `to` from now on; the words and the unsent messages it held.
    fn join(&mut self, at: usize, to: usize) -> (String, Vec<Unsent>) {
        match std::mem::replace(&mut self.kept[at], Slot::Joined(to)) {
            Slot::Kept { words, unsent, .. } => (words, unsent),
            Slot::Joined(_) | Slot::Gone => (String::new(), Vec::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn improve(id: &str) -> Place {
        Place::Improve(id.into())
    }

    fn chat(id: &str) -> Place {
        Place::Chat(id.into())
    }

    fn left(b: &mut Boxes, place: Place) -> String {
        let at = b.open(place);
        b.words(at).to_string()
    }

    fn row(id: u64, text: &str) -> Unsent {
        Unsent {
            id,
            text: text.into(),
            why: "No connection".into(),
            at: chrono::DateTime::UNIX_EPOCH,
            halted: None,
            settle: None,
            busy: false,
            client_id: Some(format!("m{id}")),
            waits: crate::coach_send::Waits::No,
            files: Vec::new(),
        }
    }

    /// Attack: what waits in a chat that isn't on screen goes nowhere, or into another chat, or a refused one goes by itself.
    #[test]
    fn what_waits_away_goes_to_its_own_chat() {
        let mut b = Boxes::default();
        let (one, new, shown) = (
            b.open(Place::Chat("s1".into())),
            b.open(Place::New),
            b.open(Place::Chat("s2".into())),
        );
        let refused = b.open(Place::Chat("s3".into()));
        let mut waits = row(1, "Hi");
        waits.waits = crate::coach_send::Waits::Written;
        for id in [one, new, shown] {
            b.keep_unsent(id, std::slice::from_ref(&waits));
        }
        b.keep_unsent(refused, &[row(2, "no")]);
        let away = b.waiting_away(Some(shown));
        assert_eq!(away.len(), 2);
        assert_eq!((away[0].0, away[0].1.session.as_deref()), (one, Some("s1")));
        assert_eq!(
            (away[1].0, away[1].1.session.as_deref(), away[1].1.new_chat),
            (new, None, true)
        );
        assert_eq!(b.waiting_away(None).len(), 3);
        b.forget();
        assert!(b.waiting_away(None).is_empty());
    }

    /// A message that didn't go waits in the conversation it was sent from: another opened in between shows none of it,
    /// and coming back finds it, to retry under the id it had.
    #[test]
    fn a_message_that_didnt_go_waits_in_its_conversation() {
        let mut b = Boxes::default();
        let first = b.open(chat("s1"));
        b.keep_unsent(first, &[row(1, "Refund the last order")]);
        let other = b.open(chat("s2"));
        assert!(b.unsent(other).is_empty());
        let back = b.open(chat("s1"));
        assert_eq!(b.unsent(back), [row(1, "Refund the last order")]);
        // Sent, or deleted: gone from here too.
        b.keep_unsent(back, &[]);
        assert!(b.unsent(first).is_empty());
        // A new conversation's own, kept when its chat gets its name, and joined with what that chat had.
        let new = b.open(Place::New);
        b.keep_unsent(new, &[row(3, "And this one")]);
        b.sending(new);
        b.keep_unsent(first, &[row(2, "Refund this one")]);
        b.named(new, "s1");
        let ids = |b: &Boxes, at| b.unsent(at).iter().map(|u| u.id).collect::<Vec<_>>();
        assert_eq!(ids(&b, first), [2, 3]);
        assert_eq!(ids(&b, new), [2, 3]);
        // Nothing of it stays after a deletion or a sign-out.
        b.deleted("s1");
        let again = b.open(chat("s1"));
        assert!(b.unsent(again).is_empty());
        b.keep_unsent(again, &[row(4, "x")]);
        b.forget();
        assert!(b.unsent(again).is_empty());
        let next = b.open(chat("s1"));
        assert!(b.unsent(next).is_empty());
    }

    #[test]
    fn a_job_written_for_one_taf_never_waits_for_another() {
        let mut b = Boxes::default();
        let new = b.open(Place::New);
        b.write(new, "Chase late invoices.");
        let bookings = b.open(improve("bookings"));
        assert_eq!(b.words(bookings), "");
        b.write(bookings, "Ask me first.");
        assert_eq!(left(&mut b, improve("refunds")), "");
        // Back to each: what was written is there.
        assert_eq!(left(&mut b, Place::New), "Chase late invoices.");
        assert_eq!(left(&mut b, improve("bookings")), "Ask me first.");
    }

    #[test]
    fn words_typed_before_the_chat_has_its_id_stay() {
        let mut b = Boxes::default();
        let new = b.open(Place::New);
        b.sending(new);
        b.write(new, "only up to €50");
        b.named(new, "s1");
        assert_eq!(b.words(new), "only up to €50");
        // The next new conversation is empty, and the chat opened by its id has its words.
        assert_eq!(left(&mut b, Place::New), "");
        assert_eq!(left(&mut b, chat("s1")), "only up to €50");
    }

    #[test]
    fn a_new_conversation_left_before_its_answer_keeps_its_words_from_the_next() {
        let mut b = Boxes::default();
        let first = b.open(Place::New);
        b.sending(first);
        b.write(first, "only up to €50");
        let second = b.open(Place::New);
        assert_eq!(b.words(second), "");
        b.write(second, "Book the van.");
        // The first one's answer names the first one's box, whichever is on screen.
        b.named(first, "s1");
        assert_eq!(b.words(second), "Book the van.");
        assert_eq!(left(&mut b, Place::New), "Book the van.");
        assert_eq!(left(&mut b, chat("s1")), "only up to €50");
    }

    #[test]
    fn a_late_answer_names_its_own_box_and_leaves_the_one_on_screen() {
        let mut b = Boxes::default();
        let first = b.open(chat("s1"));
        b.write(first, "and the invoices");
        // Coach closed, and opened again to improve a taf: another page, another box.
        let second = b.open(improve("bookings"));
        b.write(second, "Ask me first.");
        b.named(first, "s1");
        assert_eq!(b.words(second), "Ask me first.");
        assert_eq!(left(&mut b, improve("bookings")), "Ask me first.");
        assert_eq!(left(&mut b, chat("s1")), "and the invoices");
    }

    #[test]
    fn the_latest_chat_keeps_its_older_box_and_what_was_typed_while_it_was_read() {
        for (older, typed, shows) in [
            ("", "", ""),
            ("older", "", "older"),
            ("", "newer", "newer"),
            ("older", "newer", "older\nnewer"),
        ] {
            let mut b = Boxes::default();
            let noted = b.open(chat("s1"));
            b.write(noted, older);
            let latest = b.open(Place::Latest);
            b.write(latest, typed);
            b.named(latest, "s1");
            assert_eq!(b.now(latest), Some(noted));
            assert_eq!(b.words(latest), shows);
            // One box from here on, by either id, and the next opening waits on a box of its own.
            b.write(latest, "both");
            assert_eq!(b.words(noted), "both");
            assert_eq!(left(&mut b, Place::Latest), "");
            assert_eq!(left(&mut b, chat("s1")), "both");
        }
    }

    #[test]
    fn a_failed_send_gives_its_words_back_where_they_were_written() {
        let mut b = Boxes::default();
        let from = b.open(improve("bookings"));
        b.write(from, "");
        b.sending(from);
        let other = b.open(improve("refunds"));
        b.not_sent(from);
        b.give_back(from, "Move Tuesday's booking", None);
        assert_eq!(b.words(other), "");
        assert_eq!(left(&mut b, improve("bookings")), "Move Tuesday's booking");
        // Something written since is kept too, after them.
        b.write(from, "and tell them");
        b.give_back(from, "Move it", None);
        assert_eq!(b.words(from), "Move it\nand tell them");
    }

    #[test]
    fn a_new_conversation_that_was_never_made_joins_the_one_opened_since() {
        let mut b = Boxes::default();
        let first = b.open(Place::New);
        b.sending(first);
        b.write(first, "only up to €50");
        let second = b.open(Place::New);
        b.write(second, "Book the van.");
        b.not_sent(first);
        b.give_back(first, "Set up refunds", None);
        assert_eq!(
            b.words(second),
            "Set up refunds\nonly up to €50\nBook the van."
        );
        assert_eq!(b.now(first), Some(second));
    }

    #[test]
    fn words_that_came_back_go_again_as_the_same_message_until_theyre_edited() {
        let message = |text: &str| CameBack {
            text: text.into(),
            files: vec![],
            id: "m1".into(),
        };
        let mut b = Boxes::default();
        let from = b.open(chat("s1"));
        b.give_back(
            from,
            " Refund the last order ",
            Some(message("Refund the last order")),
        );
        let again = |b: &Boxes, text: &str| b.again(from, text, &[]);
        // Shown again as they are: still that message, and only with the same words and files.
        b.write(from, " Refund the last order ");
        assert_eq!(again(&b, " Refund the last order "), Some("m1".into()));
        assert_eq!(again(&b, "Refund the last two"), None);
        let file = Attachment {
            id: "f1".into(),
            kind: "file".into(),
            name: "a.txt".into(),
            media_type: "text/plain".into(),
            size: 1,
        };
        assert_eq!(b.again(from, "Refund the last order", &[file]), None);
        // Emptied, then the same words typed: the person asks for it once more.
        b.write(from, "");
        b.write(from, "Refund the last order");
        assert_eq!(again(&b, "Refund the last order"), None);
        // Come back in front of something typed since: another message.
        b.write(from, "and the next");
        b.give_back(from, "Refund it", Some(message("Refund it")));
        assert_eq!(again(&b, "Refund it\nand the next"), None);
    }

    #[test]
    fn a_deleted_chat_takes_its_box_with_it() {
        let mut b = Boxes::default();
        let latest = b.open(Place::Latest);
        let noted = b.open(chat("s1"));
        b.write(noted, "and the invoices");
        b.named(latest, "s1");
        let other = b.open(chat("s2"));
        b.write(other, "Book the van.");
        assert_eq!(b.deleted("s1"), Some(noted));
        assert_eq!(b.deleted("s1"), None);
        // By either id, and for what's still on its way to it.
        for gone in [latest, noted] {
            b.give_back(gone, "Refund it", None);
            assert_eq!((b.now(gone), b.words(gone)), (None, ""));
        }
        assert_eq!(left(&mut b, chat("s1")), "");
        assert_eq!(b.words(other), "Book the van.");
    }

    #[test]
    fn nothing_of_one_account_reaches_the_next() {
        let mut b = Boxes::default();
        let from = b.open(Place::New);
        b.write(from, "Set up refunds");
        b.sending(from);
        b.forget();
        let next = b.open(Place::New);
        assert_eq!(b.words(next), "");
        // The last account's send ends after the next one signed in.
        b.not_sent(from);
        b.give_back(from, "Set up refunds", None);
        b.named(from, "s1");
        b.write(from, "refunds");
        assert_eq!(b.now(from), None);
        assert_eq!(b.words(next), "");
        assert_eq!(left(&mut b, chat("s1")), "");
    }
}
