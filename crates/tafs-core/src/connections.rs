//! An app's connections, as Connect apps shows them (`AppConnectionsView`, `ConnectionDetailView`):
//! planque's grants (`PlanqueClient.Grant`), read as strictly as the iPad's decoder, grouped by the
//! taf each was set up for, with the words for removing access, clearing a removed taf's
//! connections and fixing one.
//!
//! This computer reads no grant from planque: the iPad reads them only once it is set up with
//! planque (`planqueReady`: enrolled, a signed act), which a computer that only views never is. So
//! signed in with KIFF an app's connections say so (`readsConnections` is false), and only the
//! sample's screenshot draws connections, from the iPad's own sample (`Samples/grants.json`).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use crate::coach::{array, array_if, bool_if, field, object, strings, text, text_if, Read};
use crate::connect::{App, RemovedGrant, RemovedTaf};
use crate::words::{list, WordBook, WordsError};

/// One tool a connection asks for (`Grant.Request.Tool`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tool {
    pub tool: String,
    pub name: Option<String>,
    pub title: Option<String>,
    pub read_only: Option<bool>,
    /// Setup's own read, never the taf's.
    pub setup_reads: Option<bool>,
}

impl Tool {
    fn read(v: &Value) -> Read<Tool> {
        let o = object(v)?;
        Ok(Tool {
            tool: text(o, "tool")?,
            name: text_if(o, "name")?,
            title: text_if(o, "title")?,
            read_only: bool_if(o, "read_only")?,
            setup_reads: bool_if(o, "setup_reads")?,
        })
    }

    /// One of the taf's own tools, not Setup's read.
    pub fn tafs(&self) -> bool {
        self.setup_reads != Some(true)
    }

    /// Its name in KIFF: the Card's action.
    pub fn action(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.tool)
    }
}

/// A managed provider's connection (`Grant.Request.Connector`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Connector {
    pub provider: Option<String>,
    pub toolkit: Option<String>,
}

/// What the connection asks for (`Grant.Request`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub server: String,
    pub agent: String,
    pub tools: Vec<Tool>,
    pub connector: Option<Connector>,
    /// `api_key` for a vendor reached with a key the owner gives.
    pub kind: Option<String>,
    /// The browser the connection drives (`request.browser`), as the Mac reads its driver.
    pub browser: Browser,
}

/// A connection's browser (`request.browser.driver`): none, planque's hosted one, the owner's own
/// Chrome (`extension`), whose approve carries the phone's signature over its sites, or one sent
/// that doesn't read, which nothing here takes for either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Browser {
    #[default]
    None,
    Hosted,
    OwnChrome,
    Unread,
}

impl Browser {
    fn read(v: Option<&Value>) -> Browser {
        let Some(v) = v else { return Browser::None };
        let Some(o) = v.as_object() else {
            return Browser::Unread;
        };
        match field(o, "driver") {
            None => Browser::Hosted,
            Some(Value::String(d)) if d == "extension" => Browser::OwnChrome,
            Some(_) => Browser::Unread,
        }
    }
}

impl Request {
    fn read(v: &Value) -> Read<Request> {
        let o = object(v)?;
        let connector = match field(o, "connector") {
            None => None,
            Some(c) => {
                let c = object(c)?;
                Some(Connector {
                    provider: text_if(c, "provider")?,
                    toolkit: text_if(c, "toolkit")?,
                })
            }
        };
        Ok(Request {
            server: text(o, "server")?,
            agent: text(o, "agent")?,
            tools: array(o, "tools", Tool::read)?,
            connector,
            kind: text_if(o, "kind")?,
            browser: Browser::read(field(o, "browser")),
        })
    }
}

/// A connection's health for people (`Grant.Health`), read leniently: anything but its fields'
/// own kinds reads as empty.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Health {
    pub state: String,
    pub ok: bool,
    pub words: String,
}

impl Health {
    fn read(v: &Value) -> Health {
        Health {
            state: v
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .into(),
            ok: v.get("ok").and_then(Value::as_bool).unwrap_or(false),
            words: v
                .get("words")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .into(),
        }
    }
}

/// One thing the owner can do with a connection now, as planque offers it (`Grant.Action`), read
/// leniently: `sign_in_again` (`approve` or `key`), `remove` (`delete`, with what stops),
/// `remove_unfinished` (`delete`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Action {
    pub id: String,
    pub words: String,
    pub how: String,
    pub stops: Option<String>,
}

pub const SIGN_IN_AGAIN: &str = "sign_in_again";
pub const REMOVE: &str = "remove";
pub const REMOVE_UNFINISHED: &str = "remove_unfinished";

impl Action {
    fn read(v: &Value) -> Action {
        let t = |k: &str| -> String {
            v.get(k)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string()
        };
        let stops = t("stops");
        Action {
            id: t("id"),
            words: t("words"),
            how: t("how"),
            stops: (!stops.is_empty()).then_some(stops),
        }
    }

    /// One this app knows how to take, with its words: anything else isn't drawn.
    pub fn known(&self) -> bool {
        if self.words.is_empty() {
            return false;
        }
        match self.id.as_str() {
            SIGN_IN_AGAIN => self.how == "approve" || self.how == "key",
            REMOVE | REMOVE_UNFINISHED => self.how == "delete",
            _ => false,
        }
    }

    pub fn removes(&self) -> bool {
        self.id == REMOVE || self.id == REMOVE_UNFINISHED
    }
}

/// When planque changed it, in the owner's words (`Grant.Event`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub at: String,
    pub what: String,
}

/// A connection at planque (`PlanqueClient.Grant`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    pub id: String,
    /// pending, approved, signed_in, listed, connected, failed, disconnected or needs_reconnect.
    pub status: String,
    pub status_words: Option<String>,
    /// What the owner reads before approving.
    pub text: String,
    pub terms: Option<Vec<String>>,
    pub digest: String,
    pub request: Request,
    pub account: Option<String>,
    pub title: Option<String>,
    /// The tafs that use it, by their names (planque's rows).
    pub used_by: Option<Vec<String>>,
    /// The files it may act on, when the owner picked them (`picked`: Google Sheets with only the
    /// sheets chosen in Google's picker). Read only here: choosing other files is a signed
    /// `picking`/`picked` pair the phone approves, so this computer offers no button.
    pub picked: Option<Vec<Picked>>,
    pub health: Option<Health>,
    pub actions: Option<Vec<Action>>,
    pub tools: Option<Vec<String>>,
    pub reason: Option<String>,
    pub events: Vec<Event>,
    pub signed_in: Option<bool>,
    pub held_until: Option<String>,
    pub vendor_name: Option<String>,
    pub entry: Option<String>,
    pub provider: Option<String>,
    pub agent_name: Option<String>,
    /// Whether `digest` is the hash of what it covers as planque sent it (`digestCovers`): set
    /// only by planque's read (`read_all`), never from a sample.
    pub digest_matches: bool,
    /// The digest of the request alone, as this computer rebuilt it. `digest` covers its words in this reader's language too
    /// (`digest_v` 2), so another device's differs; a draft names a connection by this one, the same in every language.
    pub request_digest: Option<String>,
    /// The connection's `kiff.profile.v1` in its request, as planque sent it: KIFF's words are
    /// read for it.
    pub profile: Option<Value>,
    /// Setup's reads asked again on this connection (planque's re-ask): waiting for the owner's
    /// approve, which re-issues Setup's read Card.
    pub setup_reads_ask: Option<SetupReadsAsk>,
    /// planque says that signing in here gives nothing by itself, so the person's own tap opens it (`crate::sign_in_tap`).
    /// Anything but its own `true` is no.
    pub sign_in_tap: bool,
    /// How planque signs it in again (`reconnect`): "fresh" where only a new sign-in brings it back, which moves the
    /// connections that shared its old one (`fresh_moves`). None where planque doesn't say.
    pub reconnect: Option<String>,
    /// What a new sign-in brings back, as planque gives it on the grant read alone, to the person's own read only
    /// (`fresh_moves`): none on the list, or where it doesn't read.
    pub fresh_moves: Option<Vec<crate::fresh_moves::FreshMove>>,
    /// Whether `fresh_moves` is planque's list whole: an entry with no id leaves it not whole, and nothing is asked over it.
    pub fresh_moves_whole: bool,
    /// The account a held fresh sign-in landed on, for its person's yes over it (`fresh_landed`, read alone by their own
    /// session): none where planque holds none, or where what the yes would bind doesn't read.
    pub fresh_landed: Option<crate::fresh_landed::Landed>,
}

/// A file a connection reaches when only picked ones (`picked[]`), as the Mac's `Grant.Picked`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picked {
    pub id: String,
    /// The file's title as sent, direction marks taken out and control characters made spaces,
    /// trimmed; its id when no title is left (the iPhone's `shownTitle`).
    pub title: String,
}

/// Text as it's shown: direction marks taken out, each control character a space (the Mac's
/// `CallNames.visible`).
fn visible(s: &str) -> String {
    s.chars()
        .filter(|c| !crate::files::is_direction(*c))
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

impl Picked {
    /// planque's `picked`, read leniently: a list of another shape is none, a file that doesn't
    /// read (no id, or an id that isn't text) is left out, never the grant, and a title that
    /// isn't text is no title.
    fn read_all(v: Option<&Value>) -> Option<Vec<Picked>> {
        let files = v?.as_array()?;
        Some(
            files
                .iter()
                .filter_map(|f| {
                    let o = f.as_object()?;
                    let id = o.get("id")?.as_str()?.trim();
                    if id.is_empty() {
                        return None;
                    }
                    // A title that isn't text is no title: the file is still one the
                    // connection reaches, so it's shown by its id, as the iPhone and Android.
                    let title = o
                        .get("title")
                        .and_then(Value::as_str)
                        .map(|t| visible(t).trim().to_string())
                        .unwrap_or_default();
                    Some(Picked {
                        id: id.to_string(),
                        title: if title.is_empty() {
                            visible(id).trim().to_string()
                        } else {
                            title
                        },
                    })
                })
                .collect(),
        )
    }
}

/// planque's `setup_reads_ask` on a grant: every Setup read on it, in KIFF's names, sorted, and the
/// digest the approve signs. Read leniently: any other shape, no tools or no digest is none, and
/// never fails the grant's read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupReadsAsk {
    pub tools: Vec<String>,
    pub digest: String,
}

impl SetupReadsAsk {
    fn read(v: Option<&Value>) -> Option<SetupReadsAsk> {
        let o = v?.as_object()?;
        let digest = o.get("digest")?.as_str().filter(|d| !d.trim().is_empty())?;
        let tools: Vec<String> = o
            .get("tools")?
            .as_array()?
            .iter()
            .map(|t| {
                t.as_str()
                    .filter(|t| !t.trim().is_empty())
                    .map(str::to_string)
            })
            .collect::<Option<_>>()?;
        if tools.is_empty() {
            return None;
        }
        Some(SetupReadsAsk {
            tools,
            digest: digest.to_string(),
        })
    }
}

/// `.whitespaces` (no newlines), as `trimmingCharacters(in: .whitespaces)`.
fn trim_spaces(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() && c != '\n' && c != '\r')
}

impl Grant {
    fn read(v: &Value) -> Read<Grant> {
        let o: &Map<String, Value> = object(v)?;
        let health = field(o, "health").map(Health::read);
        let fresh = crate::fresh_moves::read(field(o, "fresh_moves"));
        let actions = match field(o, "actions") {
            None => None,
            Some(Value::Array(a)) => Some(a.iter().map(Action::read).collect()),
            Some(_) => return Err(()),
        };
        Ok(Grant {
            id: text(o, "id")?,
            status: text(o, "status")?,
            status_words: text_if(o, "status_words")?,
            text: text(o, "text")?,
            terms: array_if(o, "terms", strings)?,
            digest: text(o, "digest")?,
            request: Request::read(field(o, "request").ok_or(())?)?,
            account: text_if(o, "account")?,
            title: text_if(o, "title")?,
            used_by: array_if(o, "used_by", strings)?,
            picked: Picked::read_all(field(o, "picked")),
            health,
            actions,
            tools: array_if(o, "tools", strings)?,
            reason: text_if(o, "reason")?,
            events: array(o, "events", |e| {
                let e = object(e)?;
                Ok(Event {
                    at: text(e, "at")?,
                    what: text(e, "what")?,
                })
            })?,
            signed_in: bool_if(o, "signed_in")?,
            held_until: text_if(o, "held_until")?,
            vendor_name: text_if(o, "vendor")?,
            entry: text_if(o, "entry")?,
            provider: text_if(o, "provider")?,
            agent_name: text_if(o, "agent_name")?,
            digest_matches: false,
            request_digest: None,
            profile: None,
            setup_reads_ask: SetupReadsAsk::read(field(o, "setup_reads_ask")),
            sign_in_tap: field(o, "sign_in_tap") == Some(&Value::Bool(true)),
            reconnect: field(o, "reconnect")
                .and_then(Value::as_str)
                .map(str::to_owned),
            fresh_moves: fresh.as_ref().map(|(m, _)| m.clone()),
            fresh_moves_whole: fresh.is_none_or(|(_, whole)| whole),
            fresh_landed: crate::fresh_landed::read(field(o, "fresh_landed")),
        })
    }

    /// planque's `{"grants": [...]}`: none when one grant can't be read, as on the iPad. Each
    /// grant's digest is checked against what it covers, from planque's own entry at its own
    /// position, never looked up by id: an id that repeats pairs nothing, so no grant matches.
    pub fn read_all(body: &[u8]) -> Option<Vec<Grant>> {
        let v: Value = serde_json::from_slice(body).ok()?;
        let mut grants = array(object(&v).ok()?, "grants", Grant::read).ok()?;
        let raws = v.get("grants")?.as_array()?;
        let ids: BTreeSet<&str> = grants.iter().map(|g| g.id.as_str()).collect();
        let paired = raws.len() == grants.len() && ids.len() == grants.len();
        for (g, raw) in grants.iter_mut().zip(raws) {
            if !paired || raw.get("id").and_then(Value::as_str) != Some(g.id.as_str()) {
                continue;
            }
            g.profile = raw.get("request").and_then(|r| r.get("profile")).cloned();
            g.request_digest = raw.get("request").and_then(|r| crate::jcs::digest(r).ok());
            g.digest_matches = digest_covers(raw)
                .and_then(|c| crate::jcs::digest(&c).ok())
                .is_some_and(|d| d == g.digest);
        }
        Some(grants)
    }

    /// One grant read alone (`planque::Safe::Grant`), its entry as sent: read as a list of one by the list's own key, so its
    /// digest is checked by the very rule the list's entries are. None where it doesn't read, or isn't the grant `id`.
    pub fn read_one(body: &[u8], id: &str) -> Option<Grant> {
        let entry: Value = serde_json::from_slice(body).ok()?;
        let wrapped = serde_json::to_vec(&serde_json::json!({ "grants": [entry] })).ok()?;
        Grant::read_all(&wrapped)?
            .into_iter()
            .next()
            .filter(|g| g.id == id)
    }

    /// Whether planque marks it to be signed in again as a new sign-in.
    pub fn reconnects_fresh(&self) -> bool {
        self.reconnect.as_deref() == Some("fresh")
    }

    /// A list of grants as the iPad's sample keeps them (`SampleScreens.grants`).
    pub fn read_list(body: &[u8]) -> Option<Vec<Grant>> {
        let v: Value = serde_json::from_slice(body).ok()?;
        v.as_array()?
            .iter()
            .map(Grant::read)
            .collect::<Read<_>>()
            .ok()
    }

    /// The vendor's name as planque gives it, else its server.
    pub fn vendor(&self) -> &str {
        self.vendor_name.as_deref().unwrap_or(&self.request.server)
    }

    /// planque draws this connection's row (its health and actions): it opens its detail.
    pub fn row_from_planque(&self) -> bool {
        self.health.as_ref().is_some_and(|h| !h.words.is_empty()) && self.actions.is_some()
    }

    /// What its row is called: planque's `title`, else the account it names (never a managed
    /// provider's id), else none (the row then says the app).
    pub fn name(&self) -> Option<String> {
        if let Some(t) = self
            .title
            .as_deref()
            .map(trim_spaces)
            .filter(|t| !t.is_empty())
        {
            return Some(t.to_string());
        }
        if self.request.connector.is_none() {
            if let Some(a) = self
                .account
                .as_deref()
                .map(trim_spaces)
                .filter(|a| !a.is_empty())
            {
                return Some(a.to_string());
            }
        }
        None
    }

    pub fn connected(&self) -> bool {
        self.status == "connected"
    }
    /// Signed in, with the vendor's tools listed for Setup to choose from: a sign-in the
    /// person declined to finish is one.
    pub fn listed(&self) -> bool {
        self.status == "listed"
    }
    pub fn needs_reconnect(&self) -> bool {
        self.status == "needs_reconnect"
    }
    pub fn takes_key(&self) -> bool {
        self.request.kind.as_deref() == Some("api_key")
    }
    /// A managed provider's connection, connected: removed and connected again, never signed in
    /// again in place.
    pub fn signs_in_through_provider(&self) -> bool {
        self.request.connector.is_some() && self.connected() && !self.takes_key()
    }
    /// Approved, waiting on a sign-in at the vendor that hasn't come back.
    pub fn waiting_sign_in(&self) -> bool {
        self.status == "approved" && self.signed_in != Some(true)
    }
    /// A sign-in planque holds that no taf uses yet.
    /// A Slack bot connection (`slackBot`): planque's catalog entry, else a connector's
    /// `slackbot` toolkit.
    pub fn slack_bot(&self) -> bool {
        self.entry.as_deref() == Some("connector:composio:slackbot")
            || (self.entry.is_none()
                && self
                    .request
                    .connector
                    .as_ref()
                    .and_then(|c| c.toolkit.as_deref())
                    == Some("slackbot"))
    }

    pub fn holds_sign_in(&self) -> bool {
        self.listed() || (self.status == "pending" && self.signed_in == Some(true))
    }
    /// A request waiting for its owner's approve: one nobody answered yet, or one on an app they've signed in to already,
    /// whose chosen tools are what's left to approve, with no second sign-in (planque's `signed_in` on a pending grant). With
    /// no tools chosen there's nothing to approve yet, and planque refuses it.
    pub fn awaits_approve(&self) -> bool {
        self.pending_request()
            || (self.status == "pending"
                && self.signed_in == Some(true)
                && !self.request.tools.is_empty())
    }
    /// A request nobody answered yet, holding no sign-in: cancelled, not removed.
    pub fn pending_request(&self) -> bool {
        self.status == "pending" && !self.holds_sign_in()
    }
    /// Ended with Cancel, not Remove access.
    pub fn cancellable(&self) -> bool {
        self.waiting_sign_in() || self.pending_request()
    }
    /// The actions planque offers that this app knows.
    pub fn known_actions(&self) -> Vec<&Action> {
        self.actions
            .iter()
            .flatten()
            .filter(|a| a.known())
            .collect()
    }
}

/// `AppModel.connections(of:)`: the account's live connections to an app: by the entry planque
/// names for each, or the grant tafs cloud named for it, never one disconnected or failed. Every
/// route of the app's one row counts (its `routes`), so a connection made through the route not
/// chosen is listed, and can be ended.
pub fn connections_of<'a>(app: &App, grants: &'a [Grant]) -> Vec<&'a Grant> {
    let entries = app.entries();
    let ids = app.grants();
    grants
        .iter()
        .filter(|g| {
            (g.entry.as_deref().is_some_and(|e| entries.contains(&e))
                || ids.contains(&g.id.as_str()))
                && !["disconnected", "failed"].contains(&g.status.as_str())
        })
        .collect()
}

/// `AppModel.opensConnections`: a connected app always opens its detail; so does one this device
/// holds a connection to that isn't connected (a declined sign-in, `listed`), so its Disconnect
/// is in reach.
pub fn opens_connections(app: &App, grants: &[Grant]) -> bool {
    app.connected() || !connections_of(app, grants).is_empty()
}

/// The connections of one taf (`AppModel.ConnectionGroup`), by its KIFF agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group<'a> {
    pub agent: String,
    pub taf: String,
    pub grants: Vec<&'a Grant>,
}

/// What a grant's digest covers, as its `digest_v` says (`digestCovers`): without one, the
/// request alone (v1); with `digest_v: 2`, `{"lang", "request", "text"}`, so the words shown in
/// that language are what's signed. None for a version this app doesn't know, or a v2 grant
/// without its words or language: its digest then never matches.
pub fn digest_covers(raw: &Value) -> Option<Value> {
    let request = raw.get("request")?;
    match raw.get("digest_v") {
        None => Some(request.clone()),
        Some(v) if v.as_u64() == Some(2) && v.is_u64() => {
            let lang = raw
                .get("lang")
                .filter(|l| l.as_str().is_some_and(|l| !l.is_empty()))?;
            let text = raw.get("text").filter(|t| t.is_string())?;
            Some(serde_json::json!({"lang": lang, "request": request, "text": text}))
        }
        Some(_) => None,
    }
}

/// An app's connections grouped (`connectionGroups`): by the taf each was set up for, those
/// needing attention first, then by name; a removed taf's, as tafs cloud names them; and the
/// rest, whose taf the app can't name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Groups<'a> {
    pub tafs: Vec<Group<'a>>,
    pub removed: Vec<&'a Grant>,
    pub others: Vec<&'a Grant>,
}

pub fn groups<'a>(
    grants: &[&'a Grant],
    taf_of: &dyn Fn(&Grant) -> Option<String>,
    removed_agents: &BTreeSet<String>,
    attention: &dyn Fn(&Grant) -> bool,
) -> Groups<'a> {
    let mut out = Groups::default();
    for g in grants {
        let Some(name) = taf_of(g) else {
            if removed_agents.contains(&g.request.agent) {
                out.removed.push(g);
            } else {
                out.others.push(g);
            }
            continue;
        };
        match out.tafs.iter_mut().find(|x| x.agent == g.request.agent) {
            Some(group) => group.grants.push(g),
            None => out.tafs.push(Group {
                agent: g.request.agent.clone(),
                taf: name,
                grants: vec![g],
            }),
        }
    }
    let needs: BTreeSet<String> = out
        .tafs
        .iter()
        .filter(|x| x.grants.iter().any(|g| attention(g)))
        .map(|x| x.agent.clone())
        .collect();
    out.tafs.sort_by(|a, b| {
        needs
            .contains(&b.agent)
            .cmp(&needs.contains(&a.agent))
            .then_with(|| a.taf.to_lowercase().cmp(&b.taf.to_lowercase()))
            .then_with(|| a.agent.cmp(&b.agent))
    });
    out
}

/// What drew attention to a connection, short of its last failure (which needs the record's
/// tools, not read here): a sign-in that waits, or one its vendor signed out.
pub fn attention(g: &Grant) -> bool {
    g.waiting_sign_in() || g.needs_reconnect()
}

/// `removedListed`: what tafs cloud says of each removed taf's connection, by its grant; the
/// first wins.
pub fn removed_listed(removed: &[RemovedTaf]) -> BTreeMap<String, RemovedGrant> {
    let mut out = BTreeMap::new();
    for g in removed.iter().flat_map(|t| t.grants.iter().flatten()) {
        out.entry(g.grant.clone()).or_insert_with(|| g.clone());
    }
    out
}

/// The removed taf's connections Clear ends: only one tafs cloud lists with nobody using it.
pub fn clearable(removed: &[&Grant], listed: &BTreeMap<String, RemovedGrant>) -> Vec<String> {
    removed
        .iter()
        .filter(|g| listed.get(&g.id).is_some_and(|l| l.used_by.is_empty()))
        .map(|g| g.id.clone())
        .collect()
}

/// `toolVendors`: the vendor of each connected tool, by its name in KIFF, the first connection's
/// where two name the same tool: what a call the vendor refused names in the Record.
pub fn tool_vendors(grants: &[Grant]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for g in grants.iter().filter(|g| g.connected()) {
        for t in g.tools.iter().flatten() {
            out.entry(t.clone())
                .or_insert_with(|| g.vendor().to_string());
        }
    }
    out
}

/// A taf as `tafsUsing` reads it: its holder in KIFF, its name, and the actions its live Card
/// draws on (its rules' and its tools').
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Using {
    pub agent: String,
    /// Its key in the Record (`Using::key_of`).
    pub key: String,
    pub name: String,
    pub actions: BTreeSet<String>,
}

impl Using {
    /// A taf's key in the Record: tafs cloud's id, else `agent:` and its holder in KIFF.
    pub fn key_of(t: &crate::home::HomeTaf) -> String {
        t.id.clone()
            .unwrap_or_else(|| format!("agent:{}", t.kiff_agent))
    }

    /// A taf on Home: none for one whose Card is revoked, which draws on nothing.
    pub fn of(t: &crate::home::HomeTaf) -> Option<Using> {
        if !t.card.active {
            return None;
        }
        let actions = t
            .card
            .rules
            .iter()
            .map(|r| r.action.clone())
            .chain(t.card.tools.iter().cloned())
            .collect();
        Some(Using {
            key: Using::key_of(t),
            agent: t.kiff_agent.clone(),
            name: t.name.clone(),
            actions,
        })
    }
}

/// `alsoStops`: the other tafs whose Card draws on a connection's tools (a rule or a tool on one
/// of the actions it connects), by name, as Home lists them. KIFF's tools are the account's, so a
/// taf can draw on a connection another taf asked for; removing it stops them too.
pub fn also_stops(g: &Grant, tafs: &[Using]) -> Vec<String> {
    let actions = actions_of(g);
    if actions.is_empty() {
        return vec![];
    }
    tafs.iter()
        .filter(|t| t.agent != g.request.agent)
        .filter(|t| t.actions.iter().any(|a| actions.contains(a.as_str())))
        .map(|t| t.name.clone())
        .collect()
}

/// The actions a connection's tools are, by their names in KIFF: planque's connected tools where
/// it lists them, else the request's tools a taf uses.
fn actions_of(g: &Grant) -> BTreeSet<&str> {
    match &g.tools {
        Some(tools) => tools.iter().map(String::as_str).collect(),
        None => g
            .request
            .tools
            .iter()
            .filter(|t| t.tafs())
            .map(Tool::action)
            .collect(),
    }
}

/// `alsoOnCards`: a row's line naming the other tafs whose Card draws on its tools, none alone.
pub fn also_on_cards(
    w: &WordBook,
    g: &Grant,
    tafs: &[Using],
) -> Result<Option<String>, WordsError> {
    let names = also_stops(g, tafs);
    Ok(match names.as_slice() {
        [] => None,
        [one] => Some(w.get("connect.apps.also_on_one", &[("owner", one)])?),
        _ => Some(w.get(
            "connect.apps.also_on_many",
            &[("tafs", &list(w.language(), &names))],
        )?),
    })
}

/// `lastFailure`: a connection's last failed call, the newest Record line through one of its
/// tools that wasn't done, its own taf's first (`own`, by its key in the Record), in KIFF's words
/// for it. None when the Record has none.
pub fn last_failure(
    w: &WordBook,
    g: &Grant,
    record: &[crate::record::Entry],
    own: Option<&str>,
) -> Result<Option<String>, WordsError> {
    let actions = actions_of(g);
    if actions.is_empty() {
        return Ok(None);
    }
    let failed: Vec<&crate::record::Entry> = record
        .iter()
        .filter(|e| e.kind == crate::record::Kind::NotDone)
        .filter(|e| e.action.as_deref().is_some_and(|a| actions.contains(a)))
        .collect();
    let mine: Vec<&crate::record::Entry> = failed
        .iter()
        .copied()
        .filter(|e| own.is_some_and(|o| e.taf == o))
        .collect();
    let pool = if mine.is_empty() { failed } else { mine };
    Ok(match pool.into_iter().max_by_key(|e| e.at) {
        Some(e) => Some(w.get(
            "connect.last_failed",
            &[("title", &e.title), ("detail", &e.detail)],
        )?),
        None => None,
    })
}

/// `signedOutWords`: a connection its vendor signed out, in planque's words, else the app's.
pub fn signed_out_words(w: &WordBook, g: &Grant) -> String {
    match g
        .status_words
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(words) => words.to_string(),
        None => w
            .line("connect.status.signed_out_plain")
            .unwrap_or_default(),
    }
}

/// `ConnectApprovalSheet.host(of:)`: the host a key is used with, without its scheme or path;
/// the server as written when it has none.
pub fn host(server: &str) -> String {
    url::Url::parse(server)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| server.to_string())
}

// MARK: Words.

/// `DisconnectWords.showsFooter`: only to whoever manages Cards, and only when a connection here
/// is a taf's.
pub fn shows_footer(manages: bool, tafs: &[Group]) -> bool {
    manages && !tafs.is_empty()
}

/// `DisconnectWords.title`: the question, naming the one taf it ends and the other tafs it
/// stops too.
pub fn disconnect_title(
    w: &WordBook,
    vendor: &str,
    taf: Option<&str>,
    also_stops: &[String],
) -> Result<String, WordsError> {
    let asked = match taf {
        Some(t) => w.get(
            "connect.disconnect.title_from",
            &[("vendor", vendor), ("taf", t)],
        )?,
        None => w.get("connect.disconnect.title", &[("vendor", vendor)])?,
    };
    if also_stops.is_empty() {
        return Ok(asked);
    }
    Ok(format!(
        "{asked} {}",
        w.count(
            "connect.disconnect.also_stops",
            also_stops.len() as i64,
            &[("names", &list(w.language(), also_stops))],
        )?
    ))
}

/// `DisconnectWords.message`: what removing access ends. A key is deleted from tafs once no taf
/// uses it; a sign-in is revoked at the vendor.
pub fn disconnect_message(
    w: &WordBook,
    vendor: &str,
    taf: Option<&str>,
    also_stops: &[String],
    key: bool,
) -> Result<String, WordsError> {
    let others = match also_stops {
        [] => String::new(),
        [one] => format!(
            " {}",
            w.get("connect.disconnect.also_card", &[("owner", one)])?
        ),
        many => format!(
            " {}",
            w.get(
                "connect.disconnect.also_cards",
                &[("names", &list(w.language(), many))],
            )?
        ),
    };
    let first = match taf {
        Some(t) => w.get(
            "connect.disconnect.tools_stop",
            &[("owner", t), ("vendor", vendor)],
        )?,
        None => w.get("connect.disconnect.no_taf_uses", &[("vendor", vendor)])?,
    };
    let rest = if key {
        format!(
            " {}",
            w.get("connect.disconnect.rest_key", &[("vendor", vendor)])?
        )
    } else {
        format!(
            "{}{}",
            w.get(
                "connect.other_connections_stay_connected_no",
                &[("vendor", vendor), ("vendor_2", vendor)],
            )?,
            w.line("connect.connecting_again_asks_you_approve")?
        )
    };
    Ok(format!("{first}{others}{rest}"))
}

/// `ConnectionGroupWords.usedBy`: under a removed taf's connection Clear keeps, the tafs whose
/// Cards still use it, each once; none when there's none.
pub fn kept_by(w: &WordBook, names: &[String]) -> Result<Option<String>, WordsError> {
    let mut seen = BTreeSet::new();
    let n: Vec<String> = names
        .iter()
        .filter(|s| !trim_spaces(s).is_empty() && seen.insert((*s).clone()))
        .cloned()
        .collect();
    let joined = list(w.language(), &n);
    Ok(match n.len() {
        0 => None,
        1 => Some(w.get("connect.used_by.one", &[("name", &joined)])?),
        _ => Some(w.get("connect.used_by.many", &[("names", &joined)])?),
    })
}

/// `ConnectionFixWords.endWord`: "Cancel the request" for one nobody answered, Cancel for a
/// sign-in that waits, else Remove access.
pub fn end_word(w: &WordBook, g: &Grant) -> Result<String, WordsError> {
    w.line(if g.pending_request() {
        "connect.cancel_request.button"
    } else if g.waiting_sign_in() {
        "common.cancel"
    } else {
        "connect.disconnect_button"
    })
}

/// `ConnectionFixWords.cancelTitle`: what's cancelled, asked first.
pub fn cancel_title(w: &WordBook, g: &Grant) -> Result<String, WordsError> {
    let key = if g.pending_request() {
        "connect.cancel_request.title"
    } else {
        "connect.cancel_sign_in.title"
    };
    w.get(key, &[("vendor", g.vendor())])
}

/// `ConnectionFixWords.cancelWord`: the confirmation's own button for it.
pub fn cancel_word(w: &WordBook, g: &Grant) -> Result<String, WordsError> {
    w.line(if g.pending_request() {
        "connect.cancel_request.button"
    } else {
        "connect.cancel_sign_in.button"
    })
}

/// A connection's status line: planque's words, else "Waiting for the sign-in at …" while one
/// waits.
pub fn status_line(w: &WordBook, g: &Grant) -> Result<Option<String>, WordsError> {
    if let Some(s) = g.status_words.as_ref().filter(|s| !s.is_empty()) {
        return Ok(Some(s.clone()));
    }
    if g.waiting_sign_in() {
        return Ok(Some(w.get(
            "connect.status.waiting_sign_in",
            &[("vendor", g.vendor())],
        )?));
    }
    Ok(None)
}

/// "Used by Refunds, Chargebacks" under planque's row: its names joined as planque's rows join
/// them.
pub fn row_used_by(w: &WordBook, g: &Grant) -> Result<Option<String>, WordsError> {
    match g.used_by.as_ref().filter(|u| !u.is_empty()) {
        Some(u) => Ok(Some(
            w.get("connect.apps.used_by", &[("tafs", &u.join(", "))])?,
        )),
        None => Ok(None),
    }
}

/// "Reaches only: Orders 2026, Stock" under planque's row, when the owner picked its files
/// (`connect.picked.reaches`, the titles joined by ", "); none when no file is picked.
pub fn row_picked(w: &WordBook, g: &Grant) -> Result<Option<String>, WordsError> {
    match g.picked.as_ref().filter(|p| !p.is_empty()) {
        Some(p) => {
            let titles: Vec<&str> = p.iter().map(|f| f.title.as_str()).collect();
            Ok(Some(w.get(
                "connect.picked.reaches",
                &[("files", &titles.join(", "))],
            )?))
        }
        None => Ok(None),
    }
}

/// `misplacedNote`: a connection made under a taf that doesn't need the app.
pub fn misplaced(w: &WordBook, app: &App, g: &Grant) -> Result<Option<String>, WordsError> {
    match app.misplaced.iter().find(|m| m.grant == g.id) {
        Some(m) => Ok(Some(w.get(
            "connect.misplaced",
            &[("taf", &m.name), ("app", app.display_name())],
        )?)),
        None => Ok(None),
    }
}

/// The taf's Slack bot connections a Slack door can listen through (`slackBots(for:)`):
/// connected, its own agent's, Slack bots.
pub fn slack_bots<'a>(grants: &'a [Grant], agent: &str) -> Vec<&'a Grant> {
    grants
        .iter()
        .filter(|g| g.slack_bot() && g.connected() && !agent.is_empty() && g.request.agent == agent)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connect::ConnectApps;

    fn words(lang: &str) -> WordBook {
        WordBook::load(&WordBook::default_root(), lang).unwrap()
    }

    #[test]
    fn a_reask_of_setups_reads_is_read_leniently_and_never_fails_the_grant() {
        use serde_json::json;
        let g = grant(
            json!({"setup_reads_ask": {"tools": ["stripe_get_balance", "stripe_lookup"], "digest": "sha256:ab", "extra": 1}}),
        );
        assert_eq!(
            g.setup_reads_ask,
            Some(SetupReadsAsk {
                tools: vec!["stripe_get_balance".into(), "stripe_lookup".into()],
                digest: "sha256:ab".into()
            })
        );
        for odd in [
            json!(null),
            json!("sha256:ab"),
            json!({"tools": ["a"]}),
            json!({"tools": ["a"], "digest": " "}),
            json!({"tools": [], "digest": "sha256:ab"}),
            json!({"tools": ["a", 2], "digest": "sha256:ab"}),
            json!({"tools": "a", "digest": "sha256:ab"}),
            json!({"tools": ["a"], "digest": 3}),
        ] {
            let g = grant(json!({ "setup_reads_ask": odd.clone() }));
            assert_eq!(g.setup_reads_ask, None, "{odd}");
            assert_eq!(g.id, "g1", "the grant is still read");
        }
        assert_eq!(grant(json!({})).setup_reads_ask, None);
    }

    fn sample() -> Vec<Grant> {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tafs-app/fixtures/grants.json"
        );
        Grant::read_list(&std::fs::read(file).unwrap()).unwrap()
    }

    fn grant(json: serde_json::Value) -> Grant {
        let mut base = serde_json::json!({
            "id": "g1", "status": "connected", "text": "Read mail", "digest": "d",
            "request": {"server": "https://mail.example", "agent": "a1", "tools": [{"tool": "fetch"}]},
            "events": []
        });
        for (k, v) in json.as_object().unwrap() {
            base[k] = v.clone();
        }
        Grant::read(&base).unwrap()
    }

    fn app(json: serde_json::Value) -> App {
        let body = serde_json::json!({ "apps": [json] }).to_string();
        ConnectApps::read(body.as_bytes()).unwrap().apps.remove(0)
    }

    #[test]
    fn the_ipads_sample_reads() {
        let g = sample();
        assert_eq!(g.len(), 3);
        // Gmail for Support replies and for Lead follow-up, then Zendesk by its key.
        assert_eq!(g[2].name().as_deref(), Some("Zendesk · Demo Shop"));
        assert!(g[2].takes_key() && g[2].row_from_planque() && g[2].connected());
        assert!(!g[2].digest_matches);
        assert_eq!(
            g[0].request.connector.as_ref().unwrap().toolkit.as_deref(),
            Some("gmail")
        );
        assert!(g[0].signs_in_through_provider());
        assert_eq!(g[2].known_actions().len(), 1);
        assert!(g[2].known_actions()[0].removes());
    }

    #[test]
    fn a_grant_reads_as_strictly_as_the_ipads_decoder() {
        let ok = br#"{"grants":[{"id":"g","status":"pending","text":"t","digest":"d","request":{"server":"s","agent":"a","tools":[]},"events":[]}]}"#;
        assert_eq!(Grant::read_all(ok).unwrap().len(), 1);
        // A required field missing, or one of another kind, fails the whole read.
        for bad in [
            r#"{"grants":[{"id":"g","status":"pending","text":"t","request":{"server":"s","agent":"a","tools":[]},"events":[]}]}"#,
            r#"{"grants":[{"id":"g","status":"pending","text":"t","digest":"d","request":{"server":"s","agent":"a","tools":[]},"events":[],"signed_in":"yes"}]}"#,
            r#"{"grants":[{"id":"g","status":"pending","text":"t","digest":"d","request":{"server":"s","agent":"a","tools":[{"name":"x"}]},"events":[]}]}"#,
            r#"{"grants":[{"id":"g","status":"pending","text":"t","digest":"d","request":{"server":"s","agent":"a","tools":[]},"events":[],"actions":{}}]}"#,
            r#"{"grants":{}}"#,
        ] {
            assert!(Grant::read_all(bad.as_bytes()).is_none(), "{bad}");
        }
        // Health and actions are read leniently.
        let g = grant(
            serde_json::json!({"health": "odd", "actions": [5, {"id": "remove", "words": " Remove ", "how": "delete", "stops": "  "}]}),
        );
        assert_eq!(g.health, Some(Health::default()));
        assert!(!g.row_from_planque(), "no health words, no planque row");
        let a = g.actions.as_ref().unwrap();
        assert_eq!(a[0], Action::default());
        assert_eq!((a[1].words.as_str(), a[1].stops.clone()), ("Remove", None));
        assert!(a[1].known() && !a[0].known());
        assert!(!Action {
            id: "remove".into(),
            words: "x".into(),
            how: "approve".into(),
            stops: None
        }
        .known());
        assert!(Action {
            id: "sign_in_again".into(),
            words: "x".into(),
            how: "key".into(),
            stops: None
        }
        .known());
    }

    #[test]
    fn statuses_as_the_ipad_reads_them() {
        let pending = grant(serde_json::json!({"status": "pending"}));
        assert!(pending.pending_request() && pending.cancellable());
        let held = grant(serde_json::json!({"status": "pending", "signed_in": true}));
        assert!(held.holds_sign_in() && !held.pending_request() && !held.cancellable());
        let listed = grant(serde_json::json!({"status": "listed"}));
        assert!(listed.listed() && listed.holds_sign_in() && !listed.cancellable());
        let waiting = grant(serde_json::json!({"status": "approved"}));
        assert!(waiting.waiting_sign_in() && waiting.cancellable());
        // The name: planque's title, else the account, never a provider's id.
        assert_eq!(
            grant(serde_json::json!({"account": " Shop "}))
                .name()
                .as_deref(),
            Some("Shop")
        );
        assert_eq!(
            grant(serde_json::json!({"account": "ca_1", "request": {"server": "s", "agent": "a", "tools": [], "connector": {}}})).name(),
            None
        );
        assert_eq!(
            grant(serde_json::json!({})).vendor(),
            "https://mail.example"
        );
        assert_eq!(
            grant(serde_json::json!({"vendor": "Gmail"})).vendor(),
            "Gmail"
        );
    }

    #[test]
    fn a_declined_sign_in_opens_the_app_so_disconnect_is_in_reach() {
        let gmail = app(serde_json::json!({"entry": "connector:p:gmail", "state": "available"}));
        assert!(!opens_connections(&gmail, &[]));
        // A sign-in the person declined to finish: listed, not connected. The app opens.
        let listed = grant(serde_json::json!({"status": "listed", "entry": "connector:p:gmail"}));
        assert!(opens_connections(&gmail, std::slice::from_ref(&listed)));
        // A disconnected or failed one doesn't.
        for status in ["disconnected", "failed"] {
            let g = grant(serde_json::json!({"status": status, "entry": "connector:p:gmail"}));
            assert!(!opens_connections(&gmail, &[g]));
        }
        // Matched by the grant tafs cloud names too.
        let named = app(serde_json::json!({"entry": "x", "grant": "g1"}));
        assert_eq!(
            connections_of(&named, std::slice::from_ref(&listed)).len(),
            1
        );
        // A connected app always opens, with no connection read.
        let connected = app(serde_json::json!({"entry": "y", "state": "connected"}));
        assert!(opens_connections(&connected, &[]));
    }

    #[test]
    fn grouped_by_taf_attention_first_then_removed_then_others() {
        let g = |id: &str, agent: &str, status: &str| {
            grant(
                serde_json::json!({"id": id, "status": status, "request": {"server": "s", "agent": agent, "tools": []}}),
            )
        };
        let all = [
            g("1", "zed", "connected"),
            g("2", "amy", "connected"),
            g("3", "old", "connected"),
            g("4", "gone", "connected"),
            g("5", "zed2", "needs_reconnect"),
            g("6", "amy", "connected"),
        ];
        let refs: Vec<&Grant> = all.iter().collect();
        let names = |g: &Grant| match g.request.agent.as_str() {
            "zed" => Some("Zed".to_string()),
            "amy" => Some("amy".to_string()),
            "zed2" => Some("Zoe".to_string()),
            _ => None,
        };
        let removed: BTreeSet<String> = ["old".to_string()].into();
        let out = groups(&refs, &names, &removed, &attention);
        assert_eq!(
            out.tafs
                .iter()
                .map(|t| (t.taf.as_str(), t.grants.len()))
                .collect::<Vec<_>>(),
            [("Zoe", 1), ("amy", 2), ("Zed", 1)]
        );
        assert_eq!(
            out.removed
                .iter()
                .map(|g| g.id.as_str())
                .collect::<Vec<_>>(),
            ["3"]
        );
        assert_eq!(
            out.others.iter().map(|g| g.id.as_str()).collect::<Vec<_>>(),
            ["4"]
        );
        assert!(shows_footer(true, &out.tafs));
        assert!(!shows_footer(false, &out.tafs));
        assert!(!shows_footer(true, &[]));
    }

    #[test]
    fn clear_ends_only_what_tafs_cloud_lists_with_nobody_using_it() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../shared/contracts/connect-apps-removed.json"
        );
        let v: Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        let page = ConnectApps::read(v["answer"].to_string().as_bytes()).unwrap();
        let listed = removed_listed(&page.removed_tafs);
        assert_eq!(listed.len(), 2);
        let g = |id: &str| {
            grant(
                serde_json::json!({"id": id, "request": {"server": "s", "agent": "old-refunds", "tools": []}}),
            )
        };
        let (a, b, c) = (g("g-old-stripe"), g("g-old-sheets"), g("g-unlisted"));
        assert_eq!(clearable(&[&a, &b, &c], &listed), ["g-old-sheets"]);
        let w = words("en");
        let kept = &listed["g-old-stripe"].used_by;
        let names: Vec<String> = kept.iter().map(|u| u.name.clone()).collect();
        assert_eq!(
            kept_by(&w, &names).unwrap(),
            Some(
                w.get("connect.used_by.one", &[("name", "Chargebacks")])
                    .unwrap()
            )
        );
        assert_eq!(kept_by(&w, &["".into(), " ".into()]).unwrap(), None);
        assert_eq!(
            kept_by(&w, &["Rae".into(), "Sam".into(), "Rae".into()])
                .unwrap()
                .as_deref(),
            Some("Kept: the Cards of Rae and Sam use it")
        );
    }

    #[test]
    fn disconnects_words() {
        let w = words("en");
        assert_eq!(
            disconnect_title(&w, "Stripe", Some("Refunds"), &[]).unwrap(),
            "Remove access to Stripe for Refunds?"
        );
        assert_eq!(
            disconnect_title(&w, "Stripe", None, &["Chargebacks".into()]).unwrap(),
            "Remove access to Stripe? Chargebacks stops too."
        );
        let sign_in = disconnect_message(&w, "Gmail", Some("Refunds"), &[], false).unwrap();
        assert!(sign_in.starts_with(
            &w.get(
                "connect.disconnect.tools_stop",
                &[("owner", "Refunds"), ("vendor", "Gmail")]
            )
            .unwrap()
        ));
        assert!(sign_in.ends_with("Connecting again asks you to approve and sign in again."));
        assert!(sign_in.contains(" Other tafs that use Gmail keep their access. If no other taf uses the same account there, the sign-in is revoked at Gmail; otherwise, when the last one is removed."));
        let key = disconnect_message(&w, "Stripe", None, &["A".into(), "B".into()], true).unwrap();
        assert_eq!(
            key,
            "No taf uses Stripe now. The Cards of A and B also use these tools, so they stop too. Other tafs that use Stripe keep their access. The key is deleted from tafs once no taf uses it. Using Stripe again asks you to approve and paste a key again."
        );
        for lang in crate::words::SHIPPED {
            let w = words(lang);
            disconnect_message(&w, "Stripe", Some("Refunds"), &["A".into()], false).unwrap();
            disconnect_title(&w, "Stripe", Some("Refunds"), &["A".into(), "B".into()]).unwrap();
        }
    }

    #[test]
    fn fixing_words() {
        let w = words("en");
        let pending = grant(serde_json::json!({"status": "pending", "vendor": "Gmail"}));
        let waiting = grant(serde_json::json!({"status": "approved", "vendor": "Gmail"}));
        let connected = grant(serde_json::json!({"vendor": "Gmail"}));
        assert_eq!(end_word(&w, &pending).unwrap(), "Cancel the request");
        assert_eq!(
            end_word(&w, &waiting).unwrap(),
            w.line("common.cancel").unwrap()
        );
        assert_eq!(end_word(&w, &connected).unwrap(), "Remove access");
        assert_eq!(
            cancel_title(&w, &pending).unwrap(),
            "Cancel the request for Gmail?"
        );
        assert_eq!(
            cancel_title(&w, &waiting).unwrap(),
            "Cancel the sign-in to Gmail?"
        );
        assert_eq!(cancel_word(&w, &waiting).unwrap(), "Cancel the sign-in");
        assert_eq!(
            status_line(&w, &waiting).unwrap().as_deref(),
            Some("Waiting for the sign-in at Gmail")
        );
        assert_eq!(status_line(&w, &connected).unwrap(), None);
        let g = grant(serde_json::json!({"used_by": ["Refunds", "Chargebacks"]}));
        assert_eq!(
            row_used_by(&w, &g).unwrap().as_deref(),
            Some("Used by Refunds, Chargebacks")
        );
        let a = app(
            serde_json::json!({"entry": "e", "name": "Gmail", "misplaced": [{"grant": "g1", "taf": "t", "name": "Bills"}]}),
        );
        assert_eq!(
            misplaced(&w, &a, &g).unwrap().as_deref(),
            Some("Made for Bills, which doesn't use Gmail.")
        );
    }

    /// Connect apps' connections screens send nothing themselves: removing, clearing and signing in
    /// again are signed, so their taps go to `approval`, and their reads (the connections, KIFF's
    /// words for a profile) are `connect.rs`'s through `kiff.rs`.
    #[test]
    fn the_connections_screens_send_nothing() {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../tafs-app/src/connections.rs"
        );
        let source = std::fs::read_to_string(file).unwrap();
        for call in ["kiff::", "cloud_send", "kiff_send", "planque::", "ureq"] {
            assert!(!source.contains(call), "{call}");
        }
        // Every signed act goes to `approval::refuse`, never anywhere else.
        assert!(source.contains("crate::approval::refuse("));
        // Connect apps sends nothing: its reads, and Connect's tap once a taf is picked says this
        // computer can't approve. No start is made that only a signature here could finish.
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../tafs-app/src/connect.rs");
        let source = std::fs::read_to_string(file).unwrap();
        for call in [
            "cloud_send",
            "kiff_send",
            "start_path",
            "start_body",
            "ConnectStart",
        ] {
            assert!(!source.contains(call), "{call}");
        }
        assert!(source.contains("Act::Connect {"));
        assert!(source.contains("crate::approval::refuse("));
    }

    #[test]
    fn a_keys_host() {
        assert_eq!(host("https://api.stripe.com/v1"), "api.stripe.com");
        assert_eq!(host("stripe"), "stripe");
    }

    #[test]
    fn a_refused_calls_vendor_by_its_connected_tool() {
        let g = |id: &str, status: &str, vendor: &str, tools: &[&str]| {
            grant(serde_json::json!({"id": id, "status": status, "vendor": vendor, "tools": tools}))
        };
        let v = tool_vendors(&[
            g("1", "connected", "Stripe", &["create_refund"]),
            g("2", "connected", "Other", &["create_refund", "list"]),
            g("3", "pending", "Gmail", &["send"]),
        ]);
        assert_eq!(v.get("create_refund").map(String::as_str), Some("Stripe"));
        assert_eq!(v.get("list").map(String::as_str), Some("Other"));
        assert_eq!(v.get("send"), None);
    }

    #[test]
    fn removing_a_connection_also_stops_the_other_tafs_drawing_on_its_tools() {
        let using = |agent: &str, name: &str, actions: &[&str]| Using {
            key: agent.into(),
            agent: agent.into(),
            name: name.into(),
            actions: actions.iter().map(|a| a.to_string()).collect(),
        };
        let tafs = [
            using("a1", "Mail sorter", &["fetch"]),
            using("a2", "Invoices", &["fetch", "pay"]),
            using("a3", "Leads", &["other"]),
        ];
        // Its own taf is left out; another drawing on its tool is named.
        let g = grant(serde_json::json!({}));
        assert_eq!(also_stops(&g, &tafs), vec!["Invoices".to_string()]);
        // planque's connected tools, where it lists them, before the request's.
        let g = grant(serde_json::json!({"tools": ["other"]}));
        assert_eq!(also_stops(&g, &tafs), vec!["Leads".to_string()]);
        // A connection with no tool stops nothing.
        let g = grant(serde_json::json!({"tools": []}));
        assert!(also_stops(&g, &tafs).is_empty());
    }

    /// planque's digest, checked as the iPad's `grants()` checks it: v1 over the request, v2 over
    /// the words in their language too; anything else, or an id twice, never matches.
    #[test]
    fn each_grants_digest_is_checked_against_what_it_covers() {
        let v1 = r#"{"v":"planque.grant.v1","grant":"g_01","tenant":"t_01","server":"https://mcp.stripe.com","sign_in_at":"https://access.stripe.com","agent":"refunds","tools":[{"tool":"create_refund","name":"refund_payment","amount_argument":"amount","amount_unit":"EUR","amount_scale":2,"fixed_arguments":{"reason":"requested_by_customer","metadata.n":1.50,"big":1e30}},{"tool":"list_payments","read_only":true}],"asked_by":"setup-agent","created_at":"2026-10-17T10:00:00Z","note":"é😀\u000f","profile":{"v":"kiff.profile.v1"}}"#;
        let v1_digest = "6bc63ba1c1235801b7ddcb66a2e66947faefdd819e0ac0bb669062a063c048a3";
        let v2 = r#"{"v":"planque.grant.v1","grant":"g_02","tenant":"t_01","server":"https://mcp.qonto.com/mcp","agent":"books","tools":[{"tool":"list_invoices","read_only":true}],"asked_by":"setup-agent","created_at":"2026-11-11T16:00:00Z"}"#;
        let v2_text = "books pourra lire vos factures sur mcp.qonto.com";
        let v2_digest = "f1ca3ab371ecf97a82d134204e4931ef39ea474b7cd6a3e233b36f97499fbb32";
        let entry = |id: &str, request: &str, digest: &str, extra: &str| {
            format!(
                r#"{{"id":"{id}","status":"pending","text":"{v2_text}",{extra}"digest":"{digest}","request":{request},"events":[]}}"#
            )
        };
        let read = |entries: &[String]| {
            Grant::read_all(format!(r#"{{"grants":[{}]}}"#, entries.join(",")).as_bytes()).unwrap()
        };
        // The v1 request carries a profile, which isn't planque's digest's: only g_01's own
        // request without it is.
        let plain_v1 = v1.replace(r#","profile":{"v":"kiff.profile.v1"}"#, "");
        let g = read(&[
            entry("g_01", &plain_v1, v1_digest, ""),
            entry("g_02", v2, v2_digest, r#""lang":"fr","digest_v":2,"#),
        ]);
        assert!(g[0].digest_matches && g[1].digest_matches);
        assert_eq!(g[0].profile, None);
        // A profile is kept as planque sent it, and covered by the digest.
        let g = read(&[entry("g_01", v1, v1_digest, "")]);
        assert!(!g[0].digest_matches);
        assert_eq!(
            g[0].profile,
            Some(serde_json::json!({"v": "kiff.profile.v1"}))
        );
        // v2 without its language, an unknown version, another digest: no match.
        for extra in [
            r#""digest_v":2,"#,
            r#""lang":"fr","digest_v":3,"#,
            r#""lang":"fr","digest_v":2.0,"#,
        ] {
            assert!(
                !read(&[entry("g_02", v2, v2_digest, extra)])[0].digest_matches,
                "{extra}"
            );
        }
        assert!(!read(&[entry("g_01", &plain_v1, "00", "")])[0].digest_matches);
        // An id twice pairs nothing.
        let twice = read(&[
            entry("g_01", &plain_v1, v1_digest, ""),
            entry("g_01", &plain_v1, v1_digest, ""),
        ]);
        assert!(twice.iter().all(|g| !g.digest_matches));
    }

    #[test]
    fn a_tafs_slack_bots() {
        let g = Grant::read_all(
            br#"{"grants":[
                {"id":"b1","status":"connected","text":"t","digest":"d","events":[],"entry":"connector:composio:slackbot","title":"Acme Slack","request":{"server":"s","agent":"ag_1","tools":[],"connector":{"toolkit":"slackbot"}}},
                {"id":"b2","status":"connected","text":"t","digest":"d","events":[],"account":"provider-id","request":{"server":"s","agent":"ag_1","tools":[],"connector":{"toolkit":"slackbot"}}},
                {"id":"b3","status":"pending","text":"t","digest":"d","events":[],"entry":"connector:composio:slackbot","request":{"server":"s","agent":"ag_1","tools":[]}},
                {"id":"b4","status":"connected","text":"t","digest":"d","events":[],"entry":"connector:composio:slackbot","request":{"server":"s","agent":"ag_2","tools":[]}},
                {"id":"g5","status":"connected","text":"t","digest":"d","events":[],"account":"me@acme","request":{"server":"s","agent":"ag_1","tools":[]}}]}"#,
        )
        .unwrap();
        let bots: Vec<_> = slack_bots(&g, "ag_1")
            .iter()
            .map(|b| b.id.as_str())
            .collect();
        // Connected, its own agent's, Slack bots only.
        assert_eq!(bots, ["b1", "b2"]);
        assert!(slack_bots(&g, "").is_empty());
        // Its title; never a managed provider's account id.
        assert_eq!(g[0].name().as_deref(), Some("Acme Slack"));
        assert_eq!(g[1].name(), None);
    }

    #[test]
    fn a_rows_other_cards_and_its_last_failure() {
        use chrono::TimeZone;
        let w = words("en");
        let using = |agent: &str, name: &str| Using {
            key: agent.into(),
            agent: agent.into(),
            name: name.into(),
            actions: ["fetch".to_string()].into(),
        };
        let g = grant(serde_json::json!({}));
        // Its own taf alone: no line.
        assert_eq!(also_on_cards(&w, &g, &[using("a1", "Mine")]).unwrap(), None);
        assert_eq!(
            also_on_cards(&w, &g, &[using("a2", "Invoices")]).unwrap(),
            Some(
                w.get("connect.apps.also_on_one", &[("owner", "Invoices")])
                    .unwrap()
            )
        );
        let many = also_on_cards(&w, &g, &[using("a2", "Invoices"), using("a3", "Leads")])
            .unwrap()
            .unwrap();
        assert!(
            many.starts_with("Also on the Cards of ") && many.contains("Leads"),
            "{many}"
        );

        let at = |h: u32| chrono::Utc.with_ymd_and_hms(2026, 11, 23, h, 0, 0).unwrap();
        let base = crate::sample::record(&w, chrono::Local::now())
            .unwrap()
            .remove(0);
        let entry = |taf: &str, kind: crate::record::Kind, action: &str, title: &str, h: u32| {
            let mut e = base.clone();
            e.taf = taf.into();
            e.kind = kind;
            e.action = Some(action.into());
            e.title = title.into();
            e.detail = "timed out".into();
            e.at = at(h);
            e
        };
        use crate::record::Kind::*;
        let record = vec![
            entry("t-other", NotDone, "fetch", "Other's", 12),
            entry("t-mine", NotDone, "fetch", "Mine, older", 9),
            entry("t-mine", Done, "fetch", "Mine, done", 13),
            entry("t-mine", NotDone, "send", "Another tool", 14),
        ];
        // Its own taf's first, newest; else any taf's; a line not done through another tool
        // isn't its.
        assert_eq!(
            last_failure(&w, &g, &record, Some("t-mine"))
                .unwrap()
                .as_deref(),
            Some("Last failed: Mine, older · timed out")
        );
        assert_eq!(
            last_failure(&w, &g, &record, Some("t-none"))
                .unwrap()
                .as_deref(),
            Some("Last failed: Other's · timed out")
        );
        assert_eq!(last_failure(&w, &g, &record[2..], None).unwrap(), None);
    }

    #[test]
    fn a_connection_its_vendor_signed_out_says_so_in_planques_words() {
        let w = words("en");
        let g = grant(serde_json::json!({"status": "needs_reconnect",
            "status_words": "Signed out by Gmail · sign in again"}));
        assert!(g.needs_reconnect());
        assert_eq!(
            signed_out_words(&w, &g),
            "Signed out by Gmail · sign in again"
        );
        // planque gave none, or a blank: the app's own.
        let g = grant(serde_json::json!({"status": "needs_reconnect", "status_words": "  "}));
        assert_eq!(signed_out_words(&w, &g), "Signed out · sign in again");
    }

    #[test]
    fn picked_files_are_read_leniently_and_drawn_as_one_read_only_line() {
        let w = words("en");
        let g = grant(serde_json::json!({"picked": [
            {"id": "f1", "title": "Orders 2026"},
            {"id": "f2", "title": "Stock\u{202E} list"},
            {"id": "", "title": "No id"},
            {"id": "f3"},
            {"id": "f4", "title": "  "},
            {"id": "f5", "title": "Tab\there"},
            {"id": "f6", "title": 7},
            {"id": 8, "title": "Number id"},
            7
        ]}));
        let titles: Vec<(&str, &str)> = g
            .picked
            .as_ref()
            .unwrap()
            .iter()
            .map(|p| (p.id.as_str(), p.title.as_str()))
            .collect();
        // A file without an id, or with an id that isn't text, is left out; one with no title
        // left, or a title that isn't text, is shown by its id, as the iPhone and Android.
        assert_eq!(
            titles,
            [
                ("f1", "Orders 2026"),
                ("f2", "Stock list"),
                ("f3", "f3"),
                ("f4", "f4"),
                ("f5", "Tab here"),
                ("f6", "f6"),
            ]
        );
        assert_eq!(
            row_picked(&w, &g).unwrap().as_deref(),
            Some("Reaches only: Orders 2026, Stock list, f3, f4, Tab here, f6")
        );
        // Nothing picked, or a list of another shape: no line, and the grant still reads.
        assert_eq!(
            row_picked(&w, &grant(serde_json::json!({"picked": []}))).unwrap(),
            None
        );
        let other = grant(serde_json::json!({"picked": "all"}));
        assert_eq!(other.picked, None);
        assert_eq!(row_picked(&w, &other).unwrap(), None);
        let none = grant(serde_json::json!({}));
        assert_eq!(none.picked, None);
        assert_eq!(row_picked(&w, &none).unwrap(), None);
        // Every language has the line, with its files.
        for lang in ["fr", "de", "ja", "ar"] {
            let line = row_picked(&words(lang), &g).unwrap().unwrap();
            assert!(line.contains("Orders 2026, Stock list"), "{lang}: {line}");
        }
    }
}
