//! The account's time zone (`AccountTime` in `Components.swift`): every time the app draws is in
//! it. Signed in with KIFF it's the account's (`GET /v1/me`'s `time_zone`, UTC when KIFF sends
//! none, as KIFF's own default); in the sample and signed out it's this computer's. Set as the
//! account is read, read wherever a time is drawn.

use std::sync::RwLock;

use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, Offset, TimeZone, Utc};
use chrono_tz::Tz;

/// None: this computer's zone.
static ZONE: RwLock<Option<Tz>> = RwLock::new(None);

/// The zone an identifier names; none (no account) is this computer's. An identifier this
/// computer doesn't know is UTC.
pub fn zone_of(identifier: Option<&str>) -> Option<Tz> {
    identifier.map(|id| id.parse::<Tz>().unwrap_or(Tz::UTC))
}

/// `AccountTime.use`: draws every time from now on in the account's zone.
pub fn use_zone(identifier: Option<&str>) {
    if let Ok(mut z) = ZONE.write() {
        *z = zone_of(identifier);
    }
}

fn zone() -> Option<Tz> {
    ZONE.read().ok().and_then(|z| *z)
}

fn local_in<T: TimeZone>(zone: Option<Tz>, at: &DateTime<T>) -> NaiveDateTime {
    let utc = at.with_timezone(&Utc);
    match zone {
        Some(tz) => utc.with_timezone(&tz).naive_local(),
        None => utc.with_timezone(&Local).naive_local(),
    }
}

fn label_in<T: TimeZone>(zone: Option<Tz>, at: &DateTime<T>) -> String {
    let Some(tz) = zone else {
        return String::new();
    };
    let there = at.with_timezone(&tz);
    let here = at.with_timezone(&Local).offset().fix();
    if there.offset().fix() == here {
        String::new()
    } else {
        format!(" {}", there.format("%Z"))
    }
}

/// An instant as the account's clock shows it.
pub fn local<T: TimeZone>(at: &DateTime<T>) -> NaiveDateTime {
    local_in(zone(), at)
}

/// The day an instant falls on, in the account's zone (`AccountTime.calendar`).
pub fn day<T: TimeZone>(at: &DateTime<T>) -> NaiveDate {
    local(at).date()
}

/// `shortTime`: the time of day in the account's zone, on the same clock as the chat's own stamps
/// (`chat_time::time`): this computer's 12- or 24-hour setting, in the app's language and its own
/// digits ("14:05", "2:05 PM", "১৪:০৫"), so a screen never shows two kinds of time side by side.
pub fn short_time<T: TimeZone>(language: &str, at: &DateTime<T>) -> String {
    crate::chat_time::time(language, at)
}

/// `AccountTime.label`: the zone's short name after a time (" CET") when the account's zone
/// shows a different clock from this computer's at that moment; nothing when they agree.
pub fn label<T: TimeZone>(at: &DateTime<T>) -> String {
    label_in(zone(), at)
}

/// `zonedShortTime`: `short_time`, with the zone's short name when it isn't this computer's.
pub fn zoned_short_time<T: TimeZone>(language: &str, at: &DateTime<T>) -> String {
    short_time(language, at) + &label(at)
}

/// A line about a moment that can be days old, in the account's zone: `today`'s, with the `{time}` alone, or `day`'s, with the
/// `{date}` beside it (and its year, when that isn't this one). An hour alone reads as today's.
pub fn said<T: TimeZone, U: TimeZone>(
    w: &crate::words::WordBook,
    (today, other_day): (&str, &str),
    at: &DateTime<T>,
    now: &DateTime<U>,
) -> Result<String, crate::words::WordsError> {
    let time = short_time(w.language(), at);
    let (on, this) = (day(at), day(now));
    if on == this {
        return w.get(today, &[("time", &time)]);
    }
    let date = crate::chat_time::dated(w.language(), on, on.year() != this.year());
    w.get(other_day, &[("date", &date), ("time", &time)])
}

/// The time a held call or a card waits until, for "answer by" (kiff/tafs docs/approvals.md): the time
/// alone when it falls on today in the account's zone, else its day with it ("Thu, Dec 19, 14:05"), so a
/// deadline days away never reads as today's. With the zone's name when it isn't this computer's.
pub fn answer_by<T: TimeZone, U: TimeZone>(
    language: &str,
    at: &DateTime<T>,
    now: &DateTime<U>,
) -> String {
    short_answer_by(language, at, now) + &label(at)
}

/// `answer_by` without the zone's name, where the line names none (Needs you's sentence).
pub fn short_answer_by<T: TimeZone, U: TimeZone>(
    language: &str,
    at: &DateTime<T>,
    now: &DateTime<U>,
) -> String {
    if day(at) == day(now) {
        return short_time(language, at);
    }
    crate::chat_time::dated_time(language, local(at), crate::chat_time::twenty_four())
}

/// This computer's zone by its identifier (`TimeZone.current.identifier`): `TZ` when it names
/// one, else what `/etc/localtime` links to, else UTC.
pub fn local_identifier() -> String {
    identifier_from(
        std::env::var("TZ").ok().as_deref(),
        std::fs::read_link("/etc/localtime").ok().as_deref(),
    )
}

/// `local_identifier`'s choice, from `TZ` and where `/etc/localtime` links: `TZ` when it names an
/// IANA zone (a leading `:` dropped), else the zone the link names under a `zoneinfo/` folder,
/// else UTC. A name that isn't a zone is never sent.
pub fn identifier_from(tz: Option<&str>, localtime: Option<&std::path::Path>) -> String {
    if let Some(tz) = tz.map(|t| t.trim_start_matches(':')) {
        if tz.parse::<Tz>().is_ok() {
            return tz.to_string();
        }
    }
    localtime
        .and_then(|p| {
            let p = p.to_string_lossy().to_string();
            p.split_once("zoneinfo/").map(|(_, id)| id.to_string())
        })
        .filter(|id| id.parse::<Tz>().is_ok())
        .unwrap_or_else(|| "UTC".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_computers_zone_falls_back_from_tz_to_the_link_to_utc() {
        use std::path::Path;
        let link = Path::new("/usr/share/zoneinfo/Europe/Paris");
        // TZ first, with or without its leading colon.
        assert_eq!(
            identifier_from(Some("Asia/Tokyo"), Some(link)),
            "Asia/Tokyo"
        );
        assert_eq!(
            identifier_from(Some(":Asia/Tokyo"), Some(link)),
            "Asia/Tokyo"
        );
        // A TZ that isn't a zone name (a POSIX rule, a typo, empty): the link.
        for tz in ["CET-1CEST", "Europe/Pariss", "", ":"] {
            assert_eq!(
                identifier_from(Some(tz), Some(link)),
                "Europe/Paris",
                "{tz:?}"
            );
        }
        // No TZ: the link, wherever its zoneinfo folder is.
        assert_eq!(identifier_from(None, Some(link)), "Europe/Paris");
        assert_eq!(
            identifier_from(
                None,
                Some(Path::new("../usr/share/zoneinfo/America/Sao_Paulo"))
            ),
            "America/Sao_Paulo"
        );
        // A link outside zoneinfo, or to no zone, and no link at all: UTC, never a guess.
        assert_eq!(identifier_from(None, Some(Path::new("/etc/clock"))), "UTC");
        assert_eq!(
            identifier_from(None, Some(Path::new("/usr/share/zoneinfo/posixrules"))),
            "UTC"
        );
        assert_eq!(identifier_from(Some("nowhere"), None), "UTC");
        assert_eq!(identifier_from(None, None), "UTC");
    }

    #[test]
    fn the_accounts_zone_draws_every_time() {
        let at = Utc.with_ymd_and_hms(2026, 11, 15, 23, 30, 0).unwrap();
        let tokyo = zone_of(Some("Asia/Tokyo"));
        assert_eq!(local_in(tokyo, &at).format("%H:%M").to_string(), "08:30");
        assert_eq!(
            local_in(tokyo, &at).date(),
            NaiveDate::from_ymd_opt(2026, 11, 16).unwrap()
        );
        // Tokyo's clock isn't this machine's unless it runs there.
        if Local
            .offset_from_utc_datetime(&at.naive_utc())
            .fix()
            .local_minus_utc()
            != 9 * 3600
        {
            assert_eq!(label_in(tokyo, &at), " JST");
        }
        // A zone this computer doesn't know is UTC; KIFF's default.
        assert_eq!(zone_of(Some("Mars/Olympus")), Some(Tz::UTC));
        assert_eq!(
            local_in(zone_of(Some("Mars/Olympus")), &at)
                .format("%H:%M")
                .to_string(),
            "23:30"
        );
        // No account: this computer's zone, and no label.
        assert_eq!(local_in(None, &at), at.with_timezone(&Local).naive_local());
        assert_eq!(label_in(None, &at), "");
    }

    #[test]
    fn a_time_of_day_is_in_the_language_s_own_digits_on_the_chat_s_clock() {
        let at = Utc.with_ymd_and_hms(2026, 11, 15, 14, 5, 0).unwrap();
        for language in ["en", "fr", "ne", "bn", "ar", "ja", "hi"] {
            assert_eq!(
                short_time(language, &at),
                crate::chat_time::time(language, &at),
                "{language}"
            );
        }
        let latin = |s: &str| s.chars().any(|c| c.is_ascii_digit());
        assert!(!latin(&short_time("bn", &at)), "{}", short_time("bn", &at));
        assert!(!latin(&short_time("ne", &at)), "{}", short_time("ne", &at));
        assert!(latin(&short_time("en", &at)));
        assert_eq!(
            zoned_short_time("bn", &at),
            short_time("bn", &at) + &label(&at)
        );
    }
}

#[cfg(test)]
mod answer_by_tests {
    use super::*;
    use chrono::Utc;

    /// b-li-answer-by-day: a deadline later today keeps its time alone; one two days ahead names its
    /// day, in the language's own order and digits.
    #[test]
    fn an_answer_by_names_its_day_when_it_isn_t_today() {
        let now = Utc.with_ymd_and_hms(2026, 12, 17, 9, 0, 0).unwrap();
        let later_today = Utc.with_ymd_and_hms(2026, 12, 17, 14, 5, 0).unwrap();
        let in_two_days = Utc.with_ymd_and_hms(2026, 12, 19, 14, 5, 0).unwrap();
        for lang in ["en", "fr", "ja", "ar", "bn", "de"] {
            let today = short_answer_by(lang, &later_today, &now);
            assert_eq!(
                today,
                short_time(lang, &later_today),
                "{lang}: today is the time alone"
            );
            let ahead = short_answer_by(lang, &in_two_days, &now);
            assert_ne!(
                ahead,
                short_time(lang, &in_two_days),
                "{lang}: {ahead} names its day"
            );
            assert!(
                ahead.contains(&short_time(lang, &in_two_days)),
                "{lang}: {ahead} keeps the same time"
            );
        }
        assert!(short_answer_by("en", &in_two_days, &now).contains("19"));
        assert!(short_answer_by("fr", &in_two_days, &now).contains("déc"));
        assert!(short_answer_by("ja", &in_two_days, &now).contains("12月19日"));
        assert_eq!(
            answer_by("en", &in_two_days, &now),
            short_answer_by("en", &in_two_days, &now) + &label(&in_two_days)
        );
    }
}
