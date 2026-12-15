//! The running list's page (`GET /v1/tafs/{id}/handling`), as the design of record draws it:
//! tafs cloud's groups in its order, each titled by it, so the app computes no day or week;
//! every row opening its case, Needs you at a run waiting on the person, or a run's record in
//! Activity; and the cursor for the next page, which
//! Earlier loads as the person scrolls.

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::words::WordBook;
use crate::work::segment;

/// Where a row opens, as tafs cloud names it (`open`). Every row opens something; a row whose
/// target the app can't read isn't drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandlingOpen {
    /// `{screen: "case", taf, case}`: the case's Activity.
    Case { taf: String, case: String },
    /// `{screen: "activity", taf, run}`: the taf's Activity at that run, a run waiting on others.
    Run { taf: String, run: String },
    /// `{screen: "needs_you", taf, run, hold?}`: a run waiting on the person opens Needs you, where
    /// its answer is (Activity is a record with no buttons), at the card of KIFF's hold when tafs
    /// cloud names it, else at the top.
    NeedsYou {
        taf: String,
        run: String,
        hold: Option<String>,
    },
}

impl HandlingOpen {
    fn read(row: &Value) -> Option<HandlingOpen> {
        let o = row.get("open")?.as_object()?;
        let text = |k: &str| {
            o.get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        let taf = text("taf")?;
        match o.get("screen").and_then(Value::as_str)? {
            "case" => Some(HandlingOpen::Case {
                taf,
                case: text("case")?,
            }),
            "activity" => Some(HandlingOpen::Run {
                taf,
                run: text("run")?,
            }),
            "needs_you" => Some(HandlingOpen::NeedsYou {
                taf,
                run: text("run")?,
                hold: text("hold").filter(|h| !h.trim().is_empty()),
            }),
            _ => None,
        }
    }
}

/// One row of the running list, as tafs cloud serves it (contracts/taf-handling.json): its id (a
/// case's or a run's), its kind, its state and tafs cloud's finished line for it, when it last
/// moved (`since`, never shown: the group dates the row), a case's door, and where it opens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlingItem {
    pub item: String,
    pub kind: String,
    pub state: String,
    pub line: String,
    pub since: Option<DateTime<Utc>>,
    pub door: Option<String>,
    pub open: HandlingOpen,
}

impl HandlingItem {
    /// Leniently: none without its id, its line, or a target the app can read, never the page
    /// with it. The line and door are tafs cloud's words, trimmed.
    fn read(row: &Value) -> Option<HandlingItem> {
        let text = |k: &str| row.get(k).and_then(Value::as_str).map(str::trim);
        let item = text("item").filter(|s| !s.is_empty())?.to_string();
        let line = text("line").filter(|s| !s.is_empty())?.to_string();
        Some(HandlingItem {
            item,
            kind: text("kind").unwrap_or_default().to_string(),
            state: text("state").unwrap_or_default().to_string(),
            line,
            since: text("since")
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|t| t.with_timezone(&Utc)),
            door: text("door").filter(|s| !s.is_empty()).map(str::to_string),
            open: HandlingOpen::read(row)?,
        })
    }

    /// The row's title, as the chat's: a case "From {door}" (`chat.handling.case_from`), a run
    /// "A scheduled run" (`chat.handling.run`); a case with no door has none, and its line stands
    /// alone.
    pub fn title(&self, w: &WordBook) -> Option<String> {
        match (&self.open, &self.door) {
            (HandlingOpen::Case { .. }, Some(door)) => {
                w.get("chat.handling.case_from", &[("door", door)]).ok()
            }
            (HandlingOpen::Run { .. } | HandlingOpen::NeedsYou { .. }, _) => {
                w.line("chat.handling.run").ok()
            }
            _ => None,
        }
    }

    /// Whether this row is the same item as `other` but older: the newer one is kept.
    fn older_than(&self, other: &HandlingItem) -> bool {
        self.item == other.item && self.since < other.since
    }
}

/// One of the groups (Needs you, Today, This week, Earlier), titled in tafs cloud's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlingGroup {
    pub group: String,
    pub title: String,
    pub items: Vec<HandlingItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HandlingList {
    pub groups: Vec<HandlingGroup>,
    /// The next page's cursor; none: the list is whole.
    pub next: Option<String>,
}

/// The first page with no cursor, then each next one with the cursor tafs cloud gave.
pub fn path(taf: &str, cursor: Option<&str>) -> String {
    match cursor.filter(|c| !c.is_empty()) {
        Some(c) => format!("/v1/tafs/{}/handling?cursor={}", segment(taf), segment(c)),
        None => format!("/v1/tafs/{}/handling", segment(taf)),
    }
}

impl HandlingList {
    /// Leniently: a group without its key or title, or with no row the app can draw, is left
    /// out, and so is a row whose target it can't read; never the page with them. None for an
    /// answer without a list of groups.
    pub fn read(body: &[u8]) -> Option<HandlingList> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let groups = v
            .get("groups")?
            .as_array()?
            .iter()
            .filter_map(|g| {
                let group = g.get("group")?.as_str().filter(|s| !s.is_empty())?;
                let title = g.get("title")?.as_str()?.trim();
                let items: Vec<HandlingItem> = g
                    .get("items")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(HandlingItem::read)
                    .collect();
                (!title.is_empty() && !items.is_empty()).then(|| HandlingGroup {
                    group: group.to_string(),
                    title: title.to_string(),
                    items,
                })
            })
            .collect();
        let next = v
            .get("next")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        Some(HandlingList::default().then(HandlingList { groups, next }))
    }

    /// The list with the next page after it: a group already drawn gains that page's rows at
    /// its end, a new one follows in tafs cloud's order, and the cursor is the new page's. One row
    /// per item, the newest kept (`since`) where it is: an item that moved shows once, where it
    /// is now.
    pub fn then(mut self, more: HandlingList) -> HandlingList {
        for g in more.groups {
            let at = match self.groups.iter().position(|x| x.group == g.group) {
                Some(at) => at,
                None => {
                    self.groups.push(HandlingGroup {
                        items: Vec::new(),
                        ..g.clone()
                    });
                    self.groups.len() - 1
                }
            };
            for item in g.items {
                let kept = self
                    .groups
                    .iter()
                    .flat_map(|x| &x.items)
                    .any(|i| i.item == item.item && !i.older_than(&item));
                if kept {
                    continue;
                }
                for x in &mut self.groups {
                    x.items.retain(|i| !i.older_than(&item));
                }
                self.groups[at].items.push(item);
            }
        }
        self.groups.retain(|g| !g.items.is_empty());
        self.next = more.next;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(json: &str) -> HandlingList {
        HandlingList::read(json.as_bytes()).unwrap()
    }

    fn en() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    fn case_row(item: &str, since: &str, line: &str, door: &str) -> String {
        format!(
            r#"{{"item": "{item}", "kind": "case", "state": "waiting_on_you", "line": "{line}", "since": "{since}", "door": "{door}", "open": {{"screen": "case", "taf": "t1", "case": "{item}"}}}}"#
        )
    }

    fn case(item: &str) -> String {
        case_row(item, "2026-12-15T09:00:00Z", "Needs you", "email")
    }

    fn run(item: &str) -> String {
        format!(
            r#"{{"item": "{item}", "kind": "run", "state": "working", "line": "Working on it", "since": "2026-12-15T09:00:00Z", "open": {{"screen": "activity", "taf": "t1", "run": "{item}"}}}}"#
        )
    }

    fn page1() -> String {
        format!(
            r#"{{"groups": [
              {{"group": "need_you", "title": "Needs you", "items": [{}]}},
              {{"group": "today", "title": "Today", "items": [{}]}},
              {{"group": "earlier", "title": "Earlier", "items": [{}]}}],
             "next": "k-2"}}"#,
            case("c9"),
            run("r4"),
            case_row("c2", "2026-12-01T09:00:00Z", "Handled", "email")
        )
    }

    fn one(group: &str, title: &str, rows: &[String]) -> String {
        format!(
            r#"{{"groups": [{{"group": "{group}", "title": "{title}", "items": [{}]}}]}}"#,
            rows.join(", ")
        )
    }

    fn titles(l: &HandlingList) -> Vec<&str> {
        l.groups.iter().map(|g| g.title.as_str()).collect()
    }

    fn ids(g: &HandlingGroup) -> Vec<&str> {
        g.items.iter().map(|i| i.item.as_str()).collect()
    }

    /// tafs cloud's own first page (contracts/taf-handling.json on its route's branch).
    #[test]
    fn tafs_clouds_first_page_is_read_as_served() {
        let page = read(
            r#"{"groups": [{"group": "need_you", "title": "Needs you", "items": [{"item": "c-0000000000000000000000", "kind": "case",
              "state": "waiting_on_you", "line": "Needs you", "since": "2026-10-24T09:00:00.000Z", "door": "email",
              "open": {"screen": "case", "taf": "taf-aaaa0000000000000000", "case": "c-0000000000000000000000"}}]}]}"#,
        );
        let row = &page.groups[0].items[0];
        assert_eq!(
            row,
            &HandlingItem {
                item: "c-0000000000000000000000".into(),
                kind: "case".into(),
                state: "waiting_on_you".into(),
                line: "Needs you".into(),
                since: DateTime::parse_from_rfc3339("2026-10-24T09:00:00Z")
                    .ok()
                    .map(|t| t.with_timezone(&Utc)),
                door: Some("email".into()),
                open: HandlingOpen::Case {
                    taf: "taf-aaaa0000000000000000".into(),
                    case: "c-0000000000000000000000".into()
                },
            }
        );
        assert_eq!(row.title(&en()).as_deref(), Some("From email"));
        assert_eq!(page.next, None);
    }

    /// The German page once the case is closed (contracts/taf-handling-closed.json).
    #[test]
    fn a_closed_cases_page_draws_tafs_clouds_words() {
        let page = read(
            r#"{"groups": [{"group": "today", "title": "Heute", "items": [{"item": "c-0000000000000000000000", "kind": "case",
              "state": "closed", "line": "Geschlossen", "since": "2026-10-24T09:00:00.000Z", "door": "E-Mail",
              "open": {"screen": "case", "taf": "taf-aaaa0000000000000000", "case": "c-0000000000000000000000"}}]}]}"#,
        );
        let g = &page.groups[0];
        assert_eq!(
            (
                g.title.as_str(),
                g.items[0].line.as_str(),
                g.items[0].door.as_deref()
            ),
            ("Heute", "Geschlossen", Some("E-Mail"))
        );
    }

    #[test]
    fn the_groups_are_tafs_clouds_in_its_order() {
        let page = read(&page1());
        assert_eq!(titles(&page), ["Needs you", "Today", "Earlier"]);
        assert_eq!(
            page.groups[1].items[0].open,
            HandlingOpen::Run {
                taf: "t1".into(),
                run: "r4".into()
            }
        );
        assert_eq!(
            page.groups[1].items[0].title(&en()).as_deref(),
            Some("A scheduled run")
        );
        assert_eq!(page.next.as_deref(), Some("k-2"));
    }

    #[test]
    fn the_next_page_continues_its_group_and_ends_the_list() {
        let more = read(&one(
            "earlier",
            "Earlier",
            &[case_row("c1", "2026-11-30T09:00:00Z", "Handled", "email")],
        ));
        let both = read(&page1()).then(more);
        assert_eq!(titles(&both), ["Needs you", "Today", "Earlier"]);
        assert_eq!(ids(&both.groups[2]), ["c2", "c1"]);
        assert_eq!(both.next, None);
        let mut later_page = one("x", "Later", &[case("c0")]);
        later_page.insert_str(later_page.len() - 1, r#", "next": "k-3""#);
        let later = read(&page1()).then(read(&later_page));
        assert_eq!(titles(&later), ["Needs you", "Today", "Earlier", "Later"]);
        assert_eq!(later.next.as_deref(), Some("k-3"));
    }

    /// One row per item, the newest kept where it is: an item that moved between pages shows once.
    #[test]
    fn an_item_shows_once_the_newest_kept() {
        let moved = read(&page1()).then(read(&one(
            "today",
            "Today",
            &[case_row(
                "c2",
                "2026-12-15T10:00:00Z",
                "Working on it",
                "email",
            )],
        )));
        assert_eq!(ids(&moved.groups[1]), ["r4", "c2"]);
        assert_eq!(moved.groups[1].items[1].line, "Working on it");
        assert_eq!(titles(&moved), ["Needs you", "Today"]);
        let stale = read(&page1()).then(read(&one(
            "earlier",
            "Earlier",
            &[case_row("c9", "2026-11-01T09:00:00Z", "Needs you", "email")],
        )));
        assert_eq!(ids(&stale.groups[0]), ["c9"]);
        assert_eq!(ids(&stale.groups[2]), ["c2"]);
        let twice = read(&one(
            "today",
            "Today",
            &[
                case_row("c5", "2026-12-15T08:00:00Z", "Old", "email"),
                case_row("c5", "2026-12-15T09:00:00Z", "New", "email"),
            ],
        ));
        assert_eq!(twice.groups[0].items.len(), 1);
        assert_eq!(twice.groups[0].items[0].line, "New");
    }

    /// A row opens a case or a run with tafs cloud's line, or isn't drawn; a group with no row
    /// left, or no key or title, isn't either.
    #[test]
    fn a_row_that_opens_nothing_or_says_nothing_is_not_drawn() {
        let page = read(&format!(
            r#"{{"groups": [
              {{"group": "today", "title": "Today", "items": [
                {{"item": "a", "line": "L", "open": {{"screen": "case", "taf": "t1"}}}},
                {{"item": "b", "line": "L", "open": {{"screen": "activity", "taf": "t1", "case": "c"}}}},
                {{"item": "c", "line": "L", "open": {{"screen": "chat", "taf": "t1", "case": "c"}}}},
                {{"item": "d", "line": "L", "open": {{"screen": "case", "case": "c"}}}},
                {{"item": "e", "line": "L", "open": "c1"}}, {{}}, 3,
                {{"line": "L", "open": {{"screen": "case", "taf": "t1", "case": "f"}}}},
                {{"item": "g", "line": "  ", "open": {{"screen": "case", "taf": "t1", "case": "g"}}}},
                {{"item": "h", "line": 3, "open": {{"screen": "case", "taf": "t1", "case": "h"}}}},
                {}]}},
              {{"group": "this_week", "title": "This week", "items": [{{"item": "x", "line": "L", "open": {{"screen": "case", "taf": "", "case": "c"}}}}]}},
              {{"group": "earlier", "title": "  ", "items": [{}]}},
              {{"title": "Untitled", "items": [{}]}}],
             "next": ""}}"#,
            case_row("c5", "2026-12-15T09:00:00Z", "Needs you", " "),
            case("c6"),
            case("c7")
        ));
        assert_eq!(titles(&page), ["Today"]);
        assert_eq!(ids(&page.groups[0]), ["c5"]);
        assert_eq!(page.groups[0].items[0].door, None);
        assert_eq!(page.groups[0].items[0].title(&en()), None);
        assert_eq!(page.next, None);
        assert_eq!(HandlingList::read(br#"{"groups": {}}"#), None);
        assert_eq!(HandlingList::read(b"[]"), None);
    }

    /// A run waiting on the person opens Needs you, where its answer is (Activity is a record with
    /// no buttons): at the hold's card when tafs cloud names it, else at the top. One waiting on
    /// others opens its record; a Needs you with no run, or a blank hold, is read as served.
    #[test]
    fn a_run_waiting_on_the_person_opens_needs_you_at_its_hold() {
        let page = read(
            r#"{"groups": [{"group": "need_you", "title": "Needs you", "items": [
              {"item": "r1", "kind": "run", "state": "waiting_on_you", "line": "Needs you", "since": "2026-12-15T09:00:00Z",
               "open": {"screen": "needs_you", "taf": "t1", "run": "r1", "hold": "ce_1"}},
              {"item": "r2", "kind": "run", "state": "waiting_on_you", "line": "Needs you", "since": "2026-12-15T08:00:00Z",
               "open": {"screen": "needs_you", "taf": "t1", "run": "r2"}},
              {"item": "r3", "kind": "run", "state": "waiting_on_you", "line": "Needs you", "since": "2026-12-15T07:00:00Z",
               "open": {"screen": "needs_you", "taf": "t1", "run": "r3", "hold": "  "}},
              {"item": "r4", "kind": "run", "state": "waiting_on_you", "line": "Needs you", "since": "2026-12-15T06:00:00Z",
               "open": {"screen": "needs_you", "taf": "t1"}},
              {"item": "r5", "kind": "run", "state": "waiting_on_them", "line": "Waiting for them", "since": "2026-12-15T05:00:00Z",
               "open": {"screen": "activity", "taf": "t1", "run": "r5"}}]}]}"#,
        );
        let opens: Vec<_> = page.groups[0]
            .items
            .iter()
            .map(|i| i.open.clone())
            .collect();
        let needs_you = |run: &str, hold: Option<&str>| HandlingOpen::NeedsYou {
            taf: "t1".into(),
            run: run.into(),
            hold: hold.map(str::to_string),
        };
        assert_eq!(
            opens,
            [
                needs_you("r1", Some("ce_1")),
                needs_you("r2", None),
                needs_you("r3", None),
                HandlingOpen::Run {
                    taf: "t1".into(),
                    run: "r5".into()
                },
            ]
        );
        // A run is titled as one whichever way it opens.
        for item in &page.groups[0].items {
            assert_eq!(item.title(&en()).as_deref(), Some("A scheduled run"));
        }
    }

    /// Pages of 20 (the owner, 16 Dec: "pagination when there are 20 items or plus"): the first
    /// 20 show, the next 20 join under the same group as the end shows, in tafs cloud's order,
    /// none twice, and the list ends when a page names no next.
    #[test]
    fn twenty_then_the_next_twenty_join_once_each_in_order() {
        let rows = |from: usize| -> Vec<String> {
            (from..from + 20)
                .map(|n| {
                    let at = format!("2026-11-{:02}T09:{:02}:00Z", 28 - n / 60, 59 - n % 60);
                    case_row(&format!("c{n:02}"), &at, "Handled", "email")
                })
                .collect()
        };
        let page = |from: usize, next: Option<&str>| {
            let mut p = one("earlier", "Earlier", &rows(from));
            if let Some(n) = next {
                p.insert_str(p.len() - 1, &format!(r#", "next": "{n}""#));
            }
            read(&p)
        };
        let first = page(0, Some("k-20"));
        assert_eq!(first.groups[0].items.len(), 20);
        assert_eq!(first.next.as_deref(), Some("k-20"));
        // The second page, and once more with a row the first already had: it shows once.
        let both = first.then(page(20, None));
        let want: Vec<String> = (0..40).map(|n| format!("c{n:02}")).collect();
        assert_eq!(ids(&both.groups[0]), want);
        assert_eq!(both.next, None);
        let again = page(0, Some("k-20")).then(page(19, None));
        assert_eq!(again.groups[0].items.len(), 39);
    }

    #[test]
    fn its_path_carries_the_cursor_tafs_cloud_gave() {
        assert_eq!(path("t/1", None), "/v1/tafs/t%2F1/handling");
        assert_eq!(
            path("t1", Some("k+2=")),
            "/v1/tafs/t1/handling?cursor=k%2B2%3D"
        );
        assert_eq!(path("t1", Some("")), "/v1/tafs/t1/handling");
    }
}
