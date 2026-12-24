//! When Coach's page reads planque's grants, whose words an approval card shows. They're read once
//! Coach's conversation is there, and again when the approval waiting names one they don't hold: Coach
//! asked for it since. A read that fails, or comes back without that grant, is tried again after a wait
//! that grows, so the card never stays without words until Coach is closed and opened.

use std::collections::HashMap;
use std::time::Duration;

/// The wait before a grant still missing is read for again: 5 s, then twice the last, up to a minute.
const FIRST_WAIT: u64 = 5;
const LONGEST_WAIT: u64 = 60;

#[derive(Debug, Default)]
pub struct GrantReads {
    began: u64,
    landed: u64,
    /// The grants read for, with how often each was still missing, and whether a read or a wait for it
    /// is under way.
    sought: HashMap<String, (u32, bool)>,
}

impl GrantReads {
    /// Whether to read now: the first time, or for a grant the waiting approval names (`unread`) with
    /// no read or wait for it under way.
    pub fn wanted(&mut self, unread: Option<&str>) -> bool {
        let first = self.began == 0;
        let asked = unread.is_some_and(|id| {
            let s = self.sought.entry(id.to_string()).or_default();
            !std::mem::replace(&mut s.1, true)
        });
        first || asked
    }

    /// A read begins; its number says which answers are newer.
    pub fn begin(&mut self) -> u64 {
        self.began += 1;
        self.began
    }

    /// Read `turn` answered with a list: kept unless a newer read's already landed. A newer read that has
    /// only begun, or that failed, never throws an answer away.
    pub fn land(&mut self, turn: u64) -> bool {
        let newer = turn > self.landed;
        if newer {
            self.landed = turn;
        }
        newer
    }

    /// Whether read `turn`, which failed, is news: not where a newer read's answer has landed since.
    pub fn failed(&self, turn: u64) -> bool {
        turn > self.landed
    }

    /// Read `turn` ended with `unread` still missing: how long to wait before reading for it again.
    /// None while a later read is still to end.
    pub fn wait_for(&mut self, turn: u64, unread: &str) -> Option<Duration> {
        if turn != self.began {
            return None;
        }
        let s = self.sought.entry(unread.to_string()).or_default();
        *s = (s.0 + 1, true);
        let wait = FIRST_WAIT.saturating_mul(1 << (s.0 - 1).min(6));
        Some(Duration::from_secs(wait.min(LONGEST_WAIT)))
    }

    /// Read `turn` ended with nothing missing: a grant that's missing again later is read for again, from the first wait.
    pub fn found(&mut self, turn: u64) {
        if turn == self.began {
            self.sought.clear();
        }
    }

    /// The wait for `unread` is over: the next `wanted` reads for it.
    pub fn waited(&mut self, unread: &str) {
        if let Some(s) = self.sought.get_mut(unread) {
            s.1 = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: a slow read fails after a newer one brought the list, and the card says again that it couldn't be read.
    #[test]
    fn an_older_read_that_fails_late_is_no_news() {
        let mut r = GrantReads::default();
        let (slow, quick) = (r.begin(), r.begin());
        assert!(r.failed(slow), "none has landed");
        assert!(r.land(quick));
        assert!(!r.failed(slow));
        let next = r.begin();
        assert!(r.failed(next), "a later one that fails is said");
    }

    #[test]
    fn read_once_then_for_each_grant_asked_for_since() {
        let mut r = GrantReads::default();
        assert!(r.wanted(None));
        r.begin();
        assert!(!r.wanted(None));
        assert!(r.wanted(Some("g2")));
        r.begin();
        // Each draw asks: a read under way isn't begun twice.
        assert!(!r.wanted(Some("g2")));
        assert!(r.wanted(Some("g3")));
    }

    /// Attack: a card comes over a request that was read for once already, and nothing reads it again.
    #[test]
    fn a_grant_found_and_missing_again_is_read_for_again() {
        let mut r = GrantReads::default();
        assert!(r.wanted(Some("g2")));
        let turn = r.begin();
        assert!(r.land(turn));
        r.found(turn);
        assert!(!r.wanted(None));
        assert!(r.wanted(Some("g2")));
        // An older read that ends says nothing of the one under way.
        r.begin();
        r.found(turn);
        assert!(!r.wanted(Some("g2")));
    }

    #[test]
    fn an_answer_gives_way_to_a_newer_answer_never_to_a_newer_question() {
        let mut r = GrantReads::default();
        let (first, second) = (r.begin(), r.begin());
        // The second has begun, and fails: the first's good answer is kept.
        assert!(r.land(first));
        let third = r.begin();
        assert!(r.land(third));
        // An older one that lands last changes nothing.
        assert!(!r.land(second));
    }

    #[test]
    fn a_grant_still_missing_is_read_for_again_after_a_wait_that_grows() {
        let mut r = GrantReads::default();
        assert!(r.wanted(Some("g2")));
        for wait in [5, 10, 20, 40, 60, 60] {
            let turn = r.begin();
            assert_eq!(r.wait_for(turn, "g2"), Some(Duration::from_secs(wait)));
            // Nothing is read during the wait, however often the page is drawn.
            assert!(!r.wanted(Some("g2")));
            r.waited("g2");
            assert!(r.wanted(Some("g2")));
        }
        // A read that ends while a later one is out leaves the wait to that one.
        let (older, newer) = (r.begin(), r.begin());
        assert_eq!(r.wait_for(older, "g2"), None);
        assert!(r.wait_for(newer, "g2").is_some());
    }
}
