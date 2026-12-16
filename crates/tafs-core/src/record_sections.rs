//! Activity as the record, in sections (`GET /v1/tafs/{id}/activity/sections/{cases | unknown}`):
//! cases, and messages from senders the door doesn't know, each its own list of rows that say what
//! happened and when, in tafs cloud's words and by its date rule, a page of 20 at a time with its
//! own cursor. A row has no buttons: it only opens where its item is, a case's thread or the
//! door's page, where a knock's answers are. Runs keep Activity's own page, filters and cursor.

use serde_json::Value;

use crate::work::segment;

/// The sections tafs cloud serves, in the order Activity draws them, before its runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SectionKind {
    Cases,
    Unknown,
}

impl SectionKind {
    pub const ALL: [SectionKind; 2] = [SectionKind::Cases, SectionKind::Unknown];

    /// The route's name for it.
    pub fn key(self) -> &'static str {
        match self {
            SectionKind::Cases => "cases",
            SectionKind::Unknown => "unknown",
        }
    }
}

/// Where a row opens, as tafs cloud names it (`open`). A row whose target the app can't read
/// isn't drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionOpen {
    /// `{screen: "case", taf, case}`: the case's thread.
    Case { taf: String, case: String },
    /// `{screen: "door", taf, door}`: the door's page, where a knock is answered.
    Door { taf: String, door: String },
}

impl SectionOpen {
    fn read(row: &Value) -> Option<SectionOpen> {
        let o = row.get("open")?.as_object()?;
        let text = |k: &str| {
            o.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let taf = text("taf")?;
        match o.get("screen").and_then(Value::as_str)? {
            "case" => Some(SectionOpen::Case {
                taf,
                case: text("case")?,
            }),
            "door" => Some(SectionOpen::Door {
                taf,
                door: text("door")?,
            }),
            _ => None,
        }
    }
}

/// One row, as tafs cloud serves it: its title (a case's handle, "Case 12", with its own subject
/// beside it; or tafs cloud's words for a knock, which has none), its state line and where it came in, its time and its day's title by the served date
/// rule, and, for a case waiting on the person, where its answer is ("Answer in KIFF support's
/// chat"). `at` is kept only to keep the newest of the same row across pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionEntry {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subject: Option<String>,
    pub line: Option<String>,
    pub source_line: Option<String>,
    pub time: String,
    pub day_title: String,
    pub at: String,
    pub open: SectionOpen,
    pub link: Option<String>,
}

impl SectionEntry {
    /// Leniently: none without its id, title, time, day or a target the app can read, never the
    /// page with it. Every text is tafs cloud's, trimmed; an empty one is none.
    fn read(row: &Value) -> Option<SectionEntry> {
        let text = |k: &str| {
            row.get(k)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        Some(SectionEntry {
            id: text("id")?,
            kind: text("kind").unwrap_or_default(),
            title: text("title")?,
            subject: text("subject"),
            line: text("line"),
            source_line: text("source_line"),
            time: text("time")?,
            day_title: text("day_title")?,
            at: text("at").unwrap_or_default(),
            open: SectionOpen::read(row)?,
            link: text("link"),
        })
    }
}

/// One section: its title in tafs cloud's words, its rows newest first, and the next page's
/// cursor (none: the section is whole).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub kind: SectionKind,
    pub title: String,
    pub entries: Vec<SectionEntry>,
    pub next: Option<String>,
}

/// A section's first page with no cursor, then each next one with the cursor tafs cloud gave.
pub fn path(taf: &str, kind: SectionKind, cursor: Option<&str>) -> String {
    let base = format!("/v1/tafs/{}/activity/sections/{}", segment(taf), kind.key());
    match cursor.filter(|c| !c.is_empty()) {
        Some(c) => format!("{base}?cursor={}", segment(c)),
        None => base,
    }
}

impl Section {
    /// Leniently: a row the app can't draw is left out, never the section with it. None for an
    /// answer that isn't this section, or has no title.
    pub fn read(kind: SectionKind, body: &[u8]) -> Option<Section> {
        let v: Value = serde_json::from_slice(body).ok()?;
        if v.get("kind").and_then(Value::as_str) != Some(kind.key()) {
            return None;
        }
        let title = v.get("title")?.as_str()?.trim();
        if title.is_empty() {
            return None;
        }
        let entries: Vec<SectionEntry> = v
            .get("entries")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(SectionEntry::read)
            .collect();
        let next = v
            .get("next")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let empty = Section {
            kind,
            title: title.to_string(),
            entries: Vec::new(),
            next: None,
        };
        Some(empty.then(Section {
            entries,
            next,
            ..Section {
                kind,
                title: String::new(),
                entries: Vec::new(),
                next: None,
            }
        }))
    }

    /// The section with its next page after it, in tafs cloud's order: one row per id, the newest
    /// (`at`) kept where it is now. The cursor is the new page's.
    pub fn then(mut self, more: Section) -> Section {
        for e in more.entries {
            match self.entries.iter().position(|x| x.id == e.id) {
                Some(at) if self.entries[at].at >= e.at => {}
                Some(at) => {
                    self.entries.remove(at);
                    self.entries.push(e);
                }
                None => self.entries.push(e),
            }
        }
        self.next = more.next;
        self
    }

    /// Its rows under their day's title, in tafs cloud's order: a day starts where its title
    /// changes. The app counts no day.
    pub fn days(&self) -> Vec<(&str, Vec<&SectionEntry>)> {
        let mut days: Vec<(&str, Vec<&SectionEntry>)> = Vec::new();
        for e in &self.entries {
            match days.last_mut() {
                Some((day, rows)) if *day == e.day_title => rows.push(e),
                _ => days.push((&e.day_title, vec![e])),
            }
        }
        days
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(id: &str, at: &str, day: &str, waiting: bool) -> String {
        let link = if waiting {
            r#", "link": "Answer in KIFF support's chat""#
        } else {
            ""
        };
        format!(
            r#"{{"id": "{id}", "kind": "case", "title": "Case {id}", "subject": "Refund for {id}", "line": "{}",
                "source_line": "By email", "time": "09:12", "day_title": "{day}", "at": "{at}",
                "open": {{"screen": "case", "taf": "t1", "case": "{id}"}}{link}}}"#,
            if waiting { "Needs you" } else { "Handled" }
        )
    }

    fn section(kind: &str, rows: &[String], next: Option<&str>) -> String {
        let next = next
            .map(|n| format!(r#", "next": "{n}""#))
            .unwrap_or_default();
        format!(
            r#"{{"kind": "{kind}", "title": "Cases", "entries": [{}]{next}}}"#,
            rows.join(", ")
        )
    }

    fn ids(s: &Section) -> Vec<&str> {
        s.entries.iter().map(|e| e.id.as_str()).collect()
    }

    #[test]
    fn a_case_row_says_what_happened_and_when_and_opens_its_thread() {
        let s = Section::read(
            SectionKind::Cases,
            section(
                "cases",
                &[
                    case("c2", "2026-12-15T09:12:00Z", "Today", true),
                    case("c1", "2026-12-14T08:00:00Z", "Yesterday", false),
                ],
                None,
            )
            .as_bytes(),
        )
        .unwrap();
        assert_eq!(s.title, "Cases");
        assert_eq!(s.next, None);
        let c2 = &s.entries[0];
        // Its handle is its title, with its own subject beside it.
        assert_eq!(c2.title, "Case c2");
        assert_eq!(c2.subject.as_deref(), Some("Refund for c2"));
        assert_eq!(c2.line.as_deref(), Some("Needs you"));
        assert_eq!(c2.source_line.as_deref(), Some("By email"));
        assert_eq!(
            (c2.time.as_str(), c2.day_title.as_str()),
            ("09:12", "Today")
        );
        assert_eq!(
            c2.open,
            SectionOpen::Case {
                taf: "t1".into(),
                case: "c2".into()
            }
        );
        // Only a case waiting on the person names where its answer is.
        assert_eq!(c2.link.as_deref(), Some("Answer in KIFF support's chat"));
        assert_eq!(s.entries[1].link, None);
    }

    #[test]
    fn an_unknown_sender_opens_the_doors_page_and_a_row_it_cant_open_isnt_drawn() {
        let s = Section::read(
            SectionKind::Unknown,
            r#"{"kind": "unknown", "title": "Unknown senders", "entries": [
                {"id": "k1", "kind": "knock", "title": "An unknown sender wrote",
                 "line": "By email · not paired · nothing was done", "time": "Tue 8 Dec",
                 "day_title": "Tuesday", "at": "2026-12-08T10:00:00Z",
                 "open": {"screen": "door", "taf": "t1", "door": "d1"}},
                {"id": "k2", "kind": "knock", "title": "An unknown sender wrote", "time": "10:00",
                 "day_title": "Today", "at": "2026-12-15T10:00:00Z",
                 "open": {"screen": "chat", "taf": "t1"}},
                {"id": "k3", "kind": "knock", "title": " ", "time": "10:00",
                 "day_title": "Today", "at": "2026-12-15T10:00:00Z",
                 "open": {"screen": "door", "taf": "t1", "door": "d1"}},
                {"id": "k4", "kind": "knock", "title": "An unknown sender wrote", "time": "10:00",
                 "day_title": "Today", "at": "2026-12-15T10:00:00Z",
                 "open": {"screen": "door", "taf": "t1"}}]}"#
                .as_bytes(),
        )
        .unwrap();
        assert_eq!(ids(&s), ["k1"]);
        assert_eq!(
            s.entries[0].open,
            SectionOpen::Door {
                taf: "t1".into(),
                door: "d1".into()
            }
        );
        assert_eq!(
            s.entries[0].line.as_deref(),
            Some("By email · not paired · nothing was done")
        );
        // A knock has no subject: never the sender's words.
        assert_eq!(s.entries[0].subject, None);
    }

    #[test]
    fn an_answer_for_another_section_or_with_no_title_isnt_read() {
        let cases = section("cases", &[], None);
        assert!(Section::read(SectionKind::Unknown, cases.as_bytes()).is_none());
        assert!(Section::read(
            SectionKind::Cases,
            br#"{"kind": "cases", "title": "", "entries": []}"#
        )
        .is_none());
        assert!(Section::read(SectionKind::Cases, b"not json").is_none());
        // Someone who doesn't manage the taf reads an empty section, still titled.
        let empty = Section::read(SectionKind::Cases, cases.as_bytes()).unwrap();
        assert!(empty.entries.is_empty());
        assert_eq!(empty.title, "Cases");
    }

    #[test]
    fn rows_fall_under_the_served_day_titles_in_order() {
        let s = Section::read(
            SectionKind::Cases,
            section(
                "cases",
                &[
                    case("c4", "2026-12-15T10:00:00Z", "Today", false),
                    case("c3", "2026-12-15T09:00:00Z", "Today", false),
                    case("c2", "2026-12-14T09:00:00Z", "Yesterday", false),
                    case("c1", "2026-12-08T09:00:00Z", "Tue 8 Dec", false),
                ],
                None,
            )
            .as_bytes(),
        )
        .unwrap();
        let days: Vec<(&str, Vec<&str>)> = s
            .days()
            .into_iter()
            .map(|(d, rows)| (d, rows.iter().map(|e| e.id.as_str()).collect()))
            .collect();
        assert_eq!(
            days,
            [
                ("Today", vec!["c4", "c3"]),
                ("Yesterday", vec!["c2"]),
                ("Tue 8 Dec", vec!["c1"])
            ]
        );
    }

    /// Pages of 20: the next 20 join after the first in tafs cloud's order, none twice (the
    /// newest of a row kept), and the section ends when a page names no next.
    #[test]
    fn twenty_then_the_next_twenty_join_once_each_in_order() {
        let rows = |from: usize| -> Vec<String> {
            (from..from + 20)
                .map(|n| {
                    case(
                        &format!("c{n:02}"),
                        &format!("2026-12-{:02}T09:00:00Z", 15 - n / 4),
                        "Earlier",
                        false,
                    )
                })
                .collect()
        };
        let first = Section::read(
            SectionKind::Cases,
            section("cases", &rows(0), Some("k-20")).as_bytes(),
        )
        .unwrap();
        assert_eq!(first.entries.len(), 20);
        assert_eq!(first.next.as_deref(), Some("k-20"));
        let second = Section::read(
            SectionKind::Cases,
            section("cases", &rows(20), None).as_bytes(),
        )
        .unwrap();
        let both = first.clone().then(second);
        let want: Vec<String> = (0..40).map(|n| format!("c{n:02}")).collect();
        assert_eq!(
            ids(&both),
            want.iter().map(String::as_str).collect::<Vec<_>>()
        );
        assert_eq!(both.next, None);
        // A row the first page had, served again as it was: once, where it was.
        let again = Section::read(
            SectionKind::Cases,
            section("cases", &rows(19)[..1], None).as_bytes(),
        )
        .unwrap();
        let joined = first.clone().then(again);
        assert_eq!(joined.entries.len(), 20);
        assert_eq!(joined.entries[19].id, "c19");
        // One that moved since: its newer self, at the end.
        let moved = Section::read(
            SectionKind::Cases,
            section(
                "cases",
                &[case("c03", "2026-12-16T09:00:00Z", "Today", true)],
                None,
            )
            .as_bytes(),
        )
        .unwrap();
        let joined = first.then(moved);
        assert_eq!(joined.entries.len(), 20);
        assert_eq!(joined.entries.last().map(|e| e.id.as_str()), Some("c03"));
        assert_eq!(joined.entries.iter().filter(|e| e.id == "c03").count(), 1);
    }

    #[test]
    fn its_path_names_the_section_and_carries_the_cursor() {
        assert_eq!(
            path("t 1", SectionKind::Cases, None),
            "/v1/tafs/t%201/activity/sections/cases"
        );
        assert_eq!(
            path("t1", SectionKind::Unknown, Some("a+b/c")),
            "/v1/tafs/t1/activity/sections/unknown?cursor=a%2Bb%2Fc"
        );
        assert_eq!(
            path("t1", SectionKind::Unknown, Some("")),
            "/v1/tafs/t1/activity/sections/unknown"
        );
    }
}
