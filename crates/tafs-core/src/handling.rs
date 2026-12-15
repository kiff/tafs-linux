//! The running list's page (`GET /v1/tafs/{id}/handling`), as the design of record draws it:
//! tafs cloud's groups in its order, each titled by it, so the app computes no day or week;
//! every row opening a case's or a run's Activity; and the cursor for the next page, which
//! Earlier loads as the person scrolls.

use serde_json::Value;

use crate::work::segment;

/// Where a row opens, as tafs cloud names it (`open`). Every row opens something; a row whose
/// target the app can't read isn't drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandlingOpen {
    /// `{screen: "case", taf, case}`: the case's Activity.
    Case { taf: String, case: String },
    /// `{screen: "activity", taf, run}`: the taf's Activity at that run.
    Run { taf: String, run: String },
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
            _ => None,
        }
    }
}

/// One row of the running list: where it opens. Its words follow tafs cloud's item shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandlingItem {
    pub open: HandlingOpen,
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
                    .filter_map(HandlingOpen::read)
                    .map(|open| HandlingItem { open })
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
        Some(HandlingList { groups, next })
    }

    /// The list with the next page after it: a group already drawn gains that page's rows at
    /// its end, a new one follows in tafs cloud's order, and the cursor is the new page's.
    pub fn then(mut self, more: HandlingList) -> HandlingList {
        for g in more.groups {
            match self.groups.iter_mut().find(|x| x.group == g.group) {
                Some(x) => x.items.extend(g.items),
                None => self.groups.push(g),
            }
        }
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

    fn case(c: &str) -> HandlingOpen {
        HandlingOpen::Case {
            taf: "t1".into(),
            case: c.into(),
        }
    }

    const PAGE1: &str = r#"{"groups": [
      {"group": "need_you", "title": "Needs you", "items": [{"open": {"screen": "case", "taf": "t1", "case": "c9"}}]},
      {"group": "today", "title": "Today", "items": [{"open": {"screen": "activity", "taf": "t1", "run": "r4"}}]},
      {"group": "earlier", "title": "Earlier", "items": [{"open": {"screen": "case", "taf": "t1", "case": "c2"}}]}],
     "next": "k-2"}"#;

    fn titles(l: &HandlingList) -> Vec<&str> {
        l.groups.iter().map(|g| g.title.as_str()).collect()
    }

    #[test]
    fn the_groups_are_tafs_clouds_in_its_order() {
        let page = read(PAGE1);
        assert_eq!(titles(&page), ["Needs you", "Today", "Earlier"]);
        assert_eq!(page.groups[0].items[0].open, case("c9"));
        assert_eq!(
            page.groups[1].items[0].open,
            HandlingOpen::Run {
                taf: "t1".into(),
                run: "r4".into()
            }
        );
        assert_eq!(page.next.as_deref(), Some("k-2"));
    }

    #[test]
    fn the_next_page_continues_its_group_and_ends_the_list() {
        let more = read(
            r#"{"groups": [{"group": "earlier", "title": "Earlier", "items": [{"open": {"screen": "case", "taf": "t1", "case": "c1"}}]}]}"#,
        );
        let both = read(PAGE1).then(more);
        assert_eq!(titles(&both), ["Needs you", "Today", "Earlier"]);
        let earlier: Vec<_> = both.groups[2].items.iter().map(|i| &i.open).collect();
        assert_eq!(earlier, [&case("c2"), &case("c1")]);
        assert_eq!(both.next, None);
        let later = read(PAGE1).then(read(
            r#"{"groups": [{"group": "x", "title": "Later", "items": [{"open": {"screen": "case", "taf": "t", "case": "c"}}]}], "next": "k-3"}"#,
        ));
        assert_eq!(titles(&later), ["Needs you", "Today", "Earlier", "Later"]);
        assert_eq!(later.next.as_deref(), Some("k-3"));
    }

    /// A row opens a case or a run, or isn't drawn; a group with no row left, or no key or
    /// title, isn't either.
    #[test]
    fn a_row_that_opens_nothing_is_not_drawn() {
        let page = read(
            r#"{"groups": [
              {"group": "today", "title": "Today", "items": [
                {"open": {"screen": "case", "taf": "t1"}}, {"open": {"screen": "activity", "taf": "t1", "case": "c"}},
                {"open": {"screen": "chat", "taf": "t1", "case": "c"}}, {"open": {"screen": "case", "case": "c"}},
                {"open": "c1"}, {}, 3, {"open": {"screen": "case", "taf": "t1", "case": "c5"}}]},
              {"group": "this_week", "title": "This week", "items": [{"open": {"screen": "case", "taf": "", "case": "c"}}]},
              {"group": "earlier", "title": "  ", "items": [{"open": {"screen": "case", "taf": "t", "case": "c"}}]},
              {"title": "Untitled", "items": [{"open": {"screen": "case", "taf": "t", "case": "c"}}]}],
             "next": ""}"#,
        );
        assert_eq!(titles(&page), ["Today"]);
        assert_eq!(page.groups[0].items.len(), 1);
        assert_eq!(page.groups[0].items[0].open, case("c5"));
        assert_eq!(page.next, None);
        assert_eq!(HandlingList::read(br#"{"groups": {}}"#), None);
        assert_eq!(HandlingList::read(b"[]"), None);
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
