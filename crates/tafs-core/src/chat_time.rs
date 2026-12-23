//! When each chat message was sent (kiff/tafs docs/chat.md, "When each message was sent"), as the
//! iPad's, Android's and Windows' `ChatTime`: a small time under each message, and a header where
//! a day starts: Today, Yesterday, then the date with its weekday in the language's own order
//! ("Wed, Nov 18"), with the year when it isn't this one. Times follow this computer's 12- or
//! 24-hour setting, in the app's language; days and times are the account's zone. It replaces the
//! time drawn between parts an hour apart.

use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, TimeZone, Timelike};
use icu::datetime::fieldsets;
use icu::datetime::{DateTimeFormatter, DateTimeFormatterPreferences, NoCalendarFormatter};
use icu::locale::preferences::extensions::unicode::keywords::HourCycle;

use crate::words::{WordBook, WordsError};

/// This computer's clock: 24 hours until the desktop says 12.
static TWENTY_FOUR: AtomicBool = AtomicBool::new(true);

/// Draws every chat time from now on on a 24-hour clock, or a 12-hour one. Read from the desktop's
/// setting when the app starts and each time it changes.
pub fn use_clock(twenty_four: bool) {
    TWENTY_FOUR.store(twenty_four, Ordering::Relaxed);
}

/// Whether chat times are drawn on a 24-hour clock.
pub fn twenty_four() -> bool {
    TWENTY_FOUR.load(Ordering::Relaxed)
}

/// GNOME's `clock-format` (`org.gnome.desktop.interface`): `12h` is a 12-hour clock; `24h`, or a
/// value it doesn't know, 24 hours.
pub fn twenty_four_from(clock_format: &str) -> bool {
    clock_format != "12h"
}

/// The time under a message: "14:05", or "2:05 PM" on a 12-hour computer, in the app's language
/// and the account's zone.
pub fn time<T: TimeZone>(language: &str, at: &DateTime<T>) -> String {
    time_of(
        language,
        crate::account_time::local(at).time(),
        twenty_four(),
    )
}

/// A time of day on the clock asked for, in the language's own words for it ("2:05 PM",
/// "下午2:05", "14:05").
pub fn time_of(language: &str, at: NaiveTime, twenty_four: bool) -> String {
    let fallback = || {
        if twenty_four {
            at.format("%H:%M").to_string()
        } else {
            at.format("%-I:%M %p").to_string()
        }
    };
    let Ok(t) = icu::time::Time::try_new(at.hour() as u8, at.minute() as u8, 0, 0) else {
        return fallback();
    };
    let mut prefs = DateTimeFormatterPreferences::from(&crate::locale::locale(language));
    prefs.hour_cycle = Some(if twenty_four {
        HourCycle::H23
    } else {
        HourCycle::H12
    });
    match NoCalendarFormatter::try_new(prefs, fieldsets::T::hm()) {
        Ok(f) => f.format(&t).to_string(),
        Err(_) => fallback(),
    }
}

/// The header where a day starts, in the account's zone: Today, Yesterday, else the date with its
/// weekday, and its year when it isn't this one.
pub fn day<T: TimeZone, U: TimeZone>(
    w: &WordBook,
    at: &DateTime<T>,
    now: &DateTime<U>,
) -> Result<String, WordsError> {
    day_of(
        w,
        crate::account_time::day(at),
        crate::account_time::day(now),
    )
}

/// The header for a day, seen on `today`.
pub fn day_of(w: &WordBook, day: NaiveDate, today: NaiveDate) -> Result<String, WordsError> {
    if day == today {
        return w.line("calendar.today");
    }
    if today.pred_opt() == Some(day) {
        return w.line("chat.day.yesterday");
    }
    Ok(dated(w.language(), day, day.year() != today.year()))
}

/// The date with its weekday, short, in the language's own order (`EEEMMMd`, `EEEMMMdy`): "Wed,
/// Nov 18", "mer. 18 nov.", "11月18日(水)", with the year when asked.
pub fn dated(language: &str, day: NaiveDate, with_year: bool) -> String {
    let Ok(d) = icu::calendar::Date::try_new_iso(day.year(), day.month() as u8, day.day() as u8)
    else {
        return day.format("%Y-%m-%d").to_string();
    };
    let loc = crate::locale::locale(language);
    let made = if with_year {
        DateTimeFormatter::try_new(loc.into(), fieldsets::YMDE::medium())
            .map(|f| f.format(&d).to_string())
    } else {
        DateTimeFormatter::try_new(loc.into(), fieldsets::MDE::medium())
            .map(|f| f.format(&d).to_string())
    };
    made.unwrap_or_else(|_| day.format("%Y-%m-%d").to_string())
}

/// A day and its time together, short, in the language's own order and on the clock asked for
/// (`EEEdMMM` with the time: "Thu, Dec 19, 14:05", "jeu. 19 déc., 14:05", "12月19日(木) 14:05"), for a
/// moment that isn't today. Never the year: an answer-by is at most a week away.
pub fn dated_time(language: &str, at: chrono::NaiveDateTime, twenty_four: bool) -> String {
    let fallback = || {
        format!(
            "{} {}",
            at.format("%Y-%m-%d"),
            time_of(language, at.time(), twenty_four)
        )
    };
    let (Ok(d), Ok(t)) = (
        icu::calendar::Date::try_new_iso(at.year(), at.month() as u8, at.day() as u8),
        icu::time::Time::try_new(at.hour() as u8, at.minute() as u8, 0, 0),
    ) else {
        return fallback();
    };
    let mut prefs = DateTimeFormatterPreferences::from(&crate::locale::locale(language));
    prefs.hour_cycle = Some(if twenty_four {
        HourCycle::H23
    } else {
        HourCycle::H12
    });
    match DateTimeFormatter::try_new(prefs, fieldsets::MDE::medium().with_time_hm()) {
        Ok(f) => f
            .format(&icu::time::DateTime { date: d, time: t })
            .to_string(),
        Err(_) => fallback(),
    }
}

/// Whether the item at `i` starts a day: the first one, or the first on a later day than the one
/// before. `days`: each item's day, in the account's zone (`account_time::day`).
pub fn starts_day(days: &[NaiveDate], i: usize) -> bool {
    i == 0 || days.get(i) != days.get(i - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn a_time_follows_the_computer_s_clock_in_the_app_s_language() {
        assert_eq!(time_of("en", t(14, 5), true), "14:05");
        assert_eq!(time_of("en", t(14, 5), false), "2:05\u{202f}PM");
        assert_eq!(time_of("fr", t(14, 5), true), "14:05");
        assert_eq!(time_of("de", t(9, 30), true), "09:30");
        assert!(time_of("ja", t(14, 5), false).contains("2:05"));
        assert_eq!(time_of("ar", t(14, 5), true), "14:05");
    }

    #[test]
    fn gnome_s_clock_format_says_12_or_24() {
        assert!(!twenty_four_from("12h"));
        assert!(twenty_four_from("24h"));
        assert!(twenty_four_from(""));
    }

    #[test]
    fn a_date_has_its_weekday_and_its_year_only_when_it_isn_t_this_one() {
        let d = NaiveDate::from_ymd_opt(2026, 11, 18).unwrap();
        assert_eq!(dated("en", d, false), "Wed, Nov 18");
        assert_eq!(dated("en", d, true), "Wed, Nov 18, 2026");
        assert!(dated("fr", d, false).starts_with("mer."));
    }

    #[test]
    fn a_day_header_is_today_yesterday_or_the_date_with_its_year_only_when_another() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let d = |y, m, day| NaiveDate::from_ymd_opt(y, m, day).unwrap();
        let today = d(2026, 1, 1);
        assert_eq!(
            day_of(&w, today, today).unwrap(),
            w.line("calendar.today").unwrap()
        );
        // The day before, across a year's end, is still Yesterday, never a date with its year.
        assert_eq!(
            day_of(&w, d(2025, 12, 31), today).unwrap(),
            w.line("chat.day.yesterday").unwrap()
        );
        // Two days back, in the year before: the date with that year.
        assert_eq!(
            day_of(&w, d(2025, 12, 30), today).unwrap(),
            "Tue, Dec 30, 2025"
        );
        // This year: no year.
        assert_eq!(
            day_of(&w, d(2026, 11, 18), d(2026, 12, 6)).unwrap(),
            "Wed, Nov 18"
        );
        // A day after today (a clock behind the server's) is a date, never Today or Yesterday.
        assert_eq!(
            day_of(&w, d(2026, 12, 7), d(2026, 12, 6)).unwrap(),
            "Mon, Dec 7"
        );
    }

    #[test]
    fn a_12_hour_clock_reads_midnight_and_noon_as_12() {
        assert_eq!(time_of("en", t(0, 5), false), "12:05\u{202f}AM");
        assert_eq!(time_of("en", t(12, 5), false), "12:05\u{202f}PM");
        assert_eq!(time_of("en", t(0, 5), true), "00:05");
        assert_eq!(time_of("en", t(23, 59), true), "23:59");
    }

    #[test]
    fn a_day_starts_where_the_date_changes_however_close_the_messages() {
        let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        // 23:50 and 00:10: a new day, though twenty minutes apart; two the same day, one header.
        let days = [d(12, 5), d(12, 6), d(12, 6), d(12, 8)];
        let starts: Vec<usize> = (0..days.len()).filter(|&i| starts_day(&days, i)).collect();
        assert_eq!(starts, [0, 1, 3]);
        // None, or one: the first starts a day, and past the end nothing does.
        assert!(!starts_day(&[], 1));
        assert!(starts_day(&days[..1], 0));
    }
}
