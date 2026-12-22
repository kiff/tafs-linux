//! Photos in a chat, seen and opened (the page of kiff/tafs, the same in every app): which of a message's files are drawn as
//! pictures, how large, and what the opened one's Zoom and arrows do. The drawing is the app's.

use chrono::{DateTime, Datelike, TimeZone};

use crate::coach::Attachment;
use crate::words::{WordBook, WordsError};

/// The kinds drawn as pictures: those this app decodes itself (`pictures`), by the kind tafs cloud keeps. Any other image
/// stays a file, with its icon and its name.
pub fn is_photo(media_type: &str) -> bool {
    let kind = media_type.split(';').next().unwrap_or("").trim();
    ["image/jpeg", "image/png", "image/gif", "image/webp"]
        .iter()
        .any(|k| kind.eq_ignore_ascii_case(k))
}

/// A message's photos, and its other files, each in the order it was sent in.
pub fn apart(files: &[Attachment]) -> (Vec<Attachment>, Vec<Attachment>) {
    files.iter().cloned().partition(|f| is_photo(&f.media_type))
}

/// A picture's size in the thread, 4 by 3: one alone larger, several two across.
pub fn cell(photos: usize) -> (i32, i32) {
    if photos == 1 {
        (280, 210)
    } else {
        (184, 138)
    }
}

/// How many stand side by side.
pub const ACROSS: u32 = 2;

/// When a photo was sent, under it once opened, in the account's zone: the time, with its date for any other day than today.
pub fn sent<T: TimeZone, U: TimeZone>(
    w: &WordBook,
    at: &DateTime<T>,
    now: &DateTime<U>,
) -> Result<String, WordsError> {
    let time = crate::chat_time::time(w.language(), at);
    let (day, today) = (crate::account_time::day(at), crate::account_time::day(now));
    if day == today {
        return w.get("attachment.sent_at", &[("time", &time)]);
    }
    let date = crate::chat_time::dated(w.language(), day, day.year() != today.year());
    w.get("attachment.sent_on", &[("date", &date), ("time", &time)])
}

/// The opened photo's Zoom, in the menu's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Zoom {
    /// The whole photo in the window, never larger than itself.
    #[default]
    Fit,
    /// One of its pixels to one of the screen's.
    Actual,
    Double,
}

impl Zoom {
    pub const ALL: [Zoom; 3] = [Zoom::Fit, Zoom::Actual, Zoom::Double];

    /// The size to draw a photo of `width` by `height` at, in `room`: in points, on a screen of `scale` pixels to one.
    pub fn size(self, width: i32, height: i32, room: (f64, f64), scale: i32) -> (i32, i32) {
        let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
        let actual = 1.0 / f64::from(scale.max(1));
        let by = match self {
            Zoom::Fit => (room.0.max(1.0) / w).min(room.1.max(1.0) / h).min(actual),
            Zoom::Actual => actual,
            Zoom::Double => 2.0 * actual,
        };
        (
            (w * by).round().max(1.0) as i32,
            (h * by).round().max(1.0) as i32,
        )
    }
}

/// The photo an arrow goes to, from the one at `at` of `of`: none past either end, so its arrow isn't drawn.
pub fn beside(at: usize, of: usize, next: bool) -> Option<usize> {
    if next {
        Some(at + 1).filter(|n| *n < of)
    } else {
        at.checked_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: &str, media_type: &str) -> Attachment {
        Attachment {
            id: id.into(),
            kind: "file".into(),
            media_type: media_type.into(),
            name: id.into(),
            size: 1,
        }
    }

    #[test]
    fn a_photo_is_drawn_and_any_other_file_stays_as_it_is() {
        let sent = [
            file("a", "image/jpeg"),
            file("b", "application/pdf"),
            file("c", "IMAGE/PNG; charset=binary"),
            // An image this app can't decode, and one that can hold a script.
            file("d", "image/heic"),
            file("e", "image/svg+xml"),
        ];
        let ids = |f: &[Attachment]| f.iter().map(|f| f.id.clone()).collect::<Vec<_>>();
        let (photos, files) = apart(&sent);
        assert_eq!(ids(&photos), ["a", "c"]);
        assert_eq!(ids(&files), ["b", "d", "e"]);
        assert!(cell(1).0 > cell(2).0 && cell(2) == cell(5));
    }

    #[test]
    fn a_photo_from_another_day_says_its_date() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let at = |s: &str| s.parse::<DateTime<chrono::Utc>>().unwrap();
        let sent = |day: &str| {
            sent(
                &w,
                &at(&format!("{day}T12:00:00Z")),
                &at("2026-12-22T13:00:00Z"),
            )
            .unwrap()
        };
        let today = sent("2026-12-22");
        assert!(
            today.starts_with("sent at ") && !today.contains("Dec"),
            "{today}"
        );
        let before = sent("2026-12-21");
        assert!(
            before.contains("Dec 21 at ") && !before.contains("2026"),
            "{before}"
        );
        assert!(sent("2025-12-21").contains("2025"));
    }

    #[test]
    fn zoom_shows_it_whole_then_as_it_is_then_twice() {
        let room = (800.0, 600.0);
        assert_eq!(Zoom::Fit.size(4000, 3000, room, 1), (800, 600));
        assert_eq!(Zoom::Fit.size(1000, 3000, room, 1), (200, 600));
        // A small one is never blown up.
        assert_eq!(Zoom::Fit.size(100, 50, room, 1), (100, 50));
        assert_eq!(Zoom::Actual.size(4000, 3000, room, 1), (4000, 3000));
        assert_eq!(Zoom::Double.size(100, 50, room, 1), (200, 100));
        // Two of the screen's pixels to a point: its own pixels, so half the points.
        assert_eq!(Zoom::Actual.size(4000, 3000, room, 2), (2000, 1500));
        assert_eq!(Zoom::Fit.size(100, 50, room, 2), (50, 25));
        assert_eq!(Zoom::Fit.size(0, 0, (0.0, 0.0), 0), (1, 1));
    }

    #[test]
    fn the_arrows_stop_at_the_first_and_the_last() {
        assert_eq!((beside(0, 3, false), beside(0, 3, true)), (None, Some(1)));
        assert_eq!((beside(2, 3, false), beside(2, 3, true)), (Some(1), None));
        assert_eq!((beside(0, 1, false), beside(0, 1, true)), (None, None));
    }
}
