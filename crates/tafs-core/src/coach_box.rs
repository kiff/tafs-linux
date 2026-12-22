//! What's written in Coach's box, kept for the conversation it was written in. A conversation has
//! one box from the moment it opens; the id tafs cloud gives it later is noted beside the box and
//! never moves it, so words typed after Send, or while the latest chat is still being read, stay.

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
struct Kept {
    place: Place,
    words: String,
}

/// One conversation's box, in one sign-in's run of them: after a sign-out it names none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BoxId {
    run: u64,
    at: usize,
}

/// Coach's boxes while a person is signed in, and which one is on screen.
#[derive(Debug, Clone)]
pub struct Boxes {
    run: u64,
    kept: Vec<Kept>,
    shown: usize,
}

impl Default for Boxes {
    fn default() -> Boxes {
        Boxes {
            run: 0,
            kept: vec![Kept {
                place: Place::Latest,
                words: String::new(),
            }],
            shown: 0,
        }
    }
}

impl Boxes {
    /// Opens the conversation at `place`: its own box as it was left, or an empty one.
    pub fn open(&mut self, place: Place) -> &str {
        self.shown = match self.kept.iter().position(|k| k.place == place) {
            Some(at) => at,
            None => {
                self.kept.push(Kept {
                    place,
                    words: String::new(),
                });
                self.kept.len() - 1
            }
        };
        self.words()
    }

    /// The box on screen, to give words back to later: a send that fails after the person has gone
    /// to another conversation puts them where they were written.
    pub fn shown(&self) -> BoxId {
        BoxId {
            run: self.run,
            at: self.shown,
        }
    }

    /// Signed out: nothing written for the last account stays, and nothing still on its way to one of
    /// its boxes reaches the next account's.
    pub fn forget(&mut self) {
        *self = Boxes {
            run: self.run + 1,
            ..Boxes::default()
        };
    }

    /// Where box `id` is kept, while its sign-in lasts.
    fn at(&self, id: BoxId) -> Option<usize> {
        (id.run == self.run && id.at < self.kept.len()).then_some(id.at)
    }

    pub fn words(&self) -> &str {
        &self.kept[self.shown].words
    }

    /// What the person typed, or an opener's words for it.
    pub fn write(&mut self, words: &str) {
        self.kept[self.shown].words = words.to_string();
    }

    /// The conversation in box `of` is tafs cloud's chat `session`. Its box stays its own. Where
    /// that chat had one already (read as the latest after it was opened by name), the words typed
    /// now stand, and the older ones fill a box still empty: that older box, for its files to follow.
    pub fn named(&mut self, of: BoxId, session: &str) -> Option<BoxId> {
        let of = self.at(of)?;
        let place = Place::Chat(session.to_string());
        if self.kept[of].place == place {
            return None;
        }
        let older = self.kept.iter().position(|k| k.place == place);
        if let Some(older) = older {
            let words = std::mem::take(&mut self.kept[older].words);
            if self.kept[of].words.is_empty() {
                self.kept[of].words = words;
            }
            // Left with no conversation: `Latest` is only ever the first box of a run.
            self.kept[older].place = Place::Latest;
        }
        self.kept[of].place = place;
        older.map(|at| BoxId { run: self.run, at })
    }

    /// The words a send didn't take, back in the box they came from, unless something has been
    /// written there since.
    pub fn give_back(&mut self, to: BoxId, words: &str) {
        let Some(to) = self.at(to) else { return };
        let k = &mut self.kept[to];
        if k.words.is_empty() {
            k.words = words.to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn improve(id: &str) -> Place {
        Place::Improve(id.into())
    }

    #[test]
    fn a_job_written_for_one_taf_never_waits_for_another() {
        let mut b = Boxes::default();
        b.open(Place::New);
        b.write("Chase late invoices.");
        assert_eq!(b.open(improve("bookings")), "");
        b.write("Ask me first.");
        assert_eq!(b.open(improve("refunds")), "");
        // Back to each: what was written is there.
        assert_eq!(b.open(Place::New), "Chase late invoices.");
        assert_eq!(b.open(improve("bookings")), "Ask me first.");
    }

    #[test]
    fn words_typed_before_the_chat_has_its_id_stay() {
        let mut b = Boxes::default();
        b.open(Place::New);
        let sent_from = b.shown();
        b.write("");
        b.write("only up to €50");
        assert_eq!(b.named(sent_from, "s1"), None);
        assert_eq!(b.words(), "only up to €50");
        // The next new conversation is empty, and the chat opened by its id has its words.
        assert_eq!(b.open(Place::New), "");
        assert_eq!(b.open(Place::Chat("s1".into())), "only up to €50");
    }

    #[test]
    fn words_typed_while_the_latest_chat_is_read_stay() {
        let mut b = Boxes::default();
        b.write("How is it going?");
        b.named(b.shown(), "s1");
        assert_eq!(b.words(), "How is it going?");
        b.open(Place::New);
        assert_eq!(b.open(Place::Chat("s1".into())), "How is it going?");
    }

    #[test]
    fn an_older_box_of_the_same_chat_is_never_lost_nor_put_over_newer_words() {
        for (typed, shows) in [("", "older"), ("newer", "newer")] {
            let mut b = Boxes::default();
            b.open(Place::Chat("s1".into()));
            let older = b.shown();
            b.write("older");
            b.open(Place::New);
            b.write(typed);
            assert_eq!(b.named(b.shown(), "s1"), Some(older));
            assert_eq!(b.words(), shows);
            assert_eq!(b.open(Place::Chat("s1".into())), shows);
        }
    }

    #[test]
    fn nothing_of_one_account_reaches_the_next() {
        let mut b = Boxes::default();
        b.open(Place::New);
        b.write("Set up refunds");
        let from = b.shown();
        b.forget();
        assert_eq!(b.words(), "");
        assert_eq!(b.open(Place::New), "");
        // The last account's send fails after the next one signed in.
        b.give_back(from, "Set up refunds");
        assert_eq!(b.named(from, "s1"), None);
        assert_eq!(b.words(), "");
        assert_eq!(b.open(Place::Chat("s1".into())), "");
    }

    #[test]
    fn a_failed_send_gives_the_words_back_where_they_were_written() {
        let mut b = Boxes::default();
        b.open(Place::New);
        b.write("Set up refunds");
        let from = b.shown();
        b.write("");
        b.open(improve("bookings"));
        b.give_back(from, "Set up refunds");
        assert_eq!(b.words(), "");
        assert_eq!(b.open(Place::New), "Set up refunds");
        // Written since: the newer words stand.
        b.write("Something else");
        b.give_back(from, "Set up refunds");
        assert_eq!(b.words(), "Something else");
    }
}
