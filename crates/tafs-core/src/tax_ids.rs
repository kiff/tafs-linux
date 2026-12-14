//! A company's tax id, by the country of its invoice address, from the one table tafs cloud, KIFF and the other apps
//! read (tafs's `contracts/tax-ids.json`, pinned into `shared/`), never a pattern of this app's own. A listed country's
//! id is checked for its shape: trimmed, read as ASCII where a phone keyboard typed it otherwise (full-width forms, the
//! ideographic space, Arabic-Indic digits), its separators left out, its letters upper-cased as in English, then the
//! whole of it against the country's pattern. A country with no pattern, or not listed, takes the id as typed. Only
//! the shape: whether the id exists is the shop's and its tax office's to say. The id is kept as typed.

use std::collections::HashMap;
use std::sync::OnceLock;

use icu::properties::props::GeneralCategory;
use icu::properties::CodePointMapData;
use regex::Regex;

const TABLE: &str = include_str!("../../../shared/contracts/tax-ids.json");

/// The longest id taken as typed, in characters, as tafs cloud's `TAX_ID_FREE_MAX`.
pub const FREE_MAX: usize = 40;

struct Country {
    /// What the country calls the id; none when it has no business tax id to ask for.
    name: Option<String>,
    /// The id's whole shape; none when it's taken as typed.
    shape: Option<Regex>,
}

struct Table {
    separators: Vec<char>,
    countries: HashMap<String, Country>,
}

fn table() -> &'static Table {
    static TABLE_READ: OnceLock<Table> = OnceLock::new();
    TABLE_READ.get_or_init(|| {
        #[derive(serde::Deserialize)]
        struct Row {
            country: String,
            name: Option<String>,
            pattern: Option<String>,
        }
        #[derive(serde::Deserialize)]
        struct File {
            separators: String,
            countries: Vec<Row>,
        }
        let file: File = serde_json::from_str(TABLE).expect("contracts/tax-ids.json reads");
        let countries = file
            .countries
            .into_iter()
            .map(|r| {
                let shape = r
                    .pattern
                    .map(|p| Regex::new(&format!("^(?:{p})$")).expect("a tax id pattern compiles"));
                (
                    r.country,
                    Country {
                        name: r.name,
                        shape,
                    },
                )
            })
            .collect();
        Table {
            separators: file.separators.chars().collect(),
            countries,
        }
    })
}

/// A character as the table reads it, as tafs cloud's `taxIdChar`: a full-width form (U+FF01 to U+FF5E) as its ASCII
/// character, the ideographic space as a space, an Arabic-Indic digit (U+0660 to U+0669, U+06F0 to U+06F9) as 0 to 9;
/// any other as it is. Only for the match: the id is kept as typed.
pub fn ascii(c: char) -> char {
    let n = c as u32;
    let mapped = match n {
        0xFF01..=0xFF5E => n - 0xFEE0,
        0x3000 => 0x20,
        0x0660..=0x0669 => n - 0x0660 + 0x30,
        0x06F0..=0x06F9 => n - 0x06F0 + 0x30,
        _ => n,
    };
    char::from_u32(mapped).unwrap_or(c)
}

/// A control or format character, or a line or paragraph separator, as tafs cloud refuses in an id: none is printed
/// on an invoice.
fn hidden(c: char) -> bool {
    matches!(
        CodePointMapData::<GeneralCategory>::new().get(c),
        GeneralCategory::Control
            | GeneralCategory::Format
            | GeneralCategory::LineSeparator
            | GeneralCategory::ParagraphSeparator
    )
}

/// The id as kept (as typed, trimmed), or none when it isn't one: holding a character the shared hidden list names
/// (checked before the trim), empty, longer than `FREE_MAX`, not one line of printable characters, or, in a country
/// with a pattern, not fitting it.
pub fn of(id: &str, country: &str) -> Option<String> {
    // What draws nothing or can't be seen (the shared hidden list, as every other buying field) is
    // refused on the id as typed, before the trim, as tafs cloud does: an id never prints blank, and
    // a byte-order mark pasted at either end is refused, never trimmed away.
    if crate::buying::has_hidden(id) {
        return None;
    }
    let kept = id.trim();
    if kept.is_empty() || kept.chars().count() > FREE_MAX || kept.chars().any(hidden) {
        return None;
    }
    let t = table();
    let Some(shape) = t
        .countries
        .get(&country.to_uppercase())
        .and_then(|c| c.shape.as_ref())
    else {
        return Some(kept.to_string());
    };
    let bare: String = kept
        .chars()
        .map(ascii)
        .filter(|c| !t.separators.contains(c))
        .collect::<String>()
        .to_uppercase();
    shape.is_match(&bare).then(|| kept.to_string())
}

/// Whether the country has no business tax id to ask for (the table's `name: null`); one not listed has.
pub fn asks_none(country: &str) -> bool {
    table()
        .countries
        .get(&country.to_uppercase())
        .is_some_and(|c| c.name.is_none())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn each_country_s_own_example_fits_and_its_other_doesn_t() {
        let v: Value = serde_json::from_str(TABLE).unwrap();
        let mut shaped = 0;
        for c in v["countries"].as_array().unwrap() {
            let country = c["country"].as_str().unwrap();
            if let (Some(fits), Some(doesnt)) = (c["fits"].as_str(), c["doesnt"].as_str()) {
                assert_eq!(of(fits, country).as_deref(), Some(fits), "{country} {fits}");
                assert_eq!(of(doesnt, country), None, "{country} {doesnt}");
                // Upper-cased as in English, whatever the case typed or the country's code's case.
                let lower = fits.to_lowercase();
                assert_eq!(
                    of(&lower, &country.to_lowercase()).as_deref(),
                    Some(lower.as_str()),
                    "{country}"
                );
                shaped += 1;
            }
        }
        assert!(
            shaped > 40,
            "the table gives most countries a shape: {shaped}"
        );
    }

    #[test]
    fn an_id_typed_on_a_phone_keyboard_is_read_as_the_table_reads_it_and_kept_as_typed() {
        for (id, country) in [
            ("２７ＡＡＰＦＵ０９３９Ｆ１ＺＷ", "IN"),
            ("12\u{3000}345\u{3000}678\u{3000}901", "AU"),
            ("١٢٣٤٥٦٧٨٩٠١", "AU"),
            ("۱۰۰۱۲۳۴۵۶۷۰۰۰۰۳", "AE"),
            ("12\u{2009}345\u{2009}678\u{2009}901", "AU"),
            ("ATU\u{2013}12345678", "AT"),
            ("ATU\u{2212}12345678", "AT"),
            ("DE 123.456-789", "DE"),
            ("FR\u{202f}40\u{a0}303\u{202f}265\u{202f}045", "FR"),
            ("27AAPFU0939F1ZW", "IN"),
            ("12345678901", "AU"),
            ("T1234567890123", "JP"),
            ("100123456700003", "AE"),
            ("CHE123456789MWST", "CH"),
        ] {
            assert_eq!(of(id, country).as_deref(), Some(id), "{country} {id:?}");
        }
        assert_eq!(of("  DE123456789 ", "DE").as_deref(), Some("DE123456789"));
        // Read as ASCII, the shape still has to fit: 14 digits aren't a TRN; another script's digits and an em space
        // aren't read as anything.
        for (id, country) in [
            ("١٠٠١٢٣٤٥٦٧٠٠٠٠", "AE"),
            ("DE१२३४५६७८९", "DE"),
            ("FR\u{2003}40303265045", "FR"),
            ("CHE123456789", "EE"),
        ] {
            assert_eq!(of(id, country), None, "{country} {id:?}");
        }
        assert_eq!(ascii('Ａ'), 'A');
        assert_eq!(ascii('～'), '~');
        assert_eq!(ascii('［'), '[');
        assert_eq!(ascii('｟'), '｟');
        assert_eq!(ascii('٠'), '0');
        assert_eq!(ascii('۹'), '9');
    }

    #[test]
    fn a_country_with_no_shape_or_not_listed_takes_one_printable_line_as_typed() {
        assert_eq!(of("201912345K", "SG").as_deref(), Some("201912345K"));
        assert_eq!(of("KW-REF 0042", "KW").as_deref(), Some("KW-REF 0042"));
        assert_eq!(of("株式会社 123", "ZZ").as_deref(), Some("株式会社 123"));
        let longest = "7".repeat(FREE_MAX);
        assert_eq!(of(&longest, "ZZ").as_deref(), Some(longest.as_str()));
        assert_eq!(of(&"7".repeat(FREE_MAX + 1), "ZZ"), None);
        for x in [
            "   ",
            "12\u{202e}34",
            "12\n34",
            "12\u{2028}34",
            "12\u{200d}34",
        ] {
            assert_eq!(of(x, "ZZ"), None, "{x:?}");
        }
    }

    #[test]
    fn an_id_holding_a_character_that_draws_nothing_is_refused_before_the_trim() {
        // Blank to the eye, in a country that takes any id as typed: it would print blank on an invoice.
        for (id, country) in [
            ("\u{3164}", "KY"),
            ("\u{2800}", "SG"),
            ("\u{ffa0}", "KW"),
            ("KW-REF\u{2800}0042", "KW"),
            // A byte-order mark pasted at either end is refused, never trimmed away, as tafs cloud does.
            ("\u{feff}DE123456789", "DE"),
            ("DE123456789\u{feff}", "DE"),
            ("\u{feff}201912345K", "SG"),
            // A hidden character Rust's trim would take away is refused too: checked on the id as typed.
            ("DE123456789\n", "DE"),
            ("\tDE123456789", "DE"),
            ("DE123456789\u{2028}", "DE"),
            ("\u{85}201912345K", "SG"),
        ] {
            assert_eq!(of(id, country), None, "{country} {id:?}");
        }
        // A space at an end is still trimmed, the ideographic one too.
        assert_eq!(
            of("DE123456789\u{3000}", "DE").as_deref(),
            Some("DE123456789")
        );
    }

    #[test]
    fn only_a_country_the_table_says_has_no_business_tax_id_asks_a_company_for_none() {
        assert!(asks_none("KY"));
        assert!(asks_none("kw"));
        assert!(!asks_none("DE"));
        assert!(!asks_none("AI")); // a name with no shape: one is asked for, taken as typed
        assert!(!asks_none("MC")); // not listed: one is asked for
    }
}
