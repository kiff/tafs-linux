//! Connect apps (`ConnectAppsView`, `ConnectColumns`, `ConnectRow`): what tafs cloud offers to
//! connect (`TafsCloud.ConnectApps`, `GET /v1/connect/apps`), the person's own first, in tafs
//! cloud's order and words. Read as strictly as the iPad's decoder: an app it can't read fails
//! the read, as on the iPad; its words are lenient.

use serde_json::Value;

use crate::words::{list, WordBook, WordsError};

/// One app of the catalog (`ConnectApps.App`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    pub entry: String,
    pub vendor: String,
    pub title: String,
    pub name: Option<String>,
    pub subtitle: Option<String>,
    pub icon: Option<String>,
    pub logo: Option<String>,
    /// oauth or key.
    pub how: String,
    /// connected, available, needs_reconnect, needs_setup or signed_in.
    pub state: String,
    pub grant: Option<String>,
    pub line: Option<String>,
    pub method: Option<String>,
    pub connected_flag: bool,
    pub setup_words: Option<String>,
    pub whose: Option<String>,
    /// tafs cloud's names of the tafs that use it; none when it sends none.
    pub used_by: Option<Vec<String>>,
    /// The tafs that need it (`needed_by`), by tafs cloud's id and name: "Which taf?" lists only
    /// these, and none means Ask Coach. None from a tafs cloud before it, or a list it can't read.
    pub needed_by: Option<Vec<UsedBy>>,
    /// Its live connections made under a taf that doesn't need it (`misplaced`).
    pub misplaced: Vec<Misplaced>,
    /// Who keeps each of its connections' sign-in or key, by grant, in tafs cloud's words
    /// ("Composio holds it", "tafs keeps it encrypted"): its `connections`' `route.holder_words`,
    /// sent only with this device's signed grants read, drawn visible. A connection tafs cloud
    /// names nobody for has none here, never a guess (the iPad's `holderLine`).
    pub holders: std::collections::BTreeMap<String, String>,
    /// The app's key, one row per app (kiff/tafs `docs/api.md`, "One row per app"): tafs cloud
    /// merges an app's routes into one row, whose other fields are the chosen route's. None from a
    /// tafs cloud before it, and then the row is its entry.
    pub app: Option<String>,
    /// The chosen route's entry, the one Connect starts (`route`).
    pub route: Option<String>,
    /// Every route to the app, the chosen one first (`routes`), each with its grant when it has
    /// one. Empty from a tafs cloud before it.
    pub routes: Vec<Route>,
    /// What its own page holds, by taf, as tafs cloud sends it ([`crate::connect_page`]).
    pub page: crate::connect_page::AppPage,
}

/// One route to an app (`routes[]`, the iPhone's `ConnectApps.Route`): our own registered app
/// (`own`) or the managed sign-in (`managed`), with where it stands and its grant.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Route {
    pub entry: String,
    /// `own` or `managed`; empty when unsaid.
    pub kind: String,
    pub state: String,
    pub grant: Option<String>,
    /// oauth or key; empty from a tafs cloud that doesn't say.
    pub how: String,
    /// What this way connects, as its own row would read.
    pub name: Option<String>,
    /// Who keeps its sign-in or key, in tafs cloud's words; none where it names nobody.
    pub holder_words: Option<String>,
}

impl Route {
    /// A key of the app's own, typed on the phone, and no sign-in.
    pub fn takes_key(&self) -> bool {
        self.how == "key"
    }

    /// Read on its own, as the iPhone's `LenientItem<Route>`: none without its entry; a field of
    /// another shape is unsaid.
    fn read(v: &Value) -> Option<Route> {
        Some(Route {
            entry: v.get("entry")?.as_str()?.to_string(),
            kind: v
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            state: v
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("available")
                .to_string(),
            grant: v
                .get("grant")
                .and_then(Value::as_str)
                .filter(|g| !g.is_empty())
                .map(str::to_string),
            how: v
                .get("how")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            name: words(v, "name"),
            holder_words: words(v, "holder_words"),
        })
    }
}

/// A taf by tafs cloud's id and name (`ConnectApps.UsedBy`): each field a string where it's there,
/// else empty.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UsedBy {
    pub taf: String,
    pub name: String,
}

impl UsedBy {
    fn read(v: &Value) -> Result<UsedBy, ()> {
        if !v.is_object() {
            return Err(());
        }
        Ok(UsedBy {
            taf: strict_text(v, "taf")?.unwrap_or_default(),
            name: strict_text(v, "name")?.unwrap_or_default(),
        })
    }
}

/// A live connection of an app made under a taf that doesn't need it (`ConnectApps.Misplaced`):
/// its grant, and that taf.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Misplaced {
    pub grant: String,
    pub taf: String,
    pub name: String,
}

impl Misplaced {
    fn read(v: &Value) -> Result<Misplaced, ()> {
        Ok(Misplaced {
            grant: v
                .get("grant")
                .and_then(Value::as_str)
                .ok_or(())?
                .to_string(),
            taf: strict_text(v, "taf")?.unwrap_or_default(),
            name: strict_text(v, "name")?.unwrap_or_default(),
        })
    }
}

/// A removed taf's live connection, with the live tafs whose Cards still use it
/// (`ConnectApps.RemovedGrant`): Clear keeps those.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemovedGrant {
    pub grant: String,
    pub used_by: Vec<UsedBy>,
}

/// A taf removed since, as tafs cloud names it from KIFF's archived agents
/// (`ConnectApps.RemovedTaf`). Its live connections come only with this device's signed grants
/// read: none means no Clear.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RemovedTaf {
    pub agent: String,
    pub removed_at: Option<String>,
    pub grants: Option<Vec<RemovedGrant>>,
}

impl RemovedTaf {
    fn read(t: &Value) -> Result<RemovedTaf, ()> {
        fn list<T>(
            v: &Value,
            key: &str,
            each: fn(&Value) -> Result<T, ()>,
        ) -> Result<Option<Vec<T>>, ()> {
            match v.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::Array(a)) => a.iter().map(each).collect::<Result<_, _>>().map(Some),
                Some(_) => Err(()),
            }
        }
        fn grant(g: &Value) -> Result<RemovedGrant, ()> {
            Ok(RemovedGrant {
                grant: g
                    .get("grant")
                    .and_then(Value::as_str)
                    .ok_or(())?
                    .to_string(),
                used_by: list(g, "used_by", UsedBy::read)?.unwrap_or_default(),
            })
        }
        Ok(RemovedTaf {
            agent: t
                .get("agent")
                .and_then(Value::as_str)
                .ok_or(())?
                .to_string(),
            removed_at: strict_text(t, "removed_at")?,
            grants: list(t, "grants", grant)?,
        })
    }
}

/// A string where it's there; a value of another kind fails the read (`decodeIfPresent`).
fn strict_text(v: &Value, key: &str) -> Result<Option<String>, ()> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(()),
    }
}

/// tafs cloud's words: trimmed, none when blank or not a string.
fn words(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

impl App {
    fn read(v: &Value) -> Result<App, ()> {
        Ok(App {
            entry: v
                .get("entry")
                .and_then(Value::as_str)
                .ok_or(())?
                .to_string(),
            vendor: strict_text(v, "vendor")?.unwrap_or_default(),
            title: strict_text(v, "title")?.unwrap_or_default(),
            icon: strict_text(v, "icon")?,
            logo: v.get("logo").and_then(Value::as_str).map(str::to_string),
            how: strict_text(v, "how")?.unwrap_or_else(|| "oauth".into()),
            state: strict_text(v, "state")?.unwrap_or_else(|| "available".into()),
            grant: strict_text(v, "grant")?,
            name: words(v, "name"),
            subtitle: words(v, "subtitle"),
            line: words(v, "line"),
            whose: words(v, "whose"),
            method: words(v, "method"),
            setup_words: words(v, "words"),
            connected_flag: v.get("connected").and_then(Value::as_bool).unwrap_or(false),
            // [{taf, name}], by tafs cloud's names; anything else reads as none sent.
            used_by: v.get("used_by").and_then(Value::as_array).and_then(|a| {
                let named: Option<Vec<Option<String>>> = a
                    .iter()
                    .map(|n| {
                        let o = n.as_object()?;
                        match o.get("name") {
                            None | Some(Value::Null) => Some(None),
                            Some(Value::String(s)) => Some(Some(s.trim().to_string())),
                            Some(_) => None,
                        }
                    })
                    .collect();
                named.map(|n| n.into_iter().flatten().filter(|s| !s.is_empty()).collect())
            }),
            // A list it can't read is none sent: every taf you manage, never a guess from half a
            // list. One without its taf's id is left out.
            needed_by: v
                .get("needed_by")
                .and_then(Value::as_array)
                .and_then(|a| {
                    a.iter()
                        .map(UsedBy::read)
                        .collect::<Result<Vec<_>, _>>()
                        .ok()
                })
                .map(|n| n.into_iter().filter(|u| !u.taf.is_empty()).collect()),
            misplaced: v
                .get("misplaced")
                .and_then(Value::as_array)
                .and_then(|a| {
                    a.iter()
                        .map(Misplaced::read)
                        .collect::<Result<Vec<_>, _>>()
                        .ok()
                })
                .unwrap_or_default(),
            holders: holders_of(v),
            // Read leniently, as the iPhone's: a key or route of another shape is unsaid, never
            // the app.
            app: v
                .get("app")
                .and_then(Value::as_str)
                .filter(|a| !a.is_empty())
                .map(str::to_string),
            route: v
                .get("route")
                .and_then(Value::as_str)
                .filter(|r| !r.is_empty())
                .map(str::to_string),
            routes: v
                .get("routes")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Route::read).collect())
                .unwrap_or_default(),
            page: crate::connect_page::AppPage::read(v),
        })
    }

    /// `rowKey`: what makes a row one, the app's key, else its entry.
    pub fn key(&self) -> &str {
        self.app.as_deref().unwrap_or(&self.entry)
    }

    /// The entries of all its routes, its own first, once each.
    pub fn entries(&self) -> Vec<&str> {
        let mut out = vec![self.entry.as_str()];
        for r in &self.routes {
            if !out.contains(&r.entry.as_str()) {
                out.push(&r.entry);
            }
        }
        out
    }

    /// `grants`: every connection to the app, through any route: the row's own and each route's,
    /// once each.
    pub fn grants(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for g in std::iter::once(self.grant.as_deref())
            .chain(self.routes.iter().map(|r| r.grant.as_deref()))
        {
            if let Some(g) = g.filter(|g| !g.is_empty()) {
                if !out.contains(&g) {
                    out.push(g);
                }
            }
        }
        out
    }

    /// Its routes; from a tafs cloud that sent none, its own entry as its one route.
    fn routes_or_own(&self) -> Vec<Route> {
        if self.routes.is_empty() {
            vec![Route {
                entry: self.entry.clone(),
                kind: String::new(),
                state: self.state.clone(),
                grant: self.grant.clone(),
                how: self.how.clone(),
                ..Route::default()
            }]
        } else {
            self.routes.clone()
        }
    }

    /// `displayName`: tafs cloud's `name`, else its `title`.
    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.title)
    }
    pub fn connected(&self) -> bool {
        self.state == "connected" || self.connected_flag
    }
    /// The ways to connect it, the leading one first, as tafs cloud orders them: those that can be connected today. A tafs cloud that
    /// lists no routes has the row's own entry.
    pub fn ways(&self) -> Vec<Route> {
        self.routes_or_own()
            .into_iter()
            .filter(|r| r.state != "needs_setup")
            .collect()
    }

    /// Connects with a key, by `method` where tafs cloud sends it, else `how`.
    pub fn takes_key(&self) -> bool {
        self.method.as_deref().unwrap_or(&self.how) == "key"
    }
    pub fn needs_reconnect(&self) -> bool {
        self.state == "needs_reconnect"
    }
    /// Not set up for anyone to connect yet: no Connect, only tafs cloud's words.
    pub fn needs_setup(&self) -> bool {
        self.state == "needs_setup"
    }
    /// Connected, signed in, or to sign in again: the person's own, under Yours.
    pub fn yours(&self) -> bool {
        self.connected() || self.needs_reconnect() || self.state == "signed_in"
    }
}

/// A page of Connect apps (`TafsCloud.ConnectApps`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConnectApps {
    pub apps: Vec<App>,
    /// The tafs removed since, newest first: a connection whose `request.agent` is one is a
    /// removed taf's.
    pub removed_tafs: Vec<RemovedTaf>,
    /// Coach can draft a vendor that isn't listed.
    pub by_key: bool,
    pub provider: Option<String>,
    pub next_cursor: Option<String>,
    /// The two ways a taf can use websites (`ways`), each read on its own.
    pub ways: Vec<crate::browser_ways::Way>,
    /// Each saved sign-in on a `cloud` connection, with its health (`saved_sign_ins`).
    pub saved_sign_ins: Vec<crate::browser_ways::SavedSignIn>,
    /// The cloud browser's sites, each once with its tafs (`cloud_sites`); none where tafs cloud sent no list.
    pub cloud_sites: Option<Vec<crate::connect_page::CloudSite>>,
}

impl ConnectApps {
    /// tafs cloud's answer; none when any app, or a field of the page, can't be read.
    pub fn read(body: &[u8]) -> Option<ConnectApps> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let apps = match v.get("apps") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a.iter().map(App::read).collect::<Result<_, _>>().ok()?,
            Some(_) => return None,
        };
        let by_key = match v.get("by_key") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return None,
        };
        // `removed_tafs` must read too, as on the iPad (`RemovedTaf`, `RemovedGrant`, `UsedBy`).
        let removed_tafs = match v.get("removed_tafs") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(a)) => a
                .iter()
                .map(RemovedTaf::read)
                .collect::<Result<_, _>>()
                .ok()?,
            Some(_) => return None,
        };
        Some(ConnectApps {
            apps,
            removed_tafs,
            by_key,
            provider: strict_text(&v, "provider").ok()?,
            next_cursor: strict_text(&v, "next_cursor").ok()?,
            ways: crate::browser_ways::ways(&v),
            saved_sign_ins: crate::browser_ways::saved_sign_ins(&v),
            cloud_sites: crate::connect_page::cloud_sites(&v),
        })
    }

    /// `loadMoreConnectApps`: the next page's apps merged into those shown, one row per app
    /// ([`merged`]); `by_key` from either; the next page's cursor.
    pub fn add(&mut self, page: ConnectApps) {
        self.apps = merged(std::mem::take(&mut self.apps), page.apps);
        self.by_key = self.by_key || page.by_key;
        // The removed tafs stay as the first page read them, with its proof: a further page only
        // adds apps.
        self.provider = page.provider;
        self.next_cursor = page.next_cursor;
    }
}

/// `GET /v1/connect/apps` with what the person typed (trimmed, none when blank), the provider and
/// the cursor, each escaped; a cursor's `+` stays a value, never a space.
pub fn path(q: &str, provider: Option<&str>, cursor: Option<&str>) -> String {
    let escaped = |v: &str| {
        url::form_urlencoded::byte_serialize(v.as_bytes())
            .collect::<String>()
            .replace('+', "%20")
    };
    let mut items = Vec::new();
    let q = q.trim();
    if !q.is_empty() {
        items.push(format!("q={}", escaped(q)));
    }
    if let Some(p) = provider {
        items.push(format!("provider={}", escaped(p)));
    }
    if let Some(c) = cursor {
        items.push(format!("cursor={}", escaped(c)));
    }
    if items.is_empty() {
        "/v1/connect/apps".into()
    } else {
        format!("/v1/connect/apps?{}", items.join("&"))
    }
}

/// What a row says (`ConnectRow`): how it connects, whose it is, where it stands, which tafs use
/// it, tafs cloud's line, and tafs cloud's words for an app to set up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub how: String,
    pub whose: Option<String>,
    pub status: Option<String>,
    pub used_by: Option<String>,
    pub line: Option<String>,
    pub setup: Option<String>,
}

impl Row {
    /// `used_here`: the tafs this computer's read of the connections names, until tafs cloud
    /// sends `used_by` (none read on Linux yet).
    pub fn new(w: &WordBook, app: &App, used_here: &[String]) -> Result<Row, WordsError> {
        let names = app.used_by.as_deref().unwrap_or(used_here);
        Ok(Row {
            how: w.line(if app.takes_key() {
                "connect.how.key"
            } else {
                "connect.how.sign_in"
            })?,
            whose: app.whose.clone(),
            status: if app.connected() {
                Some(w.line("connect.status.connected")?)
            } else if app.needs_reconnect() {
                Some(w.line("connect.sign_in_again")?)
            } else {
                None
            },
            used_by: if app.yours() && !names.is_empty() {
                Some(w.get(
                    "connect.apps.used_by",
                    &[("tafs", &list(w.language(), names))],
                )?)
            } else {
                None
            },
            line: app.line.clone(),
            setup: app
                .needs_setup()
                .then(|| app.setup_words.clone().unwrap_or_default()),
        })
    }

    /// The one line under an app's name in the list, as it's drawn: its person is needed, in tafs cloud's words, which alone stands in
    /// red (`true`); else what an app to set up says; else who uses it; else how it connects.
    pub fn under_name(&self, app: &App) -> (String, bool) {
        if let Some(needs) = &app.page.needs {
            return (needs.clone(), true);
        }
        let line = self
            .setup
            .clone()
            .filter(|s| !s.is_empty())
            .or_else(|| self.used_by.clone())
            .or_else(|| app.yours().then(|| self.status.clone()).flatten())
            .unwrap_or_else(|| self.how.clone());
        (line, false)
    }
}

/// `ConnectRow.split`: the person's own first, then the rest, each in tafs cloud's order. An app
/// under Yours isn't under Discover again in another of its catalog forms.
pub fn split(apps: &[App]) -> (Vec<&App>, Vec<&App>) {
    let yours: Vec<&App> = apps.iter().filter(|a| a.yours()).collect();
    let had: std::collections::BTreeSet<String> = yours.iter().flat_map(|a| keys(a)).collect();
    let discover = apps
        .iter()
        .filter(|a| !a.yours() && keys(a).is_disjoint(&had))
        .collect();
    (yours, discover)
}

/// The iPhone's `ConnectApps.merged`: a further page's apps added to those shown, one row per app
/// ([`App::key`]), in the earlier row's place. A later page can list an app by another route only
/// (planque lists some direct entries on the first page alone), so a connection already made keeps
/// its row: the earlier row stays when it's the person's own and the later one isn't, else the
/// later read takes the place. Either way the row keeps every route both pages listed, so each
/// connection is reachable. Apps new to the list go under it. A tafs cloud before one row per app
/// keys rows by entry, as before.
pub fn merged(shown: Vec<App>, page: Vec<App>) -> Vec<App> {
    let mut rows = shown;
    for app in page {
        let Some(at) = rows.iter().position(|r| r.key() == app.key()) else {
            rows.push(app);
            continue;
        };
        let earlier = rows[at].clone();
        let keep_earlier = earlier.yours() && !app.yours();
        let (mut row, other) = if keep_earlier {
            (earlier, app)
        } else if app.entry == earlier.entry && app.grant == earlier.grant {
            (app.clone(), app)
        } else {
            (app, earlier)
        };
        let mut routes = row.routes_or_own();
        for r in other.routes_or_own() {
            if !routes.iter().any(|x| x.entry == r.entry) {
                routes.push(r);
            }
        }
        row.routes = routes;
        for (grant, words) in other.holders {
            row.holders.entry(grant).or_insert(words);
        }
        row.page.take_in(other.page);
        rows[at] = row;
    }
    rows
}

/// An app's `connections`, read leniently for who keeps each: a connection without its grant, a
/// route that isn't an object, or words that draw nothing are left out, never the app. The first a
/// grant is named with stands.
fn holders_of(v: &Value) -> std::collections::BTreeMap<String, String> {
    let mut by = std::collections::BTreeMap::new();
    for c in v
        .get("connections")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(grant) = c
            .get("grant")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|g| !g.is_empty())
        else {
            continue;
        };
        let words = c
            .get("route")
            .and_then(Value::as_object)
            .and_then(|r| r.get("holder_words"))
            .and_then(Value::as_str)
            .filter(|w| crate::held::has_words(w));
        if let Some(words) = words {
            by.entry(grant.to_string())
                .or_insert_with(|| crate::held::visible(words).trim().to_string());
        }
    }
    by
}

/// Who keeps a connection's sign-in or key, in tafs cloud's words, as the iPad's `holderLine`:
/// none when tafs cloud named nobody for that grant.
pub fn holder<'a>(app: &'a App, grant: &str) -> Option<&'a str> {
    app.holders.get(grant).map(String::as_str)
}

/// `ConnectRow.keys`: the names one app goes by across the catalog's forms: its entry's last part
/// without its version, and its vendor, folded.
pub fn keys(app: &App) -> std::collections::BTreeSet<String> {
    let last = app.entry.rsplit(':').next().unwrap_or(&app.entry);
    // Without a trailing "@<digits>".
    let slug = match last.rfind('@') {
        Some(i) if i + 1 < last.len() && last[i + 1..].chars().all(|c| c.is_ascii_digit()) => {
            &last[..i]
        }
        _ => last,
    };
    [slug, app.vendor.as_str()]
        .iter()
        .map(|n| fold(n))
        .filter(|n| !n.is_empty())
        .collect()
}

fn fold(name: &str) -> String {
    name.to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace() && !".-_".contains(*c))
        .collect()
}

/// `ConnectRow.askCoachFirstMessage`: Ask Coach's first message for an app, in a new
/// conversation, in Coach's box and not sent, so the person sends it or edits it first.
pub fn ask_coach_first_message(w: &WordBook, app: &App) -> Result<String, WordsError> {
    w.get(
        "connect.apps.ask_coach_first_message",
        &[("app", called(app))],
    )
}

/// `ConnectRow.saysWhyThroughCoach`: why apps connect through Coach, said once over Discover
/// where there are apps to connect, the list wasn't opened from a taf, and nothing is searched
/// (the phone shows it only while the search is blank).
pub fn says_why_through_coach(discover: usize, for_taf: bool, query: &str) -> bool {
    discover > 0 && !for_taf && query.trim().is_empty()
}

/// `ConnectRow.saysMakeATaf`: "Make one first" over Discover only, where there are apps to
/// connect, the list wasn't opened from a taf, and no taf can have them.
pub fn says_make_a_taf(discover: usize, for_taf: bool, connectable: usize) -> bool {
    discover > 0 && !for_taf && connectable == 0
}

/// Whom a Connect is for (`ConnectRow.ConnectFor`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectFor {
    /// The taf the list was opened from, by tafs cloud's id.
    Taf(String),
    /// The person picks, in "Which taf is this for?".
    Ask,
    /// No taf needs it: Coach sets one up.
    AskCoach,
    /// No taf can have it: Connect is off, and "Make one first" says why.
    NoTaf,
}

/// `ConnectRow.connectFor`: a connection goes only to a taf the person named, among those that
/// need the app when tafs cloud says (`needed`): the taf the list was opened from, else their
/// pick, asked even when one taf is all there is. With `needed_by`, none, or a taf opened from
/// that doesn't need it, is Ask Coach. Without it, every taf the person manages. Never a guess.
pub fn connect_for(opened_from: Option<&str>, connectable: &[String], needed: bool) -> ConnectFor {
    if !needed {
        if let Some(t) = opened_from {
            return ConnectFor::Taf(t.to_string());
        }
        return if connectable.is_empty() {
            ConnectFor::NoTaf
        } else {
            ConnectFor::Ask
        };
    }
    if let Some(t) = opened_from {
        return if connectable.iter().any(|c| c == t) {
            ConnectFor::Taf(t.to_string())
        } else {
            ConnectFor::AskCoach
        };
    }
    if connectable.is_empty() {
        ConnectFor::AskCoach
    } else {
        ConnectFor::Ask
    }
}

/// A taf an app can be connected for (`connectableTafs`): on tafs cloud, managed by this person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connectable {
    /// tafs cloud's id.
    pub id: String,
    pub name: String,
    /// Its colour in every list, as Home says it.
    pub color: i64,
}

/// `connectableTafs(for:)`: of the tafs an app can be connected for, the ones tafs cloud says need
/// it (`needed_by`), in its order. A tafs cloud that doesn't say leaves every one.
pub fn connectable_for(tafs: &[Connectable], needed: Option<&[UsedBy]>) -> Vec<Connectable> {
    match needed {
        None => tafs.to_vec(),
        Some(needed) => needed
            .iter()
            .filter_map(|n| tafs.iter().find(|t| t.id == n.taf).cloned())
            .collect(),
    }
}

/// The app's name in "Which taf?" and in why it couldn't be connected: tafs cloud's `name`, else
/// its vendor, else its title.
pub fn called(app: &App) -> &str {
    app.name.as_deref().unwrap_or(if app.vendor.is_empty() {
        &app.title
    } else {
        &app.vendor
    })
}

/// `startConnect`: `POST /v1/connect/apps/{entry}` (escaped as `TafsCloud.escaped`: the path's
/// characters but `/`) with the taf's tafs cloud id. planque makes the request for that taf's
/// KIFF agent; nothing is approved or signed by it.
pub fn start_path(entry: &str) -> String {
    format!("/v1/connect/apps/{}", path_escaped(entry))
}

pub fn start_body(taf: &str) -> Vec<u8> {
    serde_json::json!({ "taf": taf }).to_string().into_bytes()
}

/// `addingPercentEncoding(withAllowedCharacters: .urlPathAllowed` without `/`): letters, digits
/// and `-._~!$&'()*+,;=:@` stay; anything else is %XX.
pub fn path_escaped(v: &str) -> String {
    v.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// What starting a connection answers (`TafsCloud.ConnectStart`): the request to approve, and
/// whether it's approved with a key the owner gives. `grant` is planque's id, or its grant as
/// tafs cloud passes it on, read for its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectStart {
    pub grant: String,
    pub needs_key: bool,
}

impl ConnectStart {
    pub fn read(body: &[u8]) -> Option<ConnectStart> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let grant = match v.get("grant")? {
            Value::String(s) => s.clone(),
            g => g.get("id")?.as_str()?.to_string(),
        };
        let needs_key = match v.get("needs_key") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return None,
        };
        Some(ConnectStart { grant, needs_key })
    }
}

/// tafs cloud's code for a taf that doesn't use the app: its words send the person to Coach.
pub const NOT_NEEDED: &str = "not_needed";

#[cfg(test)]
mod tests {
    use super::*;

    fn app(entry: &str, vendor: &str, state: &str) -> App {
        App::read(&serde_json::json!({"entry": entry, "vendor": vendor, "state": state})).unwrap()
    }

    #[test]
    fn one_unreadable_app_fails_the_read_as_on_the_ipad() {
        assert!(ConnectApps::read(br#"{"apps":[{"entry":"a"}],"by_key":true}"#).is_some());
        assert!(ConnectApps::read(br#"{"apps":[{"entry":"a"},{"vendor":"x"}]}"#).is_none());
        assert!(ConnectApps::read(br#"{"apps":[{"entry":"a","state":3}]}"#).is_none());
        assert!(ConnectApps::read(br#"{"removed_tafs":[{"agent":"a","grants":[{"grant":"g","used_by":[{"name":"R"}]}]}]}"#).is_some());
        assert!(ConnectApps::read(
            br#"{"removed_tafs":[{"agent":"a","grants":[{"used_by":[]}]}]}"#
        )
        .is_none());
        // Words are lenient: a blank or odd one reads as none.
        let page = ConnectApps::read(br#"{"apps":[{"entry":"a","name":"  ","line":5}]}"#).unwrap();
        assert_eq!(page.apps[0].name, None);
        assert_eq!(page.apps[0].line, None);
    }

    fn holders(connections: Value) -> App {
        App::read(&serde_json::json!({"entry": "connector:composio:gmail", "app": "gmail", "state": "connected", "connections": connections})).unwrap()
    }

    fn conn(grant: &str, route: Value) -> Value {
        serde_json::json!({"grant": grant, "taf": {"id": "t1", "name": "Rae"}, "route": route, "health": {"status": "connected"}})
    }

    /// 2.8, custody served: each connection says who keeps its sign-in or key in tafs cloud's
    /// words, by grant.
    #[test]
    fn each_connection_says_who_keeps_it_in_tafs_cloud_s_words() {
        let a = holders(serde_json::json!([
            conn(
                "g1",
                serde_json::json!({"entry": "connector:composio:gmail", "holder": "composio", "holder_words": "Composio holds it"})
            ),
            conn(
                "g2",
                serde_json::json!({"entry": "gmail@1", "holder": "tafs", "holder_words": "tafs keeps it encrypted"})
            ),
        ]));
        assert_eq!(holder(&a, "g1"), Some("Composio holds it"));
        assert_eq!(holder(&a, "g2"), Some("tafs keeps it encrypted"));
        assert_eq!(holder(&a, "g3"), None);
    }

    /// Never a guess: no words, words that draw nothing, a holder named without words, a route
    /// of another shape or a connection without its grant say nothing, and the app still reads.
    #[test]
    fn nobody_named_says_nothing() {
        let a = holders(serde_json::json!([
            conn("none", serde_json::json!({"entry": "e", "holder": "composio"})),
            conn("blank", serde_json::json!({"entry": "e", "holder_words": "  "})),
            conn("hidden", serde_json::json!({"entry": "e", "holder_words": "\u{200b}\u{2066}\u{2069}"})),
            conn("number", serde_json::json!({"entry": "e", "holder_words": 7})),
            conn("noroute", serde_json::json!("composio")),
            {"taf": {"id": "t1"}, "route": {"holder_words": "Composio holds it"}},
        ]));
        assert!(a.holders.is_empty());
        assert!(holders(serde_json::json!("x")).holders.is_empty());
        assert!(App::read(&serde_json::json!({"entry": "x"}))
            .unwrap()
            .holders
            .is_empty());
    }

    /// Drawn visible: no direction characters, controls as spaces, trimmed. The first a grant is
    /// named with stands.
    #[test]
    fn the_words_are_drawn_visible_and_the_first_stands() {
        let a = holders(serde_json::json!([
            conn(
                "g1",
                serde_json::json!({"entry": "e", "holder_words": " \u{202e}Composio\nholds it "})
            ),
            conn(
                "g1",
                serde_json::json!({"entry": "e", "holder_words": "Someone else"})
            ),
        ]));
        assert_eq!(holder(&a, "g1"), Some("Composio holds it"));
    }

    /// Across pages, the row keeps every connection's holder both pages named.
    #[test]
    fn a_page_merged_keeps_both_pages_holders() {
        let first = holders(serde_json::json!([conn(
            "g1",
            serde_json::json!({"entry": "connector:composio:gmail", "holder_words": "Composio holds it"})
        )]));
        let mut second = holders(serde_json::json!([conn(
            "g2",
            serde_json::json!({"entry": "gmail@1", "holder_words": "tafs keeps it encrypted"})
        )]));
        second.entry = "gmail@1".into();
        let rows = merged(vec![first], vec![second]);
        assert_eq!(rows.len(), 1);
        assert_eq!(holder(&rows[0], "g1"), Some("Composio holds it"));
        assert_eq!(holder(&rows[0], "g2"), Some("tafs keeps it encrypted"));
    }

    #[test]
    fn used_by_reads_names_or_nothing() {
        let a =
            App::read(&serde_json::json!({"entry":"a","used_by":[{"taf":"t","name":" Refunds "}]}))
                .unwrap();
        assert_eq!(a.used_by, Some(vec!["Refunds".to_string()]));
        // Plain names aren't tafs cloud's form: none sent, as the iPad's decoder reads them.
        let a = App::read(&serde_json::json!({"entry":"a","used_by":["Refunds"]})).unwrap();
        assert_eq!(a.used_by, None);
    }

    #[test]
    fn yours_first_and_never_twice() {
        let apps = vec![
            app("connector:composio:stripe", "Stripe", "connected"),
            app("stripe@3", "Stripe", "available"),
            app("qonto@1", "Qonto", "available"),
            app("x", "Gmail", "needs_reconnect"),
        ];
        let (yours, discover) = split(&apps);
        assert_eq!(
            yours.iter().map(|a| a.entry.as_str()).collect::<Vec<_>>(),
            ["connector:composio:stripe", "x"]
        );
        assert_eq!(
            discover
                .iter()
                .map(|a| a.entry.as_str())
                .collect::<Vec<_>>(),
            ["qonto@1"]
        );
        assert_eq!(
            keys(&app(
                "connector:composio:google-sheets",
                "Google Sheets",
                "available"
            )),
            ["googlesheets".to_string()].into_iter().collect()
        );
    }

    #[test]
    fn more_apps_are_added_once() {
        let mut shown = ConnectApps {
            removed_tafs: vec![RemovedTaf {
                agent: "old".into(),
                ..RemovedTaf::default()
            }],
            apps: vec![app("a", "", "available")],
            by_key: true,
            provider: Some("p".into()),
            next_cursor: Some("c".into()),
            ways: vec![],
            saved_sign_ins: vec![],
            cloud_sites: None,
        };
        shown.add(ConnectApps {
            removed_tafs: vec![],
            apps: vec![app("a", "", "available"), app("b", "", "available")],
            by_key: false,
            provider: Some("p".into()),
            next_cursor: None,
            ways: vec![],
            saved_sign_ins: vec![],
            cloud_sites: None,
        });
        assert_eq!(shown.apps.len(), 2);
        assert!(shown.by_key);
        assert_eq!(shown.next_cursor, None);
        // The removed tafs stay as the first page read them.
        assert_eq!(shown.removed_tafs.len(), 1);
    }

    #[test]
    fn needed_by_and_misplaced_read_leniently() {
        let a = App::read(&serde_json::json!({"entry": "a", "needed_by": [{"taf": "t1", "name": "Refunds"}, {"name": "No id"}], "misplaced": [{"grant": "g", "name": "Bills"}]})).unwrap();
        assert_eq!(
            a.needed_by,
            Some(vec![UsedBy {
                taf: "t1".into(),
                name: "Refunds".into()
            }])
        );
        assert_eq!(a.misplaced[0].grant, "g");
        // A list it can't read is none sent, never half a list.
        let a = App::read(&serde_json::json!({"entry": "a", "needed_by": [{"taf": 1}], "misplaced": [{"taf": "t"}]})).unwrap();
        assert_eq!(a.needed_by, None);
        assert!(a.misplaced.is_empty());
        // An empty list is tafs cloud saying no taf needs it.
        let a = App::read(&serde_json::json!({"entry": "a", "needed_by": []})).unwrap();
        assert_eq!(a.needed_by, Some(vec![]));
    }

    #[test]
    fn the_contracts_read() {
        for name in [
            "connect-apps",
            "connect-apps-removed",
            "connect-apps-next",
            "connect-apps-search",
        ] {
            let file = format!(
                "{}/../../shared/contracts/{name}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let v: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
            let page = ConnectApps::read(v["answer"].to_string().as_bytes()).unwrap();
            assert!(!page.apps.is_empty(), "{name}");
            assert_eq!(page.removed_tafs[0].agent, "old-refunds", "{name}");
        }
    }

    #[test]
    fn whom_a_connect_is_for_never_a_guess() {
        let one = vec!["t1".to_string()];
        let two = vec!["t1".to_string(), "t2".to_string()];
        assert_eq!(
            connect_for(None, &one, false),
            ConnectFor::Ask,
            "one taf is still asked"
        );
        assert_eq!(connect_for(None, &two, false), ConnectFor::Ask);
        assert_eq!(
            connect_for(Some("t2"), &two, false),
            ConnectFor::Taf("t2".into())
        );
        assert_eq!(connect_for(None, &[], false), ConnectFor::NoTaf);
        assert_eq!(connect_for(None, &one, true), ConnectFor::Ask);
        assert_eq!(connect_for(None, &[], true), ConnectFor::AskCoach);
        assert_eq!(
            connect_for(Some("t2"), &two, true),
            ConnectFor::Taf("t2".into())
        );
        assert_eq!(
            connect_for(Some("t9"), &one, true),
            ConnectFor::AskCoach,
            "Stripe under a Gmail taf"
        );
        let tafs = vec![
            Connectable {
                color: 0,
                id: "t1".into(),
                name: "Refunds".into(),
            },
            Connectable {
                color: 0,
                id: "t2".into(),
                name: "Bills".into(),
            },
        ];
        assert_eq!(connectable_for(&tafs, None), tafs);
        let needed = [
            UsedBy {
                taf: "t2".into(),
                name: "".into(),
            },
            UsedBy {
                taf: "t9".into(),
                name: "".into(),
            },
        ];
        assert_eq!(connectable_for(&tafs, Some(&needed)), vec![tafs[1].clone()]);
        assert!(connectable_for(&tafs, Some(&[])).is_empty());
    }

    #[test]
    fn starting_a_connection() {
        assert_eq!(
            start_path("connector:p:gmail"),
            "/v1/connect/apps/connector:p:gmail"
        );
        assert_eq!(start_path("a/b c"), "/v1/connect/apps/a%2Fb%20c");
        assert_eq!(start_body("t1"), br#"{"taf":"t1"}"#);
        assert_eq!(
            ConnectStart::read(br#"{"grant":"g1","needs_key":true}"#),
            Some(ConnectStart {
                grant: "g1".into(),
                needs_key: true
            })
        );
        assert_eq!(
            ConnectStart::read(br#"{"grant":{"id":"g2","status":"pending"}}"#),
            Some(ConnectStart {
                grant: "g2".into(),
                needs_key: false
            })
        );
        assert_eq!(ConnectStart::read(br#"{"grant":5}"#), None);
        assert_eq!(
            ConnectStart::read(br#"{"grant":"g","needs_key":"yes"}"#),
            None
        );
        // Starting signs nothing: KIFF never takes it, and it's tafs cloud's, as the session.
        assert!(!crate::signed::signed("POST", &start_path("x")));
        let a = App::read(
            &serde_json::json!({"entry": "a", "vendor": "Stripe", "title": "Stripe payments"}),
        )
        .unwrap();
        assert_eq!(called(&a), "Stripe");
        let a = App::read(&serde_json::json!({"entry": "a", "title": "Stripe payments"})).unwrap();
        assert_eq!(called(&a), "Stripe payments");
    }

    #[test]
    fn paths() {
        assert_eq!(path("  ", None, None), "/v1/connect/apps");
        assert_eq!(
            path(" google sheets ", Some("composio"), Some("a+b/c")),
            "/v1/connect/apps?q=google%20sheets&provider=composio&cursor=a%2Bb%2Fc"
        );
    }

    #[test]
    fn make_a_taf_first() {
        assert!(says_make_a_taf(4, false, 0));
        assert!(!says_make_a_taf(0, false, 0));
        assert!(!says_make_a_taf(4, true, 0));
        assert!(!says_make_a_taf(4, false, 1));
    }

    #[test]
    fn ask_coach_writes_its_first_message_for_the_app_and_says_why_through_coach() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let stripe = app("stripe", "Stripe", "available");
        assert_eq!(
            ask_coach_first_message(&w, &stripe).unwrap(),
            "Help me connect Stripe for a taf."
        );
        assert!(w
            .get("connect.apps.why_through_coach", &[])
            .is_ok_and(|l| !l.is_empty()));
        assert!(says_why_through_coach(4, false, ""));
        assert!(says_why_through_coach(4, false, "  "));
        assert!(!says_why_through_coach(4, false, "slack"));
        assert!(!says_why_through_coach(0, false, ""));
        assert!(!says_why_through_coach(4, true, ""));
    }
}

/// One row per app (kiff/tafs `docs/api.md`, "One row per app"), as the iPhone's and Android's
/// tests: tafs cloud merges an app's routes into one row; this computer keeps one row per app
/// across pages, lists a connection made through any route under it, and reads the ways'
/// `available` and `paired` as sent.
#[cfg(test)]
mod one_row_tests {
    use super::*;
    use crate::browser_ways::{ways, Way};
    use crate::connections::{connections_of, opens_connections, Grant};
    use serde_json::json;

    fn contract() -> ConnectApps {
        let v: Value = serde_json::from_slice(
            &std::fs::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../shared/contracts/connect-apps.json"
            ))
            .unwrap(),
        )
        .unwrap();
        ConnectApps::read(v["answer"].to_string().as_bytes()).unwrap()
    }

    fn app(v: Value) -> App {
        App::read(&v).unwrap()
    }

    fn grant(id: &str, entry: &str, status: &str) -> Grant {
        let body = json!({"grants": [{
            "id": id, "status": status, "text": "", "digest": "d", "entry": entry,
            "request": {"server": "https://mcp.example.com", "agent": "refunds-1", "tools": []},
            "events": []
        }]});
        Grant::read_all(body.to_string().as_bytes())
            .unwrap()
            .remove(0)
    }

    fn way(v: Value) -> Way {
        let mut w = ways(&json!({ "ways": [v] }));
        assert_eq!(w.len(), 1);
        w.remove(0)
    }

    fn ids(gs: Vec<&Grant>) -> Vec<&str> {
        gs.into_iter().map(|g| g.id.as_str()).collect()
    }

    #[test]
    fn the_contracts_rows_are_one_each_with_the_chosen_route_first() {
        let apps = contract().apps;
        assert!(!apps.is_empty());
        let keys: std::collections::BTreeSet<&str> = apps.iter().map(App::key).collect();
        assert_eq!(keys.len(), apps.len());
        for a in &apps {
            assert_eq!(a.app.as_deref(), Some(a.key()));
            assert_eq!(a.route.as_deref(), Some(a.entry.as_str()));
            assert_eq!(a.routes[0].entry, a.entry);
        }
        // Gmail: the managed sign-in chosen (its connection to sign in again), our own registered
        // app beside it.
        let gmail = apps.iter().find(|a| a.key() == "gmail").unwrap();
        assert_eq!(gmail.entries(), ["connector:p:gmail", "gmail@1"]);
        assert_eq!(gmail.grants(), ["g-gmail"]);
        assert_eq!(
            gmail
                .routes
                .iter()
                .map(|r| r.kind.as_str())
                .collect::<Vec<_>>(),
            ["managed", "own"]
        );
    }

    #[test]
    fn the_contracts_ways_say_the_cloud_is_offered_and_nothing_of_an_unread_pairing() {
        let ways = contract().ways;
        let cloud = ways.iter().find(|w| w.way == "cloud").unwrap();
        let chrome = ways.iter().find(|w| w.way == "chrome").unwrap();
        assert_eq!(cloud.available, Some(true));
        assert_eq!(cloud.not_offered(), None);
        // The contract's read had no grants proof, so tafs cloud leaves `paired` out: no pairing
        // is offered on a guess.
        assert_eq!(chrome.paired, None);
        assert!(!chrome.unpaired_chrome());
    }

    #[test]
    fn an_unpaired_chrome_leads_to_pairing_one_and_nothing_else_does() {
        let words = json!({"title": "Chrome extension", "line": "In your Chrome."});
        assert!(way(json!({"way": "chrome", "paired": false, "words": words})).unpaired_chrome());
        // Paired, unsaid (a tafs cloud before it), or not a boolean: no pairing.
        assert!(!way(json!({"way": "chrome", "paired": true, "words": words})).unpaired_chrome());
        assert!(!way(json!({"way": "chrome", "words": words})).unpaired_chrome());
        assert!(
            !way(json!({"way": "chrome", "paired": "false", "words": words})).unpaired_chrome()
        );
        // `paired` on the cloud way means nothing.
        let cloud = json!({"title": "Cloud browser", "line": "Works while your computer is off."});
        assert!(!way(json!({"way": "cloud", "paired": false, "words": cloud})).unpaired_chrome());
    }

    #[test]
    fn a_cloud_not_offered_says_tafs_clouds_reason_and_nothing_else_does() {
        let words = json!({"title": "Cloud browser", "line": "Works while your computer is off.", "reason": "Not offered on this account yet"});
        assert_eq!(
            way(json!({"way": "cloud", "available": false, "words": words})).not_offered(),
            Some("Not offered on this account yet")
        );
        // Offered, or unsaid: nothing in Connect's place.
        assert_eq!(
            way(json!({"way": "cloud", "available": true, "words": words})).not_offered(),
            None
        );
        assert_eq!(
            way(json!({"way": "cloud", "words": words})).not_offered(),
            None
        );
        // No reason worth drawing: nothing.
        let blank = json!({"title": "Cloud browser", "line": "Works while your computer is off.", "reason": "  "});
        assert_eq!(
            way(json!({"way": "cloud", "available": false, "words": blank})).not_offered(),
            None
        );
        // Only the cloud way has `available`.
        let chrome = json!({"title": "Chrome extension", "line": "In your Chrome.", "reason": "Not offered"});
        assert_eq!(
            way(json!({"way": "chrome", "available": false, "words": chrome})).not_offered(),
            None
        );
    }

    #[test]
    fn a_later_pages_row_for_an_app_takes_the_earlier_ones_place() {
        let shown = vec![
            app(json!({"entry": "notion@1", "app": "notion"})),
            app(json!({"entry": "gmail@1", "app": "gmail"})),
            app(json!({"entry": "qonto@2", "app": "qonto"})),
        ];
        let page = vec![
            app(json!({"entry": "connector:p:gmail", "app": "gmail", "state": "connected"})),
            app(json!({"entry": "connector:p:slack", "app": "slack"})),
            app(json!({"entry": "connector:p:slack", "app": "slack"})),
        ];
        let rows = merged(shown, page);
        assert_eq!(
            rows.iter().map(App::key).collect::<Vec<_>>(),
            ["notion", "gmail", "qonto", "slack"]
        );
        assert_eq!(rows[1].entry, "connector:p:gmail");
        assert!(rows[1].connected());
    }

    /// As the iPhone's: a direct connection the account holds keeps its row when a later page
    /// brings the app by its managed route alone, not connected; a later read that is the person's
    /// own takes the place. The row keeps both routes.
    #[test]
    fn the_persons_own_row_stays_and_keeps_both_pages_routes() {
        let direct = app(
            json!({"entry": "stripe", "app": "stripe", "state": "connected", "grant": "g_direct",
            "routes": [{"entry": "stripe", "kind": "own", "state": "connected", "grant": "g_direct"}]}),
        );
        let managed_later = app(
            json!({"entry": "connector:composio:stripe", "app": "stripe", "state": "connected", "grant": "g_managed",
            "routes": [{"entry": "connector:composio:stripe", "kind": "managed", "state": "connected", "grant": "g_managed"}]}),
        );
        let offered = app(
            json!({"entry": "connector:composio:stripe", "app": "stripe",
            "routes": [{"entry": "connector:composio:stripe", "kind": "managed"}]}),
        );

        let taken = merged(vec![direct.clone()], vec![managed_later]);
        assert_eq!(taken.len(), 1);
        assert_eq!(taken[0].entry, "connector:composio:stripe");
        assert_eq!(taken[0].entries(), ["connector:composio:stripe", "stripe"]);
        assert_eq!(taken[0].grants(), ["g_managed", "g_direct"]);

        let kept = merged(vec![direct], vec![offered]);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].entry, "stripe");
        assert!(kept[0].connected());
        assert_eq!(kept[0].entries(), ["stripe", "connector:composio:stripe"]);
        // Its connection through either route is still listed under the one row.
        let g = [grant("g1", "connector:composio:stripe", "connected")];
        assert_eq!(ids(connections_of(&kept[0], &g)), ["g1"]);
    }

    /// Rows sent without routes (a tafs cloud before them) still merge by key, each keeping the
    /// other's entry as a route.
    #[test]
    fn rows_without_routes_merge_into_one_with_each_as_a_route() {
        let rows = merged(
            vec![app(
                json!({"entry": "gmail@1", "app": "gmail", "state": "connected", "grant": "g1"}),
            )],
            vec![app(json!({"entry": "connector:p:gmail", "app": "gmail"}))],
        );
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].entry, "gmail@1");
        assert_eq!(
            rows[0]
                .routes
                .iter()
                .map(|r| (r.entry.as_str(), r.grant.as_deref()))
                .collect::<Vec<_>>(),
            [("gmail@1", Some("g1")), ("connector:p:gmail", None)]
        );
    }

    #[test]
    fn rows_from_a_tafs_cloud_before_one_row_are_kept_by_entry() {
        let rows = merged(
            vec![app(json!({"entry": "connector:p:gmail"}))],
            vec![
                app(json!({"entry": "connector:p:gmail"})),
                app(json!({"entry": "gmail@1"})),
            ],
        );
        assert_eq!(
            rows.iter().map(|a| a.entry.as_str()).collect::<Vec<_>>(),
            ["connector:p:gmail", "gmail@1"]
        );
    }

    #[test]
    fn a_connection_made_through_the_route_not_chosen_is_listed_under_the_row() {
        let row = app(
            json!({"entry": "connector:p:gmail", "app": "gmail", "state": "needs_reconnect", "routes": [
                {"entry": "connector:p:gmail", "kind": "managed", "grant": "g-managed"},
                {"entry": "gmail@1", "kind": "own", "grant": "g-own"},
                {"kind": "own"}
            ]}),
        );
        assert_eq!(row.routes.len(), 2);
        let gs = [
            grant("g-managed", "connector:p:gmail", "connected"),
            grant("g-own", "gmail@1", "connected"),
            grant("g-old", "gmail@1", "disconnected"),
            grant("g-other", "slack@1", "connected"),
        ];
        assert_eq!(ids(connections_of(&row, &gs)), ["g-managed", "g-own"]);
        // By the other route's entry alone: a connection tafs cloud names no grant for.
        let new = [
            grant("g-new", "gmail@1", "connected"),
            grant("g-other", "slack@1", "connected"),
        ];
        assert_eq!(ids(connections_of(&row, &new)), ["g-new"]);
        // By its grant alone too: planque may name another entry for it.
        assert_eq!(
            ids(connections_of(&row, &[grant("g-own", "x", "connected")])),
            ["g-own"]
        );
        assert!(opens_connections(
            &row,
            &[grant("g-own", "gmail@1", "listed")]
        ));
    }

    #[test]
    fn a_route_and_the_rows_key_read_leniently() {
        let a = app(
            json!({"entry": "gmail@1", "app": 5, "route": ["x"], "routes": [
                {"entry": "gmail@1", "kind": "own", "state": "connected", "grant": "g1"},
                {"entry": "connector:p:gmail", "kind": 3, "state": null, "grant": ""}
            ]}),
        );
        assert_eq!(
            (a.app.as_deref(), a.route.as_deref(), a.key()),
            (None, None, "gmail@1")
        );
        assert_eq!(
            a.routes,
            [
                Route {
                    entry: "gmail@1".into(),
                    kind: "own".into(),
                    state: "connected".into(),
                    grant: Some("g1".into()),
                    ..Route::default()
                },
                Route {
                    entry: "connector:p:gmail".into(),
                    kind: String::new(),
                    state: "available".into(),
                    ..Route::default()
                },
            ]
        );
        assert!(app(json!({"entry": "a", "routes": "none"}))
            .routes
            .is_empty());
    }

    /// Attack: an app that signed a taf out says only who uses it, and its person looks for the fault among those that work.
    #[test]
    fn a_row_says_first_who_needs_its_person() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let line = |more: Value| {
            let mut v = json!({"entry": "gmail", "vendor": "gmail", "title": "Gmail", "how": "oauth", "state": "connected",
                "connected": true, "used_by": [{"taf": "t1", "name": "Rae"}]});
            v.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            let a = App::read(&v).unwrap();
            Row::new(&w, &a, &[]).unwrap().under_name(&a)
        };
        assert_eq!(line(json!({})), ("Used by Rae".into(), false));
        assert_eq!(
            line(json!({"needs": {"n": 2, "words": "2 tafs need you to sign in"}})),
            ("2 tafs need you to sign in".into(), true)
        );
        let how = w.line("connect.how.sign_in").unwrap();
        assert_eq!(
            line(json!({"state": "available", "connected": false, "used_by": []})),
            (how, false)
        );
        assert_eq!(
            line(
                json!({"state": "needs_setup", "connected": false, "used_by": [], "words": "Ask tafs to enable it."})
            ),
            ("Ask tafs to enable it.".into(), false)
        );
    }

    /// Attack: a way that can't be connected here is offered, a key is taken for a sign-in, or somebody is named as its keeper on a guess.
    #[test]
    fn an_apps_ways_are_those_that_can_be_connected() {
        let ways = App::read(&serde_json::json!({"entry": "c:github", "how": "oauth", "routes": [
            {"entry": "c:github", "kind": "managed", "how": "oauth", "state": "available", "holder_words": "Composio holds it"},
            {"entry": "github@1", "kind": "own", "how": "oauth", "state": "needs_setup"},
            {"entry": "github-key@1", "kind": "own", "how": "key", "state": "available"}
        ]}))
        .unwrap()
        .ways();
        let read: Vec<_> = ways
            .iter()
            .map(|r| (r.entry.as_str(), r.takes_key(), r.holder_words.as_deref()))
            .collect();
        assert_eq!(
            read,
            [
                ("c:github", false, Some("Composio holds it")),
                ("github-key@1", true, None)
            ]
        );
        // From a tafs cloud that lists no routes: the row's own.
        let own = App::read(&serde_json::json!({"entry": "k@1", "how": "key"}))
            .unwrap()
            .ways();
        assert_eq!(
            (own.len(), own[0].entry.as_str(), own[0].takes_key()),
            (1, "k@1", true)
        );
    }
}
