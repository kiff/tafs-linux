//! Connect apps beside the sidebar (`ConnectAppsView`): what tafs cloud offers to connect, the
//! person's own first (Yours) with a ✓, then the rest (Discover), searched as the person types,
//! as the iPad's table on a wide window: App, How it connects, Whose, Status (`ConnectColumns`).
//! Connect asks "Which taf?"; picking one says this computer can't approve, and nothing is
//! started (the iPad starts a connection only to approve it). An app with connections opens them
//! (`connections.rs`). The lines are `tafs-core/src/connect.rs` and `connections.rs`.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use adw::prelude::*;
use tafs_core::chrome::Chrome;
use tafs_core::connect::{
    ask_coach_first_message, connect_for, connectable_for, path, says_make_a_taf,
    says_why_through_coach, split, App, ConnectApps, ConnectFor, Connectable, Row,
};
use tafs_core::connect_open::{Last, Open, Then};
use tafs_core::connect_page::CloudSite;
use tafs_core::connections::{connections_of, opens_connections, Grant};
use tafs_core::session::KeptSession;
use tafs_core::sidebar::Mode;
use tafs_core::signed::Act;
use tafs_core::words::WordBook;

use crate::widgets::{one_line, symbol, text};

/// Where Connect apps is read from.
#[derive(Clone)]
pub enum ConnectSource {
    /// The sample: the reference set's apps and connections in a screenshot
    /// (`SampleScreens.connectApps`, `.grants`), else nothing, as the iPad's sample. `tafs` are
    /// the sample's tafs by key and name, which its connections are made for.
    Sample {
        screenshot: bool,
        tafs: Vec<(String, String)>,
    },
    /// tafs cloud, as the session, with this computer's signed grants read where it can make one,
    /// and the tafs an app can be connected for (`connectableTafs`).
    Cloud {
        kept: Box<KeptSession>,
        languages: Vec<&'static str>,
        connectable: Vec<Connectable>,
        manages: bool,
        /// Each KIFF agent's taf by name (`holderIDs`), revoked ones left out.
        holders: Vec<(String, String)>,
        /// What each taf's live Card draws on (`tafsUsing`).
        using: Vec<tafs_core::connections::Using>,
        /// The Record's lines, for a connection's last failure (`lastFailure`).
        record: Vec<tafs_core::record::Entry>,
    },
    /// A screenshot's answers (`--connect`): `answer` as tafs cloud's first page. A fixture's
    /// read never sends.
    File {
        path: PathBuf,
        connectable: Vec<Connectable>,
        manages: bool,
    },
    /// Signed out: nothing read.
    None,
}

/// The sample's connections' KIFF agents, and the sample taf each is for, by its template
/// (`SampleScreens.grantAgents`).
const SAMPLE_AGENTS: [(&str, &str); 2] = [("sample-support", "support"), ("sample-leads", "leads")];

thread_local! {
    /// A screenshot's page: `connect-app` opens the app with the most connections,
    /// `connect-connection` its first connection's detail, `connect-remove` that connection's
    /// Remove access question, `connect-which-taf` "Which taf?" for the first app it asks for,
    /// `connect-approve` that app's first taf picked.
    pub static OPEN: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

impl ConnectSource {
    pub(crate) fn mode(&self) -> Mode {
        match self {
            ConnectSource::Sample { .. } => Mode::Sample,
            ConnectSource::Cloud { .. } | ConnectSource::File { .. } => Mode::Kiff,
            ConnectSource::None => Mode::SignedOut,
        }
    }

    /// `connectableTafs`: the tafs an app can be connected for; the sample's none.
    fn connectable(&self) -> &[Connectable] {
        match self {
            ConnectSource::Cloud { connectable, .. } | ConnectSource::File { connectable, .. } => {
                connectable
            }
            _ => &[],
        }
    }

    /// `canManageCards`: the account's capabilities, as read; the sample's account manages.
    fn manages(&self) -> bool {
        match self {
            ConnectSource::Cloud { manages, .. } | ConnectSource::File { manages, .. } => *manages,
            _ => true,
        }
    }
}

/// What every screen of Connect apps shares: the words, where it reads, the account's
/// connections as this computer has them, and the tafs they're for.
pub(crate) struct Ctx {
    pub w: Rc<WordBook>,
    pub source: ConnectSource,
    /// The account's connections: the sample's in a screenshot; signed in with KIFF, planque's
    /// as this computer reads them (`refreshConnections`), none until read.
    pub grants: RefCell<Vec<Grant>>,
    /// Whether they were read (`readsConnections`): the sample's are; planque's once a read went.
    pub read: std::cell::Cell<bool>,
    /// Each KIFF agent's taf by name (`holderIDs`), revoked ones left out.
    pub holders: Vec<(String, String)>,
    /// What each taf's live Card draws on (`tafsUsing`), for what removing a connection stops.
    pub using: Vec<tafs_core::connections::Using>,
    /// The Record's lines, for a connection's last failure (`lastFailure`).
    pub record: Vec<tafs_core::record::Entry>,
    /// Where Account › Chrome is read, and opening it: the Chrome way's "Pair a Chrome" when
    /// tafs cloud says none is paired, shown only once planque lists Chromes. None in the sample.
    pub pair_chrome: Option<(crate::chrome::ChromeSource, Rc<dyn Fn()>)>,
    /// Reads the connections again (`refreshConnections`), after an act the key approved.
    pub reread: RefCell<Option<Rc<dyn Fn()>>>,
}

thread_local! {
    /// The connection to open once the page has read its apps and its connections: a Sign in again pressed elsewhere.
    static WANTED: RefCell<Option<tafs_core::sign_in_again::Place>> = const { RefCell::new(None) };
}

/// The next time Connect apps opens, it opens on this app's connections.
pub fn open_at(place: tafs_core::sign_in_again::Place) {
    WANTED.with(|w| *w.borrow_mut() = Some(place));
}

impl Ctx {
    /// The connections read again once an act went, by the key here or on the phone, for as long as the page stands.
    pub(crate) fn again(self: &Rc<Self>) -> crate::approval::Then {
        let ctx = Rc::downgrade(self);
        Rc::new(move || {
            let reread = ctx.upgrade().and_then(|c| c.reread.borrow().clone());
            if let Some(f) = reread {
                f();
            }
        })
    }

    pub(crate) fn mode(&self) -> Mode {
        self.source.mode()
    }

    pub(crate) fn manages(&self) -> bool {
        self.source.manages()
    }

    /// This computer's own read says that a connection was ended. One that only failed may still wait for its person's sign-in: what
    /// becomes of it is the server's to say.
    pub(crate) fn is_over(&self, grant: &str) -> bool {
        self.grants
            .borrow()
            .iter()
            .any(|g| g.id == grant && g.status == "disconnected")
    }

    /// `tafOf`: the taf a connection was made for, by its name.
    pub(crate) fn taf_of(&self, g: &Grant) -> Option<String> {
        self.holders
            .iter()
            .find(|(agent, _)| *agent == g.request.agent)
            .map(|(_, name)| name.clone())
    }

    /// A taf's letter and colour where only its name is known.
    pub(crate) fn face_named(&self, name: &str) -> (String, i64) {
        let id = self
            .source
            .connectable()
            .iter()
            .find(|t| t.name == name)
            .map(|t| t.id.clone())
            .unwrap_or_default();
        self.face_of(&id, name)
    }

    /// Each connection this computer read, and where it stands.
    fn standing(&self) -> Vec<(String, String)> {
        self.grants
            .borrow()
            .iter()
            .map(|g| (g.id.clone(), g.status.clone()))
            .collect()
    }

    /// A taf's letter and colour, as every list draws it; a taf that this person doesn't manage keeps its letter alone.
    pub(crate) fn face_of(&self, id: &str, name: &str) -> (String, i64) {
        let color = self
            .source
            .connectable()
            .iter()
            .find(|t| t.id == id)
            .map_or(0, |t| t.color);
        (tafs_core::sidebar::initial(name), color)
    }

    /// `lastFailure`: a connection's last failed call, its own taf's first.
    pub(crate) fn last_failure(&self, g: &Grant) -> Option<String> {
        let own = self
            .using
            .iter()
            .find(|u| u.agent == g.request.agent)
            .map(|u| u.key.as_str());
        tafs_core::connections::last_failure(&self.w, g, &self.record, own)
            .ok()
            .flatten()
    }

    /// What draws a connection to the top of its app's list (`connectionGroups`' attention): a
    /// sign-in that waits, one its vendor signed out, or a last failure.
    pub(crate) fn attention(&self, g: &Grant) -> bool {
        tafs_core::connections::attention(g) || self.last_failure(g).is_some()
    }

    /// The tafs whose connections to an app this computer names (`connectionGroups(of:).tafs`),
    /// for "Used by" while tafs cloud sends no `used_by`.
    fn used_here(&self, app: &App, removed: &std::collections::BTreeSet<String>) -> Vec<String> {
        let grants = self.grants.borrow();
        let conns = connections_of(app, &grants);
        tafs_core::connections::groups(&conns, &|g| self.taf_of(g), removed, &|g| self.attention(g))
            .tafs
            .into_iter()
            .map(|g| g.taf)
            .collect()
    }
}

#[derive(Default)]
struct State {
    apps: Option<ConnectApps>,
    error: Option<String>,
    query: String,
    loading_more: bool,
    /// Each read's number: only the newest search may replace the page.
    request: u64,
    tab: Tab,
    /// The Chromes paired to the account, once planque said them.
    chromes: Option<Vec<tafs_core::chrome::Chrome>>,
    /// What the page beside the list was drawn from: drawn anew only where that changed.
    drawn: Option<(Open, Vec<(String, String)>)>,
}

impl State {
    fn has_chromes(&self) -> bool {
        self.chromes.as_ref().is_some_and(|c| !c.is_empty())
    }
}

/// What's read of the apps.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    /// The first page for what was typed: the last one's rows go at once.
    Search,
    /// The next page of the same list.
    More,
    /// The same list once more, after an act that went: its rows stay until the answer is there, and where none comes.
    Again,
}

/// What the list shows: it opens on Apps.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Apps,
    Browsers,
    All,
}

impl Tab {
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Tab::Apps => ("connect.v2.apps", "connect.v2.apps_subtitle"),
            Tab::Browsers => ("connect.v2.browsers", "connect.v2.browsers_subtitle"),
            Tab::All => ("connect.apps.all", "connect.v2.apps_subtitle"),
        }
    }
}

type Redraw = Rc<dyn Fn()>;

/// The reference set's apps, from the iPad's own sample at the pin.
fn sample_apps() -> Option<ConnectApps> {
    let file = WordBook::default_root().join("../../ios/Tafs/Samples/connect-apps.json");
    ConnectApps::read(&std::fs::read(file).ok()?)
}

/// The reference set's connections (`Samples/grants.json`, kept as a fixture).
fn sample_grants() -> Vec<Grant> {
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/grants.json");
    std::fs::read(file)
        .ok()
        .and_then(|b| Grant::read_list(&b))
        .unwrap_or_default()
}

/// A screenshot's file: its `answer`.
fn file_part(path: &PathBuf, key: &str) -> Option<Vec<u8>> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    Some(v.get(key)?.to_string().into_bytes())
}

/// This computer's signed read of the account's grants (`grantsReadProof`), made as the iPad
/// sends it with Connect apps' reads: tafs cloud then says which tafs need an app.
/// None without a key, a tenant, or KIFF's name for this computer. Never logged.
fn proof(
    kept: &KeptSession,
    languages: &[&'static str],
    device: &Mutex<Option<String>>,
) -> Option<String> {
    let known = device.lock().ok()?.clone();
    let id = match known {
        Some(id) => id,
        None => {
            let id = crate::coach::this_device(kept, languages)?;
            if let Ok(mut d) = device.lock() {
                *d = Some(id.clone());
            }
            id
        }
    };
    crate::coach::proof(kept, &id)
}

/// `refreshConnections`: the account's connections from planque, read with this computer's
/// device key on planque's safe route (`GET …/grants`, as Account › Chrome and a taf's steps read
/// it), then the screen drawn again with them. Reading signs and grants nothing. Signed in with
/// KIFF only; a read that fails leaves the connections as they were, as the iPad's.
pub(crate) fn read_connections(
    ctx: &Rc<Ctx>,
    device: &Arc<Mutex<Option<String>>>,
    redraw: Rc<dyn Fn()>,
) {
    if let ConnectSource::File { path, .. } = &ctx.source {
        if let Some(grants) = file_part(path, "grants").and_then(|b| Grant::read_list(&b)) {
            *ctx.grants.borrow_mut() = grants;
        }
        return redraw();
    }
    let ConnectSource::Cloud {
        kept, languages, ..
    } = &ctx.source
    else {
        return;
    };
    let (kept, languages, device, ctx) =
        (kept.clone(), languages.clone(), device.clone(), ctx.clone());
    gtk::glib::spawn_future_local(async move {
        let read = gtk::gio::spawn_blocking(move || {
            let known = device.lock().ok()?.clone();
            let id = match known {
                Some(id) => id,
                None => {
                    let id = crate::coach::this_device(&kept, &languages)?;
                    if let Ok(mut d) = device.lock() {
                        *d = Some(id.clone());
                    }
                    id
                }
            };
            let a =
                crate::kiff::planque_safe(&kept, &id, &languages, tafs_core::planque::Safe::Grants)
                    .ok()?;
            (200..300)
                .contains(&a.status)
                .then(|| Grant::read_all(&a.body))
                .flatten()
        })
        .await
        .ok()
        .flatten();
        if let Some(grants) = read {
            *ctx.grants.borrow_mut() = grants;
            ctx.read.set(true);
            redraw();
        }
    });
}

/// `loadProfileWords`: KIFF's words for a connection's profile, read as the session and checked
/// against the profile shown (`tafs_core::profile_words::checked`); why not, in the iPad's words.
pub(crate) fn read_profile_words(
    w: &WordBook,
    token: &str,
    languages: &[&'static str],
    profile: &serde_json::Value,
) -> Result<tafs_core::profile_words::ProfileWords, String> {
    use tafs_core::profile_words::{body, checked, Failure};
    let not_read = |why: String| {
        w.get("connect.profile_words_not_read", &[("why", &why)])
            .unwrap_or(why)
    };
    let body = body(profile).ok_or_else(|| Failure::OtherProfile.words(w).unwrap_or_default())?;
    // Asked in the app's own language when KIFF knows it; a language KIFF refuses is asked again
    // in English, never drawn in English with a language on it.
    let lang = tafs_core::profile_words::lang(w.language());
    let ask = |lang: Option<&str>| {
        crate::kiff::profile_words(token, languages, lang, body.clone())
            .map_err(|e| not_read(e.words(w).unwrap_or_default()))
    };
    let mut a = ask(lang)?;
    if tafs_core::profile_words::ask_in_english(a.status, lang) {
        a = ask(None)?;
    }
    if !(200..300).contains(&a.status) {
        return Err(not_read(
            tafs_core::signin::refusal(&a, Some(w))
                .words(w)
                .unwrap_or_default(),
        ));
    }
    checked(&a.body, profile).map_err(|f| f.words(w).unwrap_or_default())
}

/// Reads a page from tafs cloud: why not, in the iPad's words, when it can't.
fn read_page(
    w: &WordBook,
    kept: &KeptSession,
    languages: &[&'static str],
    device: &Mutex<Option<String>>,
    p: &str,
    more: bool,
) -> Result<ConnectApps, String> {
    let why = |why: String| {
        let key = if more {
            "connect.more_apps_could_not_listed"
        } else {
            "connect.apps_not_read"
        };
        w.get(key, &[("why", &why)]).unwrap_or(why)
    };
    let proof = proof(kept, languages, device);
    let headers: Vec<(&str, &str)> = proof
        .as_deref()
        .map(|p| vec![(tafs_core::planque::HEADER, p)])
        .unwrap_or_default();
    let answer = crate::kiff::cloud_with(&kept.token, languages, p, &headers)
        .map_err(|e| why(e.words(w).unwrap_or_default()))?;
    if !(200..300).contains(&answer.status) {
        return Err(why(tafs_core::signin::refusal(&answer, Some(w))
            .words(w)
            .unwrap_or_default()));
    }
    ConnectApps::read(&answer.body)
        .ok_or_else(|| why(tafs_core::signin::plain_words(w, 200).unwrap_or_default()))
}

/// The page's two halves: the list, and beside it what was chosen in it, an app's connections or one connection's detail. In a narrow
/// window the chosen page covers the list, with a way back.
pub(crate) struct Screens {
    pub root: gtk::Box,
    list: RefCell<Option<gtk::Widget>>,
    detail: gtk::Stack,
    narrow: std::cell::Cell<bool>,
    chosen: std::cell::Cell<bool>,
    /// The row that opened the page, by its name: where the keyboard goes back to.
    from: RefCell<Option<String>>,
}

/// A row's name in the list, one for each thing it opens.
fn row_name(of: &str) -> String {
    format!("connect.row.{of}")
}

/// The row under `inside` that has the keyboard, by its name.
fn row_held(inside: &impl IsA<gtk::Widget>) -> Option<String> {
    let held = inside.as_ref().root()?.focus()?;
    let name = held.widget_name().to_string();
    (held.is_ancestor(inside) && name.starts_with("connect.row.")).then_some(name)
}

/// Gives the keyboard to the row of that name, where it still stands.
fn hold_row(inside: &gtk::Widget, name: &str) -> bool {
    if inside.widget_name() == name {
        return inside.grab_focus();
    }
    let mut c = inside.first_child();
    while let Some(w) = c {
        if hold_row(&w, name) {
            return true;
        }
        c = w.next_sibling();
    }
    false
}

/// The name of a paired Chrome's page: one for them all, since one is open.
const CHROME: &str = "chrome";

/// The list's width beside a chosen page, as drawn.
const LIST: i32 = 392;

impl Screens {
    fn new(w: &WordBook) -> Screens {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        let detail = gtk::Stack::new();
        detail.set_hexpand(true);
        let pick = text(
            &w.line("connect.v2.pick").unwrap_or_default(),
            15,
            400,
            &["tafs-dim"],
        );
        pick.set_halign(gtk::Align::Center);
        pick.set_valign(gtk::Align::Center);
        detail.add_named(&pick, Some("none"));
        Screens {
            root,
            list: RefCell::default(),
            detail,
            narrow: Default::default(),
            chosen: Default::default(),
            from: RefCell::default(),
        }
    }

    fn set_list(&self, list: &gtk::Widget) {
        self.root.append(list);
        self.root.append(&self.detail);
        *self.list.borrow_mut() = Some(list.clone());
        self.lay();
    }

    fn set_narrow(&self, narrow: bool) {
        self.narrow.set(narrow);
        self.lay();
    }

    fn lay(&self) {
        let (narrow, chosen) = (self.narrow.get(), self.chosen.get());
        if let Some(list) = &*self.list.borrow() {
            list.set_visible(!(narrow && chosen));
            list.set_hexpand(narrow);
            list.set_size_request(if narrow { -1 } else { LIST }, -1);
        }
        self.detail.set_visible(!narrow || chosen);
    }

    /// A chosen page's way back to the list: only where it covers the list.
    pub(crate) fn only_over_the_list(&self, back: &impl IsA<gtk::Widget>) {
        if let Some(list) = &*self.list.borrow() {
            list.bind_property("visible", back, "visible")
                .invert_boolean()
                .sync_create()
                .build();
        }
    }

    /// Shows `page` as `name`, replacing the one there.
    pub(crate) fn show(&self, name: &str, page: &gtk::Widget) {
        let row = self.list.borrow().as_ref().and_then(row_held);
        // Its page drawn anew, or a page further in: the keyboard was in the page, and stays there.
        let within = self
            .root
            .root()
            .and_then(|r| r.focus())
            .is_some_and(|f| f.is_ancestor(&self.detail));
        if let Some(old) = self.detail.child_by_name(name) {
            self.detail.remove(&old);
        }
        self.detail.add_named(page, Some(name));
        self.detail.set_visible_child_name(name);
        self.chosen.set(true);
        self.lay();
        // Over the list, the row that was pressed is out of sight: the page's first control has the keyboard then.
        if within || row.is_some() && self.narrow.get() {
            page.child_focus(gtk::DirectionType::TabForward);
        }
        if row.is_some() {
            *self.from.borrow_mut() = row;
        }
    }

    /// The page that stands beside the list, by its name.
    fn shown(&self) -> Option<String> {
        self.chosen
            .get()
            .then(|| self.detail.visible_child_name().map(String::from))
            .flatten()
    }

    pub(crate) fn back(&self, name: &str) {
        if name == "apps" {
            self.chosen.set(false);
            self.detail.set_visible_child_name("none");
            self.lay();
            if let (Some(list), Some(from)) = (&*self.list.borrow(), &*self.from.borrow()) {
                hold_row(list, from);
            }
        } else {
            self.detail.set_visible_child_name(name);
        }
    }
}

pub fn page(
    w: Rc<WordBook>,
    source: ConnectSource,
    open_coach: Rc<dyn Fn()>,
    pair_chrome: Option<(crate::chrome::ChromeSource, Rc<dyn Fn()>)>,
) -> gtk::Widget {
    let l = |k: &str| w.line(k).unwrap_or_default();
    // The account's connections, and the tafs they're for: the sample's in a screenshot.
    let (grants, holders) = match &source {
        ConnectSource::Sample {
            screenshot: true,
            tafs,
        } => (
            sample_grants(),
            SAMPLE_AGENTS
                .iter()
                .filter_map(|(agent, key)| {
                    tafs.iter()
                        .find(|(k, _)| k == key)
                        .map(|(_, name)| (agent.to_string(), name.clone()))
                })
                .collect(),
        ),
        ConnectSource::Cloud { holders, .. } => (vec![], holders.clone()),
        // A fixture's own connections, where it has some (`grants`), as this computer would have read them.
        ConnectSource::File { path, .. } => (
            file_part(path, "grants")
                .and_then(|b| Grant::read_list(&b))
                .unwrap_or_default(),
            vec![],
        ),
        _ => (vec![], vec![]),
    };
    let ctx = Rc::new(Ctx {
        w: w.clone(),
        source: source.clone(),
        read: std::cell::Cell::new(match &source {
            ConnectSource::Sample { .. } => true,
            ConnectSource::File { path, .. } => file_part(path, "grants").is_some(),
            _ => false,
        }),
        grants: RefCell::new(grants),
        holders,
        using: match &source {
            ConnectSource::Cloud { using, .. } => using.clone(),
            _ => vec![],
        },
        record: match &source {
            ConnectSource::Cloud { record, .. } => record.clone(),
            _ => vec![],
        },
        reread: RefCell::new(None),
        pair_chrome,
    });
    let device: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let screens = Rc::new(Screens::new(&w));

    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    // The title and what the tab is for, then the tabs, then the person's own, and under Discover the search over the rest.
    let head = gtk::Box::new(gtk::Orientation::Vertical, 2);
    head.append(&text(&l("connect.apps.title"), 26, 700, &["tafs-ink"]));
    let subtitle = text(&l(Tab::Apps.words().1), 14, 400, &["tafs-soft"]);
    head.append(&subtitle);
    column.append(&head);
    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tabs.add_css_class("tafs-segmented");
    tabs.set_homogeneous(true);
    column.append(&tabs);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    column.append(&list);
    let discover = section_header(&l("connect.apps.discover"));
    column.append(&discover);
    let search = gtk::SearchEntry::new();
    search.set_placeholder_text(Some(&l("connect.apps.search")));
    search.add_css_class("tafs-search");
    column.append(&search);
    let rest = gtk::Box::new(gtk::Orientation::Vertical, 10);
    column.append(&rest);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&crate::widgets::page_column(
        &column,
        crate::widgets::PageColumn::Reading,
    )));
    outer.append(&scroller);
    crate::widgets::ground(&outer);
    screens.set_list(outer.upcast_ref());

    let state = Rc::new(RefCell::new(State::default()));
    let draw: Rc<RefCell<Option<Redraw>>> = Rc::new(RefCell::new(None));
    let redraw: Redraw = {
        let draw = draw.clone();
        let list = column.downgrade();
        Rc::new(move || {
            let f = draw.borrow().clone();
            let held = list
                .upgrade()
                .and_then(|l| row_held(&l).map(|row| (l, row)));
            if let Some(f) = f {
                f();
            }
            if let Some((list, row)) = held {
                hold_row(list.upcast_ref(), &row);
            }
        })
    };
    // "Connect it for another taf" on an app's own page: filled below, by the way Connect goes.
    type Connects = Rc<dyn Fn(App, gtk::Widget)>;
    let another: Rc<RefCell<Option<Connects>>> = Rc::default();
    // An app's connections, over the list.
    let open_app: Rc<dyn Fn(App)> = {
        let (ctx, screens, state) = (ctx.clone(), screens.clone(), state.clone());
        let another = another.clone();
        let redraw_rows = redraw.clone();
        Rc::new(move |app: App| {
            let shown = app.clone();
            let removed = state
                .borrow()
                .apps
                .as_ref()
                .map(|a| a.removed_tafs.clone())
                .unwrap_or_default();
            let page = crate::connections::app_page(
                ctx.clone(),
                screens.clone(),
                app,
                removed,
                another.borrow().clone(),
            );
            screens.show("app", &page);
            state.borrow_mut().drawn = Some((Open::App(shown), ctx.standing()));
            redraw_rows();
        })
    };
    // Ask Coach for a taf that has the app: a new conversation with its first message in the box, not sent (`askCoachFirstMessage`).
    let ask_coach: Rc<dyn Fn(&App)> = {
        let (w, open_coach) = (w.clone(), open_coach.clone());
        Rc::new(move |app: &App| match ask_coach_first_message(&w, app) {
            Ok(first) if crate::coach_start::opens() => crate::coach_start::hand(&first),
            _ => open_coach(),
        })
    };
    // The page to connect an app (`desktop-2`): the taf first, the person's pick, then the way. The iPad starts the connection only to
    // approve it on its sheet behind Face ID. This computer can't approve, so it says so and starts nothing: a request left at planque
    // could never be approved from here.
    let connect_page: Rc<dyn Fn(App, bool)> = {
        let (ctx, screens, state) = (ctx.clone(), screens.clone(), state.clone());
        let (ask_coach, redraw) = (ask_coach.clone(), redraw.clone());
        Rc::new(move |app: App, picked: bool| {
            let tafs = connectable_for(ctx.source.connectable(), app.needed_by.as_deref());
            let does = crate::connect_app::Does {
                connect: {
                    let ctx = ctx.clone();
                    Rc::new(move |entry: String, taf: String, said: &gtk::Box| {
                        let act = Act::Connect { entry, taf };
                        crate::approval::refuse(&ctx.w, ctx.mode(), &act, said, ctx.again());
                    })
                },
                new_taf: {
                    let (ask_coach, app) = (ask_coach.clone(), app.clone());
                    Rc::new(move || ask_coach(&app))
                },
            };
            let page = crate::connections::connect_page(&ctx, &screens, &app, &tafs, does, picked);
            screens.show("connect", &page);
            state.borrow_mut().drawn = Some((Open::Connecting(app), ctx.standing()));
            redraw();
        })
    };
    // Connect: its page, where a taf that needs the app can be picked; Ask Coach where none does.
    let connect: Rc<dyn Fn(App, gtk::Widget)> = {
        let (ctx, connect_page) = (ctx.clone(), connect_page.clone());
        Rc::new(move |app: App, _: gtk::Widget| match route(&ctx, &app) {
            ConnectFor::Taf(_) | ConnectFor::Ask => connect_page(app, false),
            ConnectFor::AskCoach => ask_coach(&app),
            ConnectFor::NoTaf => {}
        })
    };
    *another.borrow_mut() = Some(connect.clone());
    // Reads the first page for what was typed, or the next page for the same search.
    let load: Rc<dyn Fn(Read)> = {
        let (w, ctx, state, redraw, device) = (
            w.clone(),
            ctx.clone(),
            state.clone(),
            redraw.clone(),
            device.clone(),
        );
        Rc::new(move |what: Read| {
            let more = what == Read::More;
            let (kept, languages) = match &ctx.source {
                ConnectSource::Cloud {
                    kept, languages, ..
                } => (kept.clone(), languages.clone()),
                ConnectSource::File { path, .. } => {
                    let mut s = state.borrow_mut();
                    if s.query.is_empty() {
                        s.apps = file_part(path, "answer").and_then(|b| ConnectApps::read(&b));
                    }
                    drop(s);
                    redraw();
                    return;
                }
                // The sample lists the reference set's apps, unsearched.
                ConnectSource::Sample {
                    screenshot: true, ..
                } => {
                    let mut s = state.borrow_mut();
                    if s.query.is_empty() {
                        s.apps = sample_apps();
                    }
                    drop(s);
                    redraw();
                    return;
                }
                _ => {
                    redraw();
                    return;
                }
            };
            let (request, p) = {
                let mut s = state.borrow_mut();
                if more {
                    let Some(shown) = &s.apps else { return };
                    let Some(cursor) = shown.next_cursor.clone() else {
                        return;
                    };
                    if s.loading_more {
                        return;
                    }
                    let p = path(&s.query, shown.provider.as_deref(), Some(&cursor));
                    s.loading_more = true;
                    (s.request, p)
                } else {
                    s.request += 1;
                    // A new search drops the last one's pages at once.
                    if what == Read::Search {
                        s.apps = None;
                        s.error = None;
                    }
                    (s.request, path(&s.query, None, None))
                }
            };
            let words = (*w).clone();
            let (state, redraw, device) = (state.clone(), redraw.clone(), device.clone());
            gtk::glib::spawn_future_local(async move {
                let read = gtk::gio::spawn_blocking(move || {
                    read_page(&words, &kept, &languages, &device, &p, more)
                })
                .await
                .unwrap_or_else(|_| Err(String::new()));
                {
                    let mut s = state.borrow_mut();
                    if more {
                        s.loading_more = false;
                    }
                    // Only the newest search's answer is kept.
                    if s.request != request {
                        return;
                    }
                    match read {
                        Ok(page) => match (&mut s.apps, more) {
                            (Some(shown), true) => shown.add(page),
                            _ => s.apps = Some(page),
                        },
                        // The rows that stand still stand: nothing is said over them of a look that nobody asked for.
                        Err(_) if what == Read::Again && s.apps.is_some() => {}
                        Err(e) => s.error = Some(e),
                    }
                }
                redraw();
            });
        })
    };
    let mut first: Option<gtk::ToggleButton> = None;
    // The tabs' buttons by their tab, for a screenshot's page.
    let browsers_tab: Rc<RefCell<Option<gtk::ToggleButton>>> = Rc::default();
    for tab in [Tab::Apps, Tab::Browsers, Tab::All] {
        let b = gtk::ToggleButton::with_label(&l(tab.words().0));
        b.add_css_class("segment");
        match &first {
            Some(f) => b.set_group(Some(f)),
            None => first = Some(b.clone()),
        }
        b.set_active(tab == Tab::Apps);
        let (state, redraw, subtitle) = (state.clone(), redraw.clone(), subtitle.clone());
        let line = l(tab.words().1);
        b.connect_toggled(move |b| {
            if b.is_active() {
                state.borrow_mut().tab = tab;
                subtitle.set_label(&line);
                redraw();
            }
        });
        tabs.append(&b);
        if tab == Tab::Browsers {
            *browsers_tab.borrow_mut() = Some(b);
        }
    }
    // As the person types, a moment after the last key (`search-changed` waits for it).
    {
        let (state, load) = (state.clone(), load.clone());
        search.connect_search_changed(move |e| {
            state.borrow_mut().query = e.text().to_string();
            load(Read::Search);
        });
    }
    // The paired Chromes, read as Account's page reads them, and again once one is unpaired.
    let read_chromes: Rc<dyn Fn()> = {
        let (w, ctx, state, redraw) = (w.clone(), ctx.clone(), state.clone(), redraw.clone());
        Rc::new(move || {
            let Some((source, _)) = ctx.pair_chrome.clone() else {
                return;
            };
            let words = (*w).clone();
            let (state, redraw) = (state.clone(), redraw.clone());
            gtk::glib::spawn_future_local(async move {
                let read =
                    gtk::gio::spawn_blocking(move || crate::chrome::paired(&words, &source)).await;
                if let Ok(Some(all)) = read {
                    state.borrow_mut().chromes = Some(all);
                    redraw();
                }
            });
        })
    };
    // The cloud browser's sites, and a paired Chrome: beside the list, as an app's page is.
    let open_sites: Rc<dyn Fn(Vec<CloudSite>)> = {
        let (ctx, screens, state, redraw) =
            (ctx.clone(), screens.clone(), state.clone(), redraw.clone());
        Rc::new(move |sites: Vec<CloudSite>| {
            let page = crate::connections::sites_page(&ctx, &screens, &sites);
            screens.show("sites", &page);
            state.borrow_mut().drawn = Some((Open::Sites(sites), ctx.standing()));
            redraw();
        })
    };
    let open_chrome: Rc<dyn Fn(Chrome)> = {
        let (ctx, screens, state, redraw) =
            (ctx.clone(), screens.clone(), state.clone(), redraw.clone());
        let read_chromes = read_chromes.clone();
        Rc::new(move |c: Chrome| {
            let page = crate::connections::chrome_page(&ctx, &screens, &c, &read_chromes);
            screens.show(CHROME, &page);
            state.borrow_mut().drawn = Some((Open::Chrome(c), ctx.standing()));
            redraw();
        })
    };
    let wanted = Rc::new(RefCell::new(WANTED.with(|w| w.borrow_mut().take())));
    *draw.borrow_mut() = Some(Rc::new({
        let wanted = wanted.clone();
        let (open_sites, open_chrome) = (open_sites.clone(), open_chrome.clone());
        let (discover_head, search, rest, screens) = (
            discover.clone(),
            search.clone(),
            rest.clone(),
            screens.clone(),
        );
        let (w, ctx, list, state, load, open_coach, connect, open_app) = (
            w.clone(),
            ctx.clone(),
            list.clone(),
            state.clone(),
            load.clone(),
            open_coach.clone(),
            connect.clone(),
            open_app.clone(),
        );
        move || {
            for b in [&list, &rest] {
                while let Some(c) = b.first_child() {
                    b.remove(&c);
                }
            }
            let s = state.borrow();
            let apps_too = s.tab != Tab::Browsers;
            for x in [
                discover_head.upcast_ref::<gtk::Widget>(),
                search.upcast_ref(),
                rest.upcast_ref(),
            ] {
                x.set_visible(apps_too);
            }
            let l = |k: &str| w.line(k).unwrap_or_default();
            if let Some(why) = &s.error {
                list.append(&text(why, 14, 400, &["tafs-no"]));
            }
            let Some(apps) = &s.apps else {
                if s.error.is_none() {
                    let spinner = gtk::Spinner::new();
                    spinner.start();
                    spinner.set_halign(gtk::Align::Center);
                    spinner.set_margin_top(24);
                    list.append(&spinner);
                }
                return;
            };
            // A Sign in again that was pressed elsewhere: the app's connections, taf by taf, once both are read. An app that isn't
            // found leaves its person on this list, which says each app that's signed out.
            if ctx.read.get() {
                let app = wanted.borrow_mut().take().and_then(|place| {
                    let grants = ctx.grants.borrow();
                    tafs_core::sign_in_again::app_at(&apps.apps, &grants, &place).cloned()
                });
                if let Some(app) = app {
                    let open_app = open_app.clone();
                    gtk::glib::timeout_add_local_once(std::time::Duration::ZERO, move || {
                        open_app(app)
                    });
                }
            }
            let removed: std::collections::BTreeSet<String> =
                apps.removed_tafs.iter().map(|t| t.agent.clone()).collect();
            let row_for = |app: &App| {
                let used = ctx.used_here(app, &removed);
                // Signed out, with a taf's own connection to sign in again, or not known yet.
                let out = app.needs_reconnect()
                    && (!ctx.read.get()
                        || tafs_core::sign_in_again::signed_out(
                            app,
                            &ctx.grants.borrow(),
                            &removed,
                        ));
                // Then its row opens its connections, as every app's of the person's own does.
                let connect: Rc<dyn Fn(App, gtk::Widget)> = if out {
                    let open_app = open_app.clone();
                    Rc::new(move |app, _| open_app(app))
                } else {
                    connect.clone()
                };
                let chosen = screens
                    .shown()
                    .is_some_and(|n| n == "app" || n == "connection" || n == "connect")
                    && s.drawn
                        .as_ref()
                        .and_then(|(o, _)| o.app())
                        .is_some_and(|a| a.key() == app.key());
                row(&ctx, app, &used, chosen, &connect, &open_app)
            };
            // The page beside the list says what was read last, whichever page it is: drawn anew where that changed, and only then.
            let shown = screens.shown();
            let page = s.drawn.as_ref().filter(|(open, _)| {
                shown.as_deref()
                    == Some(match open {
                        Open::App(_) => "app",
                        Open::Connecting(_) => "connect",
                        Open::Sites(_) => "sites",
                        Open::Chrome(_) => CHROME,
                    })
            });
            if let Some((open, stood)) = page {
                let last = Last {
                    apps,
                    searched: !s.query.is_empty(),
                    chromes: s.chromes.as_deref(),
                    moved: ctx.standing() != *stood,
                };
                let now = tafs_core::connect_open::then(open, &last);
                let stays = now == Then::Stays;
                let (open_app, open_sites, open_chrome, screens) = (
                    open_app.clone(),
                    open_sites.clone(),
                    open_chrome.clone(),
                    screens.clone(),
                );
                let turn = move || match now {
                    Then::Stays => {}
                    Then::Goes => screens.back("apps"),
                    Then::Anew(page) => match *page {
                        Open::App(a) => open_app(a),
                        Open::Sites(sites) => open_sites(sites),
                        Open::Chrome(c) => open_chrome(c),
                        Open::Connecting(_) => {}
                    },
                };
                if !stays {
                    gtk::glib::timeout_add_local_once(std::time::Duration::ZERO, turn);
                }
            }
            let (yours, discover) = split(&apps.apps);
            let browsers = s.tab != Tab::Apps;
            let ways: Vec<gtk::Widget> = if browsers {
                apps.ways
                    .iter()
                    .filter(|way| theirs(way, apps.cloud_sites.is_some(), s.has_chromes()))
                    .flat_map(|way| {
                        // Each paired Chrome by its own name; until planque said them, the one line that tafs cloud has.
                        if way.way == "chrome" && s.has_chromes() {
                            let shown = screens.shown().as_deref() == Some(CHROME);
                            return s
                                .chromes
                                .iter()
                                .flatten()
                                .map(|c| {
                                    let chosen = shown
                                        && matches!(&s.drawn, Some((Open::Chrome(o), _)) if o.id == c.id);
                                    chrome_line(&ctx, c, chosen, &open_chrome)
                                })
                                .collect::<Vec<_>>();
                        }
                        browser_row(&ctx, way, apps.cloud_sites.as_deref(), &screens, &open_sites)
                            .into_iter()
                            .collect()
                    })
                    .collect()
            } else {
                vec![]
            };
            let own = if apps_too { yours.as_slice() } else { &[] };
            if !own.is_empty() || !ways.is_empty() {
                list.append(&section_header(&l("connect.apps.yours")));
                let group = group();
                let rows = own.iter().map(|a| row_for(a)).chain(ways);
                for (i, r) in rows.enumerate() {
                    if i > 0 {
                        group.append(&separator());
                    }
                    group.append(&r);
                }
                list.append(&group);
            }
            if browsers {
                let adds: Vec<gtk::Widget> = apps
                    .ways
                    .iter()
                    .filter_map(|way| {
                        let has = theirs(way, apps.cloud_sites.is_some(), s.has_chromes());
                        add_row(&ctx, way, has, &open_coach)
                    })
                    .collect();
                if !adds.is_empty() {
                    list.append(&section_header(&l("door.add_short")));
                    let group = group();
                    for (i, r) in adds.iter().enumerate() {
                        if i > 0 {
                            group.append(&separator());
                        }
                        group.append(r);
                    }
                    list.append(&group);
                }
            }
            if !apps_too {
                return;
            }
            discover_head.set_visible(!discover.is_empty() || !s.query.is_empty());
            let list = &rest;
            if !discover.is_empty() {
                let group = group();
                let mut first = true;
                // Why apps connect through Coach: said once over the apps to connect.
                if says_why_through_coach(discover.len(), false, &s.query) {
                    let why = text(&l("connect.apps.why_through_coach"), 13, 400, &["tafs-dim"]);
                    why.set_margin_top(14);
                    why.set_margin_bottom(14);
                    group.append(&why);
                    first = false;
                }
                // Connecting needs a taf: said over the apps to connect, never over Yours.
                if says_make_a_taf(discover.len(), false, ctx.source.connectable().len()) {
                    let note = text(
                        &l("connect.apps_connect_taf_make_one"),
                        13,
                        400,
                        &["tafs-dim"],
                    );
                    note.set_margin_top(14);
                    note.set_margin_bottom(14);
                    group.append(&note);
                    first = false;
                }
                for app in &discover {
                    if !first {
                        group.append(&separator());
                    }
                    first = false;
                    group.append(&row_for(app));
                }
                list.append(&group);
            }
            if apps.next_cursor.is_some() {
                let more = gtk::Button::with_label(&if s.loading_more {
                    l("common.loading")
                } else {
                    l("connect.more_apps")
                });
                more.add_css_class("tafs-list-button");
                if let Some(label) = more.child() {
                    label.set_halign(gtk::Align::Start);
                }
                more.set_sensitive(!s.loading_more);
                let load = load.clone();
                more.connect_clicked(move |_| load(Read::More));
                list.append(&more);
            }
            if apps.by_key {
                // An app nobody listed goes to Coach.
                let coach = gtk::Button::with_label(&l("connect.apps.not_listed"));
                coach.add_css_class("tafs-list-button");
                if let Some(label) = coach.child() {
                    label.set_halign(gtk::Align::Start);
                }
                let open_coach = open_coach.clone();
                coach.connect_clicked(move |_| open_coach());
                list.append(&coach);
            }
        }
    }));
    redraw();
    load(Read::Search);
    read_connections(&ctx, &device, redraw.clone());
    read_chromes();
    *ctx.reread.borrow_mut() = {
        let (weak, device, redraw) = (Rc::downgrade(&ctx), device.clone(), redraw.clone());
        let (list, chromes) = (Rc::downgrade(&load), Rc::downgrade(&read_chromes));
        Some(Rc::new(move || {
            // All that an open page is drawn from: an act that went shows on it, whichever page it is.
            if let Some(ctx) = weak.upgrade() {
                read_connections(&ctx, &device, redraw.clone());
            }
            if let Some(load) = list.upgrade() {
                load(Read::Again);
            }
            if let Some(read_chromes) = chromes.upgrade() {
                read_chromes();
            }
        }))
    };
    #[cfg(test)]
    watch_tests::AGAIN.with(|a| *a.borrow_mut() = Some(ctx.again()));
    // A screenshot's page, once the list is read.
    if let Some(open) = OPEN.with(|o| o.take()) {
        let apps = state.borrow().apps.clone();
        if let Some(apps) = apps {
            match open {
                // `-screen connect-app`: the app with the most connections, the first of equals.
                "connect-app" | "connect-connection" | "connect-remove" => {
                    let mut best: Option<&App> = None;
                    for a in &apps.apps {
                        let grants = ctx.grants.borrow();
                        let n = connections_of(a, &grants).len();
                        if best.is_none_or(|b| n > connections_of(b, &grants).len()) {
                            best = Some(a);
                        }
                    }
                    if let Some(app) = best.cloned() {
                        crate::connections::OPEN.with(|o| o.set(Some(open)));
                        open_app(app);
                    }
                }
                // `connect-sites`: Browsers, with the cloud browser's sites beside it.
                "connect-sites" => {
                    if let Some(b) = &*browsers_tab.borrow() {
                        b.set_active(true);
                    }
                    if let Some(sites) = apps.cloud_sites {
                        open_sites(sites);
                    }
                }
                // `connect-chrome`: Browsers, with the first paired Chrome's page beside it.
                "connect-chrome" => {
                    if let Some(b) = &*browsers_tab.borrow() {
                        b.set_active(true);
                    }
                    let chromes = ctx
                        .pair_chrome
                        .as_ref()
                        .and_then(|(source, _)| crate::chrome::paired(&w, source))
                        .unwrap_or_default();
                    state.borrow_mut().chromes = Some(chromes.clone());
                    if let Some(c) = chromes.into_iter().next() {
                        open_chrome(c);
                    }
                }
                "connect-which-taf" | "connect-approve" => {
                    let asks = apps
                        .apps
                        .iter()
                        .find(|a| route(&ctx, a) == ConnectFor::Ask)
                        .cloned();
                    if let Some(app) = asks {
                        connect_page(app, open == "connect-approve");
                    }
                }
                _ => {}
            }
        }
    }
    // Where the list and a page don't fit beside each other, one covers the other, as on an iPhone.
    let least = f64::from(LIST) + 360.0;
    let bin = adw::BreakpointBin::new();
    bin.set_size_request(320, 240);
    bin.set_child(Some(&screens.root));
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        least,
        adw::LengthUnit::Px,
    ));
    for (over, is) in [(true, "apply"), (false, "unapply")] {
        let screens = screens.clone();
        let lay = move |_: &adw::Breakpoint| screens.set_narrow(over);
        if is == "apply" {
            narrow.connect_apply(lay);
        } else {
            narrow.connect_unapply(lay);
        }
    }
    bin.add_breakpoint(narrow);
    bin.upcast()
}

/// Whom an app's Connect is for (`route`): never a taf the list was opened from, as Connect apps
/// here is always the sidebar's.
fn route(ctx: &Ctx, app: &App) -> ConnectFor {
    let tafs: Vec<String> = connectable_for(ctx.source.connectable(), app.needed_by.as_deref())
        .into_iter()
        .map(|t| t.id)
        .collect();
    connect_for(None, &tafs, app.needed_by.is_some())
}

/// A section's header, as the iPad's inset list draws it: 17 semibold, soft, inset.
pub(crate) fn section_header(words: &str) -> gtk::Label {
    let h = one_line(words, 17, 600, &["tafs-soft"]);
    h.set_margin_start(12);
    h.set_margin_top(10);
    h
}

/// Whether a way is the person's already: the cloud browser once a taf uses it on a site, Chrome once one is paired.
fn theirs(way: &tafs_core::browser_ways::Way, has_sites: bool, has_chromes: bool) -> bool {
    match way.way.as_str() {
        "cloud" => has_sites,
        _ => has_chromes || way.paired == Some(true),
    }
}

/// A browser to add, as drawn (`desktop-3`): Chrome is paired on the phone, and the press says where there; the cloud browser is asked of
/// Coach, for a taf. One that isn't offered on this account says tafs cloud's reason in the button's place. None where there's nothing to
/// add: the cloud browser that's theirs already.
fn add_row(
    ctx: &Rc<Ctx>,
    way: &tafs_core::browser_ways::Way,
    has: bool,
    open_coach: &Rc<dyn Fn()>,
) -> Option<gtk::Widget> {
    let cloud = way.way == "cloud";
    if has && (cloud || ctx.pair_chrome.is_none()) {
        return None;
    }
    let l = |k: &str| ctx.w.line(k).unwrap_or_default();
    let row = gtk::Box::new(gtk::Orientation::Vertical, 4);
    row.set_margin_top(12);
    row.set_margin_bottom(12);
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_widget_name(&format!("connect.way.{}", way.way));
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    let letters = tafs_core::browser_ways::initials(&way.title);
    h.append(&crate::cloud_sites::tile(&letters, 32));
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    v.append(&text(&way.title, 16, 500, &["tafs-ink"]));
    let line = if !cloud && has {
        l("connect.v2.add_another")
    } else {
        way.line.clone()
    };
    v.append(&text(&line, 13, 400, &["tafs-soft"]));
    h.append(&v);
    row.append(&h);
    let button = |words: &str, name: &str| {
        let b = crate::widgets::outline(words);
        b.set_hexpand(false);
        b.set_valign(gtk::Align::Center);
        b.set_widget_name(name);
        b
    };
    if let Some(reason) = way.not_offered() {
        let said = text(reason, 13, 600, &["tafs-soft"]);
        said.set_widget_name(&format!("connect.way.reason.{}", way.way));
        row.append(&said);
    } else if cloud {
        let b = button(&l("connect.v2.use_it"), "connect.way.use_cloud");
        let open_coach = open_coach.clone();
        b.connect_clicked(move |_| open_coach());
        h.append(&b);
    } else if let Some((source, _)) = &ctx.pair_chrome {
        let b = button(&l("connect.v2.pair_on_phone"), "connect.way.pair_chrome");
        let path = text(&l("connect.v2.pair_path"), 13, 400, &["tafs-soft"]);
        path.set_visible(false);
        {
            let path = path.clone();
            b.connect_clicked(move |_| path.set_visible(true));
        }
        crate::chrome::show_when_offered(ctx.w.clone(), source.clone(), b.upcast_ref());
        h.append(&b);
        row.append(&path);
    }
    Some(row.upcast())
}

/// The inset list's group: a white panel with corners of 18.
pub(crate) fn group() -> gtk::Box {
    let g = gtk::Box::new(gtk::Orientation::Vertical, 0);
    g.add_css_class("tafs-group");
    g
}

pub(crate) fn separator() -> gtk::Separator {
    let s = gtk::Separator::new(gtk::Orientation::Horizontal);
    s.add_css_class("tafs-line");
    s
}

/// A row of the list: one thing to press, its name over the one line that says where it stands.
fn pressed_row(
    start: Option<gtk::Widget>,
    name: &str,
    line: &str,
    needs: bool,
    chosen: bool,
) -> gtk::Button {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    if let Some(start) = start {
        h.append(&start);
    }
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_hexpand(true);
    v.set_valign(gtk::Align::Center);
    v.append(&one_line(name, 16, 500, &["tafs-ink"]));
    let said = text(
        line,
        13,
        400,
        &[if needs { "tafs-no" } else { "tafs-soft" }],
    );
    said.set_lines(2);
    said.set_ellipsize(gtk::pango::EllipsizeMode::End);
    v.append(&said);
    h.append(&v);
    let c = symbol("go-next-symbolic", 13);
    c.add_css_class("tafs-dim");
    c.set_valign(gtk::Align::Center);
    h.append(&c);
    let b = gtk::Button::new();
    b.set_child(Some(&h));
    b.add_css_class("tafs-list-row");
    if chosen {
        b.add_css_class("chosen");
    }
    b.update_property(&[gtk::accessible::Property::Label(&format!("{name}, {line}"))]);
    b
}

/// One app: the person's own opens its page; one to connect asks whom it's for, or goes to Coach; one not set up yet rests.
fn row(
    ctx: &Ctx,
    app: &App,
    used_here: &[String],
    chosen: bool,
    connect: &Rc<dyn Fn(App, gtk::Widget)>,
    open_app: &Rc<dyn Fn(App)>,
) -> gtk::Widget {
    let (line, needs) = Row::new(&ctx.w, app, used_here)
        .map(|r| r.under_name(app))
        .unwrap_or_default();
    let b = pressed_row(
        Some(crate::cloud_sites::app_mark(app, 32)),
        app.display_name(),
        &line,
        needs,
        chosen,
    );
    b.set_widget_name(&row_name(app.key()));
    let opens = app.yours() || opens_connections(app, &ctx.grants.borrow());
    b.set_sensitive(opens || !(app.needs_setup() || route(ctx, app) == ConnectFor::NoTaf));
    let (connect, open_app, app) = (connect.clone(), open_app.clone(), app.clone());
    b.connect_clicked(move |b| {
        if opens {
            open_app(app.clone());
        } else {
            connect(app.clone(), b.clone().upcast());
        }
    });
    b.upcast()
}

/// A paired Chrome by its computer's name: its page has its tafs, Unpair, and the way to pair another.
fn chrome_line(ctx: &Rc<Ctx>, c: &Chrome, chosen: bool, open: &Rc<dyn Fn(Chrome)>) -> gtk::Widget {
    let letter = tafs_core::sidebar::initial(&c.name);
    let b = pressed_row(
        Some(crate::cloud_sites::tile(&letter, 32).upcast()),
        &c.name,
        &crate::paired_chrome::line(ctx, c),
        false,
        chosen,
    );
    b.set_widget_name(&row_name(&format!("chrome:{}", c.id)));
    let (c, open) = (c.clone(), open.clone());
    b.connect_clicked(move |_| open(c.clone()));
    b.upcast()
}

/// A browser of the person's own: the cloud browser opens its sites, a paired Chrome that
/// planque didn't list its page in Account.
fn browser_row(
    ctx: &Rc<Ctx>,
    way: &tafs_core::browser_ways::Way,
    sites: Option<&[CloudSite]>,
    screens: &Rc<Screens>,
    open: &Rc<dyn Fn(Vec<CloudSite>)>,
) -> Option<gtk::Widget> {
    let w = &ctx.w;
    let tile = |s: &str| Some(crate::cloud_sites::tile(s, 32).upcast::<gtk::Widget>());
    if let (true, Some(sites)) = (way.way == "cloud", sites) {
        let needs = sites.iter().find_map(|s| s.needs.clone());
        let line = needs.clone().unwrap_or_else(|| {
            w.count("connect.v2.site_count", sites.len() as i64, &[])
                .unwrap_or_default()
        });
        let chosen = screens.shown().as_deref() == Some("sites");
        let b = pressed_row(
            tile(&tafs_core::browser_ways::initials(&way.title)),
            &way.title,
            &line,
            needs.is_some(),
            chosen,
        );
        b.set_widget_name(&row_name("sites"));
        let (sites, open) = (sites.to_vec(), open.clone());
        b.connect_clicked(move |_| open(sites.clone()));
        return Some(b.upcast());
    }
    if let (true, Some((_, open))) = (way.paired == Some(true), &ctx.pair_chrome) {
        let line = way.status.as_deref().unwrap_or(&way.line);
        let b = pressed_row(
            tile(&tafs_core::browser_ways::initials(&way.title)),
            &way.title,
            line,
            false,
            false,
        );
        b.set_widget_name(&row_name("chrome"));
        let open = open.clone();
        b.connect_clicked(move |_| open());
        return Some(b.upcast());
    }
    None
}

#[cfg(test)]
mod watch_tests {
    /// The app's code before its test module, so a test's own mention never counts. The cut is at
    /// the top-level `#[cfg(test)] mod`, never at the first `#[cfg(test)]`: an indented test-only
    /// helper earlier in a file (`security_key.rs`'s `held_bytes`) would hide the code after it.
    fn code(path: &std::path::Path) -> String {
        let source = std::fs::read_to_string(path).unwrap();
        source
            .split("\n#[cfg(test)]\nmod ")
            .next()
            .unwrap_or_default()
            .to_string()
    }

    /// Attack: "Sign in again", from the brief, from Needs you or from here, ends on a page with nothing on it, or starts a second
    /// connection beside the one that's out.
    #[test]
    fn sign_in_again_ends_on_the_apps_own_connections() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let (brief, needs) = (code(&src.join("brief.rs")), code(&src.join("needs_you.rs")));
        for (file, code) in [("brief", &brief), ("needs you", &needs)] {
            let at = code.find("crate::connect::open_at(").expect(file);
            let next = code[at..].find("Selection::ConnectApps)").expect(file);
            assert!(next < 120, "{file}: the place, then the page");
        }
        let page = code(&src.join("connect.rs"));
        // Taken as the page opens, so it's never kept for another day; and used once both are read.
        assert_eq!(
            page.matches("WANTED.with(|w| w.borrow_mut().take())")
                .count(),
            1
        );
        let used = page.find("wanted.borrow_mut().take()").unwrap();
        assert!(page[..used].ends_with("if ctx.read.get() {\n                let app = "));
        assert!(page.contains("let connect: Rc<dyn Fn(App, gtk::Widget)> = if out {"));
        assert!(tafs_core::ran_out::HOME_CAN.contains("reconnect"));
    }

    /// Attack: Connect apps opens on a page of websites, and the apps lie screens below them; or a search field stands over browsers.
    #[test]
    fn it_opens_on_apps_and_browsers_stand_apart() {
        assert!(super::Tab::default() == super::Tab::Apps);
        let code = code(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/connect.rs"));
        assert!(code.contains("let browsers = s.tab != Tab::Apps;"));
        assert!(code.contains("let apps_too = s.tab != Tab::Browsers;"));
        // Every row is a button: met by Tab and pressed by the keyboard, the whole of it.
        assert!(!code.contains("GestureClick"));
    }

    /// Attack: Enter on a row draws the list anew, and the keyboard is on nothing, or on the sidebar's first row.
    #[test]
    fn every_row_can_be_found_again_by_the_keyboard() {
        let code = code(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/connect.rs"));
        let made = code.matches("= pressed_row(").count();
        assert_eq!(
            (made, code.matches("b.set_widget_name(&row_name(").count()),
            (4, 4)
        );
        let show =
            &code[code.find("pub(crate) fn show(").unwrap()..code.find("fn shown(").unwrap()];
        assert!(show.find("row_held").unwrap() < show.find("self.lay()").unwrap());
        assert!(code.contains("hold_row(list, from);"));
        assert!(code.contains("hold_row(list.upcast_ref(), &row);"));
    }

    /// Attack: a browser that's nobody's yet stands under Yours, or a button to add one does nothing.
    #[test]
    fn a_browser_to_add_stands_under_add_and_its_button_answers() {
        let way = |way: &str, paired| tafs_core::browser_ways::Way {
            way: way.into(),
            title: "T".into(),
            line: "L".into(),
            facts: vec![],
            status: None,
            available: None,
            paired,
            reason: None,
        };
        assert!(!super::theirs(&way("cloud", None), false, true));
        assert!(super::theirs(&way("cloud", None), true, false));
        assert!(!super::theirs(&way("chrome", Some(false)), true, false));
        assert!(!super::theirs(&way("chrome", None), true, false));
        assert!(super::theirs(&way("chrome", Some(true)), false, false));
        assert!(super::theirs(&way("chrome", None), false, true));
        let code = code(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/connect.rs"));
        let row = &code
            [code.find("fn add_row(").unwrap()..code.find("/// The inset list's group").unwrap()];
        assert!(row.contains("b.connect_clicked(move |_| open_coach());"));
        assert!(row.contains("b.connect_clicked(move |_| path.set_visible(true));"));
        assert_eq!(
            row.matches("= button(").count(),
            row.matches("b.connect_clicked(").count()
        );
    }

    thread_local! {
        /// What an act that went calls, of the page made last.
        pub(super) static AGAIN: std::cell::RefCell<Option<crate::approval::Then>> = const { std::cell::RefCell::new(None) };
    }

    /// How many widgets under `w` have that name.
    fn named(w: &gtk::Widget, name: &str) -> usize {
        use gtk::prelude::*;
        let mut n = usize::from(w.widget_name() == name);
        let mut c = w.first_child();
        while let Some(child) = c {
            n += named(&child, name);
            c = child.next_sibling();
        }
        n
    }

    /// Runs the main loop until it's so, for ten seconds at most.
    fn until(so: impl Fn() -> bool) -> bool {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !so() && std::time::Instant::now() < end {
            gtk::glib::MainContext::default().iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        so()
    }

    /// Attack: Remove access went, and the page has the connection again, "Working", from the list that was read before; one that's signed
    /// in again goes on asking; a taf stays on a paired Chrome's page. In a window, on files that change as the servers would.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn what_an_act_ended_is_gone_from_the_open_page() {
        use gtk::prelude::*;
        use serde_json::{json, Value};
        use std::rc::Rc;
        adw::init().unwrap();
        let fixture =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/connect-by-taf.json");
        let mut said: Value = serde_json::from_slice(&std::fs::read(fixture).unwrap()).unwrap();
        // Its Gmail alone, so the page that opens is known.
        let gmail = said["answer"]["apps"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == "Gmail")
            .unwrap()
            .clone();
        said["answer"]["apps"] = json!([gmail]);
        let dir = tempdir();
        let (list, chromes) = (dir.join("list.json"), dir.join("chromes.json"));
        let write = |to: &std::path::Path, v: &Value| std::fs::write(to, v.to_string()).unwrap();
        write(&list, &said);
        let one = |g: &str| json!({"grant": g, "name": g, "sites": ["a.example"]});
        let paired = |all: Value| json!({"answer": {"chromes": [{"chrome_id": "c1", "name": "Work", "connections": all}]}});
        write(&chromes, &paired(json!([one("grt_01"), one("grt_02")])));
        let page = |open: &'static str| {
            super::OPEN.with(|o| o.set(Some(open)));
            let w = Rc::new(
                tafs_core::words::WordBook::load(&tafs_core::words::WordBook::default_root(), "en")
                    .unwrap(),
            );
            let source = super::ConnectSource::File {
                path: list.clone(),
                connectable: vec![],
                manages: true,
            };
            let pair: (crate::chrome::ChromeSource, Rc<dyn Fn()>) = (
                crate::chrome::ChromeSource::File(chromes.clone()),
                Rc::new(|| {}),
            );
            let page = super::page(w, source, Rc::new(|| {}), Some(pair));
            let window = gtk::Window::new();
            window.set_default_size(1100, 700);
            window.set_child(Some(&page));
            window.present();
            (window, page)
        };
        let again = || AGAIN.with(|a| a.borrow().clone()).unwrap()();

        let (window, app) = page("connect-app");
        let (remove, sign_in) = ("connect.remove-access", "connect.sign-in-again");
        let held = said["answer"]["apps"][0]["connections"]
            .as_array()
            .unwrap()
            .clone();
        let asking = held.iter().filter(|c| c["needs_you"] == true).count();
        assert!(held.len() > 1 && asking > 0);
        assert!(until(
            || named(&app, remove) == held.len() && named(&app, sign_in) == asking
        ));
        // Signed in again: the server says so, and the button goes.
        for c in said["answer"]["apps"][0]["connections"]
            .as_array_mut()
            .unwrap()
        {
            c["needs_you"] = json!(false);
        }
        write(&list, &said);
        again();
        assert!(until(|| named(&app, sign_in) == 0), "it goes on asking");
        assert_eq!(named(&app, remove), held.len());
        // Removed, and the server's list still names it: this computer's own read is enough.
        let gone = held[0]["grant"].clone();
        for g in said["grants"].as_array_mut().unwrap() {
            if g["id"] == gone {
                g["status"] = json!("disconnected");
            }
        }
        write(&list, &said);
        again();
        assert!(
            until(|| named(&app, remove) == held.len() - 1),
            "it's there again"
        );
        // And where only the server's list says it.
        said["answer"]["apps"][0]["connections"] = json!([]);
        write(&list, &said);
        again();
        assert!(until(|| named(&app, remove) == 0));
        window.destroy();

        let (window, chrome) = page("connect-chrome");
        let remove = "connect.chrome.remove-access";
        assert!(until(|| named(&chrome, remove) == 2));
        write(&chromes, &paired(json!([one("grt_02")])));
        again();
        assert!(until(|| named(&chrome, remove) == 1), "its taf stays");
        write(&chromes, &json!({"answer": {"chromes": []}}));
        again();
        assert!(
            until(|| named(&chrome, "connect.chrome.unpair") == 0
                || !shows(&chrome, "connect.chrome.unpair")),
            "its page stays"
        );
        window.destroy();
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn shows(w: &gtk::Widget, name: &str) -> bool {
        use gtk::prelude::*;
        if w.widget_name() == name {
            return w.is_mapped();
        }
        let mut c = w.first_child();
        while let Some(child) = c {
            if shows(&child, name) {
                return true;
            }
            c = child.next_sibling();
        }
        false
    }

    fn tempdir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tafs-connect-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Attack: an act that went reads this computer's connections alone, and the page is drawn anew from the old list.
    #[test]
    fn an_act_that_went_reads_all_that_a_page_is_drawn_from() {
        let code = code(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/connect.rs"));
        let at = code.find("*ctx.reread.borrow_mut() = {").unwrap();
        let reread = &code[at..at + code[at..].find("\n    };\n").unwrap()];
        for read in ["read_connections(", "load(Read::Again)", "read_chromes()"] {
            assert_eq!(reread.matches(read).count(), 1, "{read}");
        }
        // Every page that opens says what it was drawn from.
        assert_eq!(
            code.matches("screens.show(").count(),
            code.matches(".drawn = Some((Open::").count()
        );
    }

    /// Attack: Sign in again under the site itself, for a taf whose sign-in works; or a press that says nothing where it can't be done.
    #[test]
    fn a_site_asks_only_under_the_taf_that_needs_it() {
        let code =
            code(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/cloud_sites.rs"));
        let asks = code.find("for t in s.signed_out() {").unwrap();
        let sign_in = code.find("connect.site.sign-in").unwrap();
        assert!(asks < sign_in);
        assert_eq!(code.matches("connect_clicked(").count(), 1);
        assert!(code[sign_in..]
            .contains("crate::approval::cant_here(&w, &refused, \"connect.apps.title\")"));
    }

    /// planque's watch (`POST …/grants/{id}/watch`, then its `/browser/watch/{token}/frame`) is a
    /// routine route: this computer never signs it with its device key, nor asks for a frame.
    #[test]
    fn nothing_here_starts_or_reads_a_watch() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for dir in ["tafs-app/src", "tafs-core/src"] {
            let mut stack = vec![root.join(dir)];
            while let Some(d) = stack.pop() {
                for entry in std::fs::read_dir(&d).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path.extension().is_some_and(|e| e == "rs") {
                        let code = code(&path);
                        // tafs cloud's `/v1/watch/days` is the wrist's, and stays.
                        for asked in ["/watch\"", "browser/watch", "Safe::Watch"] {
                            assert!(!code.contains(asked), "{}: {asked}", path.display());
                        }
                    }
                }
            }
        }
    }
}
