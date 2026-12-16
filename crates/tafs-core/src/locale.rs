//! What the iPad's Foundation formatters say in each language, from the same CLDR data: dates,
//! weekdays, relative times, "and" lists, plural forms and numbers (ICU4X, compiled in). The iPad
//! reads them from the system's ICU; this app carries its own, so a computer's locale files never
//! change a line.
//!
//! A language is the words' folder ("pt-BR", "zh-Hant"). Arabic writes Latin digits, as the iPad's
//! `IOS_LOCALE` (`ar-u-ca-gregory-nu-latn`, kiff/tafs `generate.py`) has it.

use chrono::Datelike;
use icu::calendar::{Date, Iso};
use icu::datetime::fieldsets;
use icu::datetime::DateTimeFormatter;
use icu::decimal::input::Decimal;
use icu::decimal::DecimalFormatter;
use icu::list::options::ListFormatterOptions;
use icu::list::ListFormatter;
use icu::locale::{LanguageIdentifier, Locale, LocaleDirectionality};
use icu::plurals::{PluralCategory, PluralRuleType, PluralRules};
use icu_experimental::relativetime::options::{Numeric, RelativeTimeFormatterOptions};
use icu_experimental::relativetime::RelativeTimeFormatter;

/// The CLDR locale a words' language is formatted in.
pub fn locale(language: &str) -> Locale {
    let tag = match language {
        "ar" => "ar-u-nu-latn",
        other => other,
    };
    tag.parse()
        .unwrap_or_else(|_| "en".parse().expect("en is a locale"))
}

/// Whether the language is written right to left, from CLDR's likely script for it (ICU4X's
/// `LocaleDirectionality`), as the iPad reads `Locale.Language.characterDirection`: a language added
/// later needs no list changed here. A tag that can't be read is left to right.
pub fn right_to_left(language: &str) -> bool {
    language
        .replace('_', "-")
        .parse::<LanguageIdentifier>()
        .is_ok_and(|id| LocaleDirectionality::new_extended().is_right_to_left(&id))
}

/// U+200F, the right-to-left mark: a strong right-to-left character with nothing to draw.
pub const RIGHT_TO_LEFT_MARK: char = '\u{200f}';

/// A line as a right-to-left layout draws it: each paragraph with right-to-left letters in it is
/// started with U+200F, so it takes the layout's direction whatever its first letter. Without it,
/// Pango takes each paragraph's direction from its own first strong letter, and the app's own "taf
/// \u{648}\u{627}\u{62d}\u{62f} ..." or tafs cloud's "1 taf ..." would read left to right, a
/// second paragraph after a newline too. A paragraph with no right-to-left letter (an English
/// message someone wrote, a name, "Coach") is left as written, as are a left-to-right layout, an
/// empty line. A mark a paragraph already opens with (`is_direction_mark`) never decides it: a
/// paragraph that holds a right-to-left letter without them loses them for its own U+200F, and one
/// that doesn't loses only U+200F and U+061C, keeping a U+200E, so "\u{200f}Refunds!" is drawn
/// "Refunds!" and "\u{200e}10:30" stays as written. The mark is the app's, added after tafs
/// cloud's own marks are taken out, so a value still can't turn a line.
pub fn in_layout(text: &str, right_to_left: bool) -> std::borrow::Cow<'_, str> {
    if !right_to_left {
        return text.into();
    }
    let mut drawn = String::with_capacity(text.len() + RIGHT_TO_LEFT_MARK.len_utf8());
    for paragraph in text.split_inclusive(ends_paragraph) {
        let rest = paragraph.trim_start_matches(is_direction_mark);
        if has_right_to_left_letter(rest) {
            drawn.push(RIGHT_TO_LEFT_MARK);
        } else {
            // Not marked: the leading marks that would turn it right to left go, and a U+200E
            // stays, since in figures alone ("10:30 \u{2013} 11:00") it keeps the order as written.
            let lead = &paragraph[..paragraph.len() - rest.len()];
            drawn.extend(lead.chars().filter(|c| *c == '\u{200e}'));
        }
        drawn.push_str(rest);
    }
    if drawn == text {
        text.into()
    } else {
        drawn.into()
    }
}

/// A line of several paragraphs as one label draws it: every paragraph on the layout's side, each
/// read in its own direction (rtl-lines.json's `align`). A label has one alignment, and Pango swaps it
/// for each paragraph whose direction is the layout's other one, so "Refunds!" then an Arabic
/// paragraph would sit on two sides. Each paragraph is first drawn as `in_layout` draws it; one whose
/// direction (its first strong character, marks included, as Pango reads it) is then the layout's
/// other one is turned to the layout's: the layout's mark, then an isolate in the paragraph's own
/// direction around its words (U+200F U+2066 ... U+2069 in a right-to-left layout, U+200E U+2067 ...
/// U+2069 in a left-to-right one), so its words keep their order and its "!" its end. A line of one
/// paragraph is left to the label's own alignment (`widgets::at_layout_start`). The app's own
/// wrapping is taken off before a paragraph is read again, so drawing a drawn line changes nothing.
/// With `markup`, a tag or an entity is never read as a letter.
pub fn on_one_side(text: &str, right_to_left: bool, markup: bool) -> std::borrow::Cow<'_, str> {
    let paragraphs: Vec<&str> = text.split_inclusive(ends_paragraph).collect();
    let several = paragraphs
        .iter()
        .filter(|p| !p.trim_end_matches(ends_paragraph).is_empty())
        .count()
        > 1;
    let mut drawn = String::with_capacity(text.len() + 9);
    for paragraph in paragraphs {
        let words = paragraph.trim_end_matches(ends_paragraph);
        let end = &paragraph[words.len()..];
        let marked = in_layout(unwrapped(words), right_to_left);
        if several && reads_right_to_left(&marked, markup) == Some(!right_to_left) {
            let (mark, isolate) = if right_to_left {
                (RIGHT_TO_LEFT_MARK, LEFT_TO_RIGHT_ISOLATE)
            } else {
                ('\u{200e}', RIGHT_TO_LEFT_ISOLATE)
            };
            drawn.push(mark);
            drawn.push(isolate);
            drawn.push_str(&marked);
            drawn.push(POP_DIRECTIONAL_ISOLATE);
        } else {
            drawn.push_str(&marked);
        }
        drawn.push_str(end);
    }
    if drawn == text {
        text.into()
    } else {
        drawn.into()
    }
}

/// U+2066 and U+2067, the isolates `on_one_side` puts around a paragraph's words, and U+2069, which
/// closes one.
const LEFT_TO_RIGHT_ISOLATE: char = '\u{2066}';
const RIGHT_TO_LEFT_ISOLATE: char = '\u{2067}';
const POP_DIRECTIONAL_ISOLATE: char = '\u{2069}';

/// A paragraph without the wrapping `on_one_side` gave it: its leading marks, then an isolate that
/// closes at its end. Anything else is returned as it is.
fn unwrapped(words: &str) -> &str {
    let rest = words.trim_start_matches(is_direction_mark);
    match (rest.chars().next(), rest.chars().last()) {
        (Some(LEFT_TO_RIGHT_ISOLATE | RIGHT_TO_LEFT_ISOLATE), Some(POP_DIRECTIONAL_ISOLATE))
            if rest.chars().count() > 1 =>
        {
            &rest[LEFT_TO_RIGHT_ISOLATE.len_utf8()..rest.len() - POP_DIRECTIONAL_ISOLATE.len_utf8()]
        }
        _ => words,
    }
}

/// The direction a paragraph's first strong character gives it, as Pango reads it: a mark counts
/// (U+200F and U+061C right to left, U+200E left to right). `None` with no strong character. With
/// `markup`, what's inside a tag or an entity is skipped.
fn reads_right_to_left(paragraph: &str, markup: bool) -> Option<bool> {
    use icu::properties::{props::BidiClass, CodePointMapData};
    let bidi = CodePointMapData::<BidiClass>::new();
    let mut skipping: Option<char> = None;
    for c in paragraph.chars() {
        if let Some(close) = skipping {
            if c == close {
                skipping = None;
            }
            continue;
        }
        if markup && (c == '<' || c == '&') {
            skipping = Some(if c == '<' { '>' } else { ';' });
            continue;
        }
        match bidi.get(c) {
            BidiClass::LeftToRight => return Some(false),
            BidiClass::RightToLeft | BidiClass::ArabicLetter => return Some(true),
            _ => {}
        }
    }
    None
}

/// Whether a character is a direction mark: U+200E, U+200F or U+061C. U+200F is bidi class R and
/// U+061C AL, but a mark never decides a paragraph's direction (rtl-lines.json): the rule reads the
/// paragraph without them. An isolate or an embedding isn't one: it stays whole, with its closing
/// character.
pub fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{200e}' | '\u{200f}' | '\u{61c}')
}

/// Whether a character ends a paragraph (Unicode's bidi class B, rule P1): a newline, a carriage
/// return, the information separators U+001C to U+001E, U+0085 and U+2029.
pub fn ends_paragraph(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2029}')
}

/// Whether any character in the text is written right to left (Unicode's bidi class R or AL),
/// whatever its script, letter or not: the Arabic question mark and the tatweel count, Arabic-Indic
/// digits (class AN) don't. A direction mark (`is_direction_mark`) never counts. The classes are the
/// shared table's (`right_to_left`), as every app reads them, not the platform's own data.
pub fn has_right_to_left_letter(text: &str) -> bool {
    text.chars()
        .any(|c| !is_direction_mark(c) && written_right_to_left(c))
}

/// The shared table of bidi classes R and AL (`contracts/unicode/bidi-r-al.json`), at the pin: one
/// answer on every app, whatever Unicode version a platform's own data has.
const BIDI_R_AL: &str = include_str!("../../../shared/contracts/unicode/bidi-r-al.json");

/// The shared table's ranges, inclusive and in order.
fn right_to_left_ranges() -> &'static [(u32, u32)] {
    static RANGES: std::sync::OnceLock<Vec<(u32, u32)>> = std::sync::OnceLock::new();
    RANGES.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Table {
            ranges: Vec<(u32, u32)>,
        }
        serde_json::from_str::<Table>(BIDI_R_AL)
            .map(|t| t.ranges)
            .unwrap_or_default()
    })
}

/// Whether the shared table gives a character bidi class R or AL. A mark is a character like any
/// other here: U+200F and U+061C are in the table.
pub fn written_right_to_left(c: char) -> bool {
    let c = c as u32;
    let ranges = right_to_left_ranges();
    // The first range that ends at or after the character.
    let at = ranges.partition_point(|&(_, last)| last < c);
    ranges.get(at).is_some_and(|&(first, _)| first <= c)
}

/// The language without its region or script: "pt-BR" is "pt", "zh-Hant" is "zh".
pub fn base(language: &str) -> &str {
    language.split(['-', '_']).next().unwrap_or(language)
}

fn date(day: chrono::NaiveDate) -> Option<Date<Iso>> {
    Date::try_new_iso(day.year(), day.month() as u8, day.day() as u8).ok()
}

/// `.dateTime.day().month(.abbreviated)`: "Dec 3", "3 déc.", "12月3日".
pub fn short_date(language: &str, day: chrono::NaiveDate) -> String {
    let (Some(d), Ok(f)) = (
        date(day),
        DateTimeFormatter::try_new(locale(language).into(), fieldsets::MD::medium()),
    ) else {
        return day.format("%Y-%m-%d").to_string();
    };
    f.format(&d).to_string()
}

/// `Date.shown(date: .abbreviated, time: .shortened)`: "Nov 22, 2026, 4:30 PM", "22 nov. 2026, 16:30".
pub fn date_time(language: &str, at: chrono::NaiveDateTime) -> String {
    use chrono::Timelike;
    use icu::datetime::options::TimePrecision;
    let fallback = || at.format("%Y-%m-%d %H:%M").to_string();
    let (Some(d), Ok(t)) = (
        date(at.date()),
        icu::time::Time::try_new(at.hour() as u8, at.minute() as u8, 0, 0),
    ) else {
        return fallback();
    };
    let Ok(f) = DateTimeFormatter::try_new(
        locale(language).into(),
        fieldsets::YMDT::medium().with_time_precision(TimePrecision::Minute),
    ) else {
        return fallback();
    };
    f.format(&icu::time::DateTime { date: d, time: t })
        .to_string()
}

/// `zonedShown(date: .abbreviated, time: .standard)`, a receipt's when to the second: "Dec 16, 2026, 4:30:05 PM",
/// "16 déc. 2026, 16:30:05". The month is the language's, never English.
pub fn date_time_seconds(language: &str, at: chrono::NaiveDateTime) -> String {
    use chrono::Timelike;
    use icu::datetime::options::TimePrecision;
    let fallback = || at.format("%Y-%m-%d %H:%M:%S").to_string();
    let (Some(d), Ok(t)) = (
        date(at.date()),
        icu::time::Time::try_new(at.hour() as u8, at.minute() as u8, at.second() as u8, 0),
    ) else {
        return fallback();
    };
    let Ok(f) = DateTimeFormatter::try_new(
        locale(language).into(),
        fieldsets::YMDT::medium().with_time_precision(TimePrecision::Second),
    ) else {
        return fallback();
    };
    f.format(&icu::time::DateTime { date: d, time: t })
        .to_string()
}

/// `.dateTime.weekday(.abbreviated).day().month(.abbreviated)`: "Thu, Nov 19", "jeu. 19 nov.", "11月19日(木)".
pub fn weekday_day_month(language: &str, day: chrono::NaiveDate) -> String {
    let (Some(d), Ok(f)) = (
        date(day),
        DateTimeFormatter::try_new(locale(language).into(), fieldsets::MDE::medium()),
    ) else {
        return day.format("%Y-%m-%d").to_string();
    };
    f.format(&d).to_string()
}

/// `setLocalizedDateFormatFromTemplate("EEEEdMMMM")`: "Friday, November 20", "vendredi 20 novembre".
pub fn weekday_day_month_long(language: &str, day: chrono::NaiveDate) -> String {
    let (Some(d), Ok(f)) = (
        date(day),
        DateTimeFormatter::try_new(locale(language).into(), fieldsets::MDE::long()),
    ) else {
        return day.format("%Y-%m-%d").to_string();
    };
    f.format(&d).to_string()
}

/// `Date.shown(date: .long)`: "December 3, 2026", "3 décembre 2026", "2026年12月3日".
pub fn long_date(language: &str, day: chrono::NaiveDate) -> String {
    let (Some(d), Ok(f)) = (
        date(day),
        DateTimeFormatter::try_new(locale(language).into(), fieldsets::YMD::long()),
    ) else {
        return day.format("%Y-%m-%d").to_string();
    };
    f.format(&d).to_string()
}

/// `.dateTime.weekday(.wide)`: "Thursday", "jeudi", "木曜日".
pub fn weekday(language: &str, day: chrono::NaiveDate) -> String {
    let (Some(d), Ok(f)) = (
        date(day),
        DateTimeFormatter::try_new(locale(language).into(), fieldsets::E::long()),
    ) else {
        return String::new();
    };
    f.format(&d).to_string()
}

/// The units `RelativeDateTimeFormatter` picks from, smallest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Second,
    Minute,
    Hour,
    Day,
    Week,
    Month,
    Year,
}

/// `RelativeDateTimeFormatter` (full, numeric): `n` units ago when `past`, else in `n` units.
pub fn relative(language: &str, n: i64, unit: Unit, past: bool) -> String {
    let mut o = RelativeTimeFormatterOptions::default();
    o.numeric = Some(Numeric::Always);
    let p = locale(language).into();
    let f = match unit {
        Unit::Second => RelativeTimeFormatter::try_new_long_second(p, o),
        Unit::Minute => RelativeTimeFormatter::try_new_long_minute(p, o),
        Unit::Hour => RelativeTimeFormatter::try_new_long_hour(p, o),
        Unit::Day => RelativeTimeFormatter::try_new_long_day(p, o),
        Unit::Week => RelativeTimeFormatter::try_new_long_week(p, o),
        Unit::Month => RelativeTimeFormatter::try_new_long_month(p, o),
        Unit::Year => RelativeTimeFormatter::try_new_long_year(p, o),
    };
    let Ok(f) = f else {
        return n.to_string();
    };
    let signed = if past { -n.abs() } else { n.abs() };
    f.format(Decimal::from(signed)).to_string()
}

/// `ListFormatter`, CLDR's "and" list: "A, B, and C", "A, B et C", "A、B和C".
pub fn list(language: &str, names: &[String]) -> String {
    match ListFormatter::try_new_and(locale(language).into(), ListFormatterOptions::default()) {
        Ok(f) => f.format_to_string(names.iter()),
        Err(_) => names.join(", "),
    }
}

/// The plural forms a language's whole numbers take beside "other", as kiff/tafs's `generate.py`
/// lists them (`PLURALS`): the forms its files carry. A variant takes its base's.
fn forms(language: &str) -> &'static [&'static str] {
    match base(language) {
        "pl" | "ru" => &["one", "few", "many"],
        "lt" | "cs" | "sk" | "ro" | "hr" | "sr" => &["one", "few"],
        "lv" => &["zero", "one"],
        "sl" => &["one", "two", "few"],
        "he" => &["one", "two"],
        "ar" => &["zero", "one", "two", "few", "many"],
        "ja" | "ko" | "id" | "vi" | "th" | "zh" | "km" | "lo" | "ms" => &[],
        _ => &["one"],
    }
}

/// The CLDR plural form a whole number takes: "zero", "one", "two", "few", "many" or "other",
/// kept to the forms the language's files carry (`forms`), as the iPad's catalog is built.
pub fn plural_form(language: &str, n: i64) -> &'static str {
    let form = match PluralRules::try_new(locale(language).into(), PluralRuleType::Cardinal.into())
    {
        Ok(rules) => match rules.category_for(n.unsigned_abs()) {
            PluralCategory::Zero => "zero",
            PluralCategory::One => "one",
            PluralCategory::Two => "two",
            PluralCategory::Few => "few",
            PluralCategory::Many => "many",
            PluralCategory::Other => "other",
        },
        Err(_) if n.unsigned_abs() == 1 => "one",
        Err(_) => "other",
    };
    if forms(language).contains(&form) {
        form
    } else {
        "other"
    }
}

/// The CLDR ordinal plural class of a whole number ("one", "two", "few", "many", "other").
pub fn ordinal_class(language: &str, n: i64) -> &'static str {
    let Ok(rules) = PluralRules::try_new(locale(language).into(), PluralRuleType::Ordinal.into())
    else {
        return "other";
    };
    match rules.category_for(n.unsigned_abs()) {
        PluralCategory::Zero => "zero",
        PluralCategory::One => "one",
        PluralCategory::Two => "two",
        PluralCategory::Few => "few",
        PluralCategory::Many => "many",
        PluralCategory::Other => "other",
    }
}

/// A number given in minor units, at `decimals` places, as the language writes it
/// (`numberStyle = .decimal`): its grouping (and CLDR's minimum grouping digits: Spanish and
/// Polish write 5000 but 25.000), its separators, its minus.
pub fn number(minor: i64, decimals: u32, language: &str) -> String {
    let mut d = Decimal::from(minor);
    d.multiply_pow10(-(decimals as i16));
    match DecimalFormatter::try_new(locale(language).into(), Default::default()) {
        Ok(f) => f.format(&d).to_string(),
        Err(_) => d.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_direction_mark_never_counts_as_a_right_to_left_letter() {
        // U+200F is bidi class R and U+061C AL, wherever they sit in the line.
        for line in ["Refunds\u{200f}!", "a\u{61c}b", "\u{200e}\u{200f}\u{61c}"] {
            assert!(!has_right_to_left_letter(line), "{line:?}");
            assert_eq!(
                in_layout(line, true).trim_start_matches(is_direction_mark),
                line.trim_start_matches(is_direction_mark),
                "{line:?}"
            );
            assert!(
                !in_layout(line, true).starts_with(RIGHT_TO_LEFT_MARK),
                "{line:?}"
            );
        }
        // A paragraph left unmarked keeps a leading U+200E, the one mark that holds figures in the
        // order written; U+200F and U+061C before it go.
        for (line, kept) in [
            (
                "\u{200e}10:30 \u{2013} 11:00",
                "\u{200e}10:30 \u{2013} 11:00",
            ),
            ("\u{200f}\u{200e}Refunds!", "\u{200e}Refunds!"),
            ("\u{61c}\u{200f}10:30", "10:30"),
        ] {
            assert_eq!(in_layout(line, true), kept, "{line:?}");
            assert_eq!(in_layout(kept, true), kept, "{kept:?} is drawn as it is");
        }
        // A paragraph marked loses them all for its own U+200F, never doubled.
        assert_eq!(
            in_layout("\u{200e}\u{200f}taf \u{634}", true),
            "\u{200f}taf \u{634}"
        );
        // The question mark and the tatweel aren't marks: they still count.
        assert!(has_right_to_left_letter("Refunds \u{61f}"));
        assert!(has_right_to_left_letter("\u{640}"));
    }

    #[test]
    fn every_code_point_is_right_to_left_as_the_shared_table_says() {
        // The table read as a plain list, against the lookup, over every code point: a range's
        // first and last code point and their neighbours are all in it.
        let ranges = right_to_left_ranges();
        assert!(ranges.len() > 100, "the table is read");
        assert!(ranges.windows(2).all(|w| w[0].1 < w[1].0), "in order");
        for c in (0..=0x10ffffu32).filter_map(char::from_u32) {
            let listed = ranges
                .iter()
                .any(|&(first, last)| first <= c as u32 && c as u32 <= last);
            assert_eq!(written_right_to_left(c), listed, "U+{:04X}", c as u32);
            assert_eq!(
                has_right_to_left_letter(&c.to_string()),
                listed && !is_direction_mark(c),
                "U+{:04X}",
                c as u32
            );
        }
        // Code points unassigned in the table's Unicode: as the table says, not as a platform's
        // newer data does (U+0590, and U+10D4A in Unicode 16).
        for c in ['\u{590}', '\u{10d4a}'] {
            let listed = ranges
                .iter()
                .any(|&(first, last)| first <= c as u32 && c as u32 <= last);
            assert_eq!(has_right_to_left_letter(&c.to_string()), listed);
        }
    }

    #[test]
    fn every_paragraph_of_a_line_sits_on_the_layout_s_side() {
        let arabic =
            "\u{62a}\u{645} \u{627}\u{644}\u{627}\u{633}\u{62a}\u{631}\u{62f}\u{627}\u{62f}";
        let line = format!("Refunds!\u{2029}{arabic}");
        // Right to left: the Latin paragraph turned to the layout's direction, its words kept in an
        // isolate; the Arabic one marked as `in_layout` marks it.
        assert_eq!(
            on_one_side(&line, true, false),
            format!("\u{200f}\u{2066}Refunds!\u{2069}\u{2029}\u{200f}{arabic}")
        );
        // Left to right: the Arabic paragraph turned to it, the Latin one left as written.
        assert_eq!(
            on_one_side(&line, false, false),
            format!("Refunds!\u{2029}\u{200e}\u{2067}{arabic}\u{2069}")
        );
        // Arabic first, in a right-to-left layout: only the Latin second paragraph changes.
        let first = format!("{arabic}\nRefunds!");
        assert_eq!(
            on_one_side(&first, true, false),
            format!("\u{200f}{arabic}\n\u{200f}\u{2066}Refunds!\u{2069}")
        );
        // Drawing a drawn line changes nothing, in either layout.
        for (text, rtl) in [(&line, true), (&line, false), (&first, true)] {
            let drawn = on_one_side(text, rtl, false).into_owned();
            assert_eq!(on_one_side(&drawn, rtl, false), drawn, "{drawn:?}");
        }
        // One paragraph is the label's own alignment's to place; figures alone have no direction.
        assert_eq!(on_one_side("Refunds!", true, false), "Refunds!");
        assert_eq!(on_one_side(arabic, false, false), arabic);
        assert_eq!(
            on_one_side(&format!("{arabic}\n10:30"), true, false),
            format!("\u{200f}{arabic}\n10:30")
        );
        // Markup: a tag's letters never decide, and the isolate holds the tags inside it.
        let bold = format!("<b>Refunds!\u{2029}{arabic}</b>");
        let drawn = on_one_side(&bold, true, true).into_owned();
        assert_eq!(
            drawn,
            format!("\u{200f}\u{2066}<b>Refunds!\u{2069}\u{2029}\u{200f}{arabic}</b>")
        );
        assert_eq!(on_one_side(&drawn, true, true), drawn);
        let bold_arabic = format!("<b>{arabic}\u{2029}Refunds!</b>");
        assert_eq!(
            on_one_side(&bold_arabic, false, true),
            format!("\u{200e}\u{2067}<b>{arabic}\u{2069}\u{2029}Refunds!</b>")
        );
    }

    #[test]
    fn a_date_and_time_is_abbreviated_with_the_language_s_clock() {
        let at = chrono::NaiveDate::from_ymd_opt(2026, 11, 19)
            .unwrap()
            .and_hms_opt(16, 30, 0)
            .unwrap();
        let en = date_time("en", at);
        assert!(en.contains("Nov 19, 2026") && en.contains("4:30"), "{en}");
        let fr = date_time("fr", at);
        assert!(fr.contains("19 nov. 2026") && fr.contains("16:30"), "{fr}");
        assert!(date_time("ar", at).contains("16:30") || date_time("ar", at).contains("4:30"));
        for lang in crate::words::SHIPPED {
            assert!(!date_time(lang, at).is_empty(), "{lang}");
        }
    }

    fn day(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn dates_as_the_ipad_writes_them() {
        let d = day(2026, 12, 3);
        assert_eq!(short_date("en", d), "Dec 3");
        assert_eq!(short_date("ja", d), "12月3日");
        assert_eq!(long_date("zh-Hant", d), "2026年12月3日");
        assert_eq!(long_date("pt-BR", d), "3 de dezembro de 2026");
        assert_eq!(weekday("ar", d), "الخميس");
        // Latin digits in Arabic, as the iPad's `nu-latn`.
        assert_eq!(short_date("ar", d), "3 ديسمبر");
    }

    #[test]
    fn a_receipt_s_when_is_in_the_app_s_language_to_the_second() {
        let at = day(2026, 12, 16).and_hms_opt(16, 30, 5).unwrap();
        assert_eq!(
            date_time_seconds("en", at),
            "Dec 16, 2026, 4:30:05\u{202f}PM"
        );
        assert_eq!(date_time_seconds("fr", at), "16 déc. 2026, 16:30:05");
        // Never English's month in another language.
        for language in ["fr", "de", "pt", "ja", "ar", "tk", "hr"] {
            assert!(
                !date_time_seconds(language, at).contains("Dec"),
                "{language}"
            );
            assert!(
                date_time_seconds(language, at).contains("30:05") || language == "ar",
                "{language}"
            );
        }
    }

    #[test]
    fn plural_forms_of_the_new_languages() {
        assert_eq!(plural_form("ar", 0), "zero");
        assert_eq!(plural_form("ar", 2), "two");
        assert_eq!(plural_form("ar", 3), "few");
        assert_eq!(plural_form("ar", 11), "many");
        assert_eq!(plural_form("ar", 100), "other");
        assert_eq!(plural_form("lv", 0), "zero");
        assert_eq!(plural_form("lv", 21), "one");
        assert_eq!(plural_form("sl", 2), "two");
        assert_eq!(plural_form("sl", 3), "few");
        assert_eq!(plural_form("cs", 3), "few");
        assert_eq!(plural_form("cs", 5), "other");
        assert_eq!(plural_form("ja", 1), "other");
        assert_eq!(plural_form("zh-Hant", 1), "other");
        assert_eq!(plural_form("vi", 1), "other");
        assert_eq!(plural_form("pt-BR", 0), "one");
        // Turkmen and Urdu: one is "one"; Hindi: 0 and 1 are.
        assert_eq!(plural_form("tk", 0), "other");
        assert_eq!(plural_form("tk", 1), "one");
        assert_eq!(plural_form("ur", 1), "one");
        assert_eq!(plural_form("ur", 2), "other");
        assert_eq!(plural_form("hi", 0), "one");
        assert_eq!(plural_form("hi", 2), "other");
    }

    #[test]
    fn lists_and_numbers() {
        let abc: Vec<String> = ["A", "B", "C"].iter().map(|s| s.to_string()).collect();
        assert_eq!(list("ja", &abc), "A、B、C");
        assert_eq!(list("ar", &abc), "A وB وC");
        assert_eq!(number(5000, 0, "es"), "5000");
        assert_eq!(number(25000, 0, "es"), "25.000");
        assert_eq!(number(123456789, 2, "ar"), "1,234,567.89");
        assert_eq!(relative("ja", 3, Unit::Hour, true), "3 時間前");
        // Turkmen, Hindi and Urdu come with ICU4X's own data.
        assert_eq!(list("tk", &abc), "A, B we C");
        assert_eq!(list("ur", &abc), "A، B، اور C");
        assert_eq!(number(12345678, 2, "hi"), "1,23,456.78");
        assert_eq!(number(12345678, 2, "tk"), "123\u{a0}456,78");
        assert_eq!(relative("tk", 3, Unit::Hour, true), "3 sagat öň");
        assert_eq!(relative("ur", 2, Unit::Day, true), "2 دنوں پہلے");
    }

    #[test]
    fn direction() {
        for rtl in ["ar", "he", "fa", "ur", "ar-EG", "he_IL"] {
            assert!(right_to_left(rtl), "{rtl}");
        }
        for ltr in ["en", "fr", "zh-Hant", "pt-BR", "tk", "hi", "az", "sr-Latn"] {
            assert!(!right_to_left(ltr), "{ltr}");
        }
        assert_eq!(base("pt-BR"), "pt");
    }

    // Planted: '\r' not a paragraph end. A lone carriage return (bidi class B) starts a paragraph of
    // its own, as a newline does, so an English paragraph before it stays as written and the
    // Arabic one after it is marked; with "\r\n" the newline alone would hide the miss.
    #[test]
    fn a_lone_carriage_return_starts_a_paragraph() {
        let arabic = "\u{645}\u{631}\u{62d}\u{628}\u{627}";
        assert_eq!(
            in_layout(&format!("See you at 5.\r{arabic}"), true),
            format!("See you at 5.\r\u{200f}{arabic}")
        );
        for end in ['\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2029}'] {
            assert_eq!(
                in_layout(&format!("See you at 5.{end}{arabic}"), true),
                format!("See you at 5.{end}\u{200f}{arabic}"),
                "{end:?} ends a paragraph"
            );
        }
    }

    #[test]
    fn a_line_takes_the_layout_s_direction() {
        let home = "taf \u{648}\u{627}\u{62d}\u{62f} \u{64a}\u{639}\u{645}\u{644}.";
        assert_eq!(in_layout(home, true), format!("\u{200f}{home}"));
        assert_eq!(
            in_layout(&in_layout(home, true), true),
            in_layout(home, true)
        );
        assert_eq!(in_layout(home, false), home);
        assert_eq!(in_layout("", true), "");
        // Nothing right to left in it: as written, so an English message keeps its full stop.
        assert_eq!(in_layout("See you at 5.", true), "See you at 5.");
        assert_eq!(
            in_layout("1 taf \u{5e2}\u{5d5}\u{5d1}\u{5d3}.", true)
                .chars()
                .next(),
            Some('\u{200f}')
        );
        // Each paragraph takes its own direction: a second Arabic paragraph that starts with
        // "taf" is marked too, and an English one between them is left as written.
        let two = format!("{home}\nSee you at 5.\r\n{home}");
        assert_eq!(
            in_layout(&two, true),
            format!("\u{200f}{home}\nSee you at 5.\r\n\u{200f}{home}")
        );
        assert_eq!(
            in_layout(&in_layout(&two, true), true),
            in_layout(&two, true)
        );
        assert_eq!(in_layout(&two, false), two);
    }

    /// The direction comes from CLDR, not a list: languages tafs doesn't ship yet read right to
    /// left, a script subtag wins over the language's usual one, and a tag that isn't one is
    /// left to right.
    #[test]
    fn direction_is_cldr_s() {
        for rtl in ["ps", "sd", "ckb", "dv", "yi", "ug", "uz-Arab", "pa-Arab"] {
            assert!(right_to_left(rtl), "{rtl}");
        }
        for ltr in ["uz", "pa", "ku", "az-Latn"] {
            assert!(!right_to_left(ltr), "{ltr}");
        }
        for unread in ["", "not a tag", "-"] {
            assert!(!right_to_left(unread), "{unread:?}");
        }
    }
}
