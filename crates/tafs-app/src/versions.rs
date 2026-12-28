//! A taf's versions and its trial (`VersionsPanel`, `TrialStartSheet`, `TrialScreen`): the link
//! under a tafs cloud taf's name ("Version 2 · live", and "Trying v3 · Resume" while a trial is
//! open), the versions in a sheet, newest first, and the open trial in a sheet of its own, with
//! its own chat (`tafs-core/versions.rs`). What the phone signs is drawn up to the signature, and
//! goes from here with this computer's security key, or is asked of the phone (`ask_phone`):
//! - Install this version and Finish, for a version with no Card draft: the switch begun as the
//!   session, then the key approves `POST …/live` and `{}` (`Act::InstallVersion`). A version that
//!   brings a Card still says this computer can't approve, and its switch isn't begun.
//! - Start trying and a trial's Install: the key approves KIFF's confirm of the trial Card's draft
//!   (`Act::ConfirmDraft`), and tafs cloud's own calls go as the session. A version with no Card of
//!   its own to try (tafs cloud's `cardless`) starts with no key and nothing in KIFF, and its
//!   Install is the key's approval of `POST …/trial/install` and `{}` (`Act::InstallTrial`).
//! - Go back: KIFF's trial Card ended with the key (none for a trial with no Card), then tafs
//!   cloud's trial ended as the session.
//!
//! Without a key two stand disabled and say why (`ApprovalNotice`), since no phone draws them yet: Start trying, and the Install
//! of a trial with no Card of its own. Cancelling a switch, and chatting with the trial, are sent.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use tafs_core::drafts::CardShown;
use tafs_core::sidebar::Mode;
use tafs_core::signed::Act;
use tafs_core::versions::{self, Offers, OpenTrial, Version, VersionState};
use tafs_core::words::WordBook;

use crate::taf_chat::ChatSource;
use crate::widgets::{eyebrow, outline, panel, symbol, text};

thread_local! {
    /// `--versions answer.json` and `--trial answer.json`: tafs cloud's answers for the
    /// screenshots; nothing is read or sent.
    pub static FILES: RefCell<Option<(PathBuf, Option<PathBuf>)>> = const { RefCell::new(None) };
    /// `--page versions:<key>` or `trial:<key>`: that sheet, open over the page; `try:<key>`,
    /// the versions with the first one's Try it open over them.
    pub static OPEN: RefCell<Option<&'static str>> = const { RefCell::new(None) };
    /// `--trial-draft answer.json`: KIFF's draft a trial's Card is, for the screenshots: the
    /// start sheet draws it; nothing is read or sent.
    pub static DRAFT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// The taf the versions are of: tafs cloud's id, its name, and where its chat reads.
#[derive(Clone)]
pub struct VersionsTaf {
    pub id: String,
    pub name: String,
    pub chat: ChatSource,
}

/// Where the versions are read: tafs cloud as the session, or a screenshot's files.
#[derive(Clone)]
enum Source {
    Cloud {
        token: String,
        languages: Vec<&'static str>,
        signed_out: Rc<dyn Fn()>,
    },
    File {
        versions: PathBuf,
        trial: Option<PathBuf>,
    },
}

impl Source {
    fn of(chat: &ChatSource) -> Option<Source> {
        if let Some((versions, trial)) = FILES.with(|f| f.borrow().clone()) {
            return Some(Source::File { versions, trial });
        }
        match chat {
            ChatSource::Cloud {
                token,
                languages,
                signed_out,
            } => Some(Source::Cloud {
                token: token.clone(),
                languages: languages.clone(),
                signed_out: signed_out.clone(),
            }),
            _ => None,
        }
    }
}

/// What a read came to: the versions and the open trial, why they couldn't be read, or the
/// session over.
enum Read {
    Got(Box<(VersionState, Option<OpenTrial>)>),
    Failed(String),
    SignedOut,
}

/// `loadVersions` and `loadTrial`, at once.
async fn read(w: &WordBook, source: &Source, taf: &str) -> Read {
    // What the read needs, without the session's ending (which stays on this thread).
    enum At {
        Cloud(String, Vec<&'static str>),
        File(PathBuf, Option<PathBuf>),
    }
    let at = match source {
        Source::Cloud {
            token, languages, ..
        } => At::Cloud(token.clone(), languages.clone()),
        Source::File { versions, trial } => At::File(versions.clone(), trial.clone()),
    };
    let (w, taf) = (w.clone(), taf.to_string());
    gio::spawn_blocking(move || match &at {
        At::File(versions, trial) => {
            let state = std::fs::read(versions)
                .ok()
                .and_then(|b| versions::read_versions(&b));
            let trial = trial
                .as_ref()
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| versions::read_trial(&b))
                .flatten();
            match state {
                Some(s) => Read::Got(Box::new((s, trial))),
                None => Read::Failed(String::new()),
            }
        }
        At::Cloud(token, languages) => {
            let get = |path: String| crate::kiff::cloud(token, languages, &path);
            let unreadable = || tafs_core::signin::plain_words(&w, 200).unwrap_or_default();
            let v = match get(versions::versions_path(&taf)) {
                Ok(a) if a.status == 401 => return Read::SignedOut,
                Ok(a) if a.status == 200 => match versions::read_versions(&a.body) {
                    Some(s) => s,
                    None => return Read::Failed(unreadable()),
                },
                Ok(a) => {
                    return Read::Failed(
                        tafs_core::signin::refusal(&a, Some(&w))
                            .words(&w)
                            .unwrap_or_default(),
                    )
                }
                Err(e) => return Read::Failed(e.words(&w).unwrap_or_default()),
            };
            // No trial read is no trial shown.
            let trial = match get(versions::trial_path(&taf)) {
                Ok(a) if a.status == 200 => versions::read_trial(&a.body).flatten(),
                _ => None,
            };
            Read::Got(Box::new((v, trial)))
        }
    })
    .await
    .unwrap_or(Read::Failed(String::new()))
}

/// `VersionsScreen` pushed on `nav`: Coach's panel's own navigation, when a new version's card
/// opens it there, as the iPad's (with Back and its title in the bar). False when the versions
/// can't be read from here.
pub fn push(w: Rc<WordBook>, taf: VersionsTaf, nav: &adw::NavigationView) -> bool {
    let Some(source) = Source::of(&taf.chat) else {
        return false;
    };
    let me = Rc::new(Opener {
        w,
        source,
        taf,
        agreed: RefCell::default(),
        shown: RefCell::default(),
        pressed: Cell::new(false),
    });
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    me.fill(&body);
    nav.push(&crate::starts_when::page(
        &me.l("version.title"),
        &column_of(&body),
    ));
    true
}

/// What an install from the list shows of its version before a phone is called for it: its note, and its own draft, if any.
struct Shows {
    note: String,
    card: Option<String>,
}

impl Shows {
    fn of(v: Option<&Version>) -> Shows {
        Shows {
            note: v.and_then(|v| v.note.clone()).unwrap_or_default(),
            card: v.and_then(|v| v.draft.clone()),
        }
    }
}

/// What follows Install, where it was pressed: `yes` once the phone gave it, `drawn` once this computer's key did, or nothing was.
struct Ends {
    yes: crate::approval::Then,
    drawn: Rc<dyn Fn()>,
}

/// A change's yes on its own card, in Coach's chat: the very Install of that version, with the key here or asked of the phone.
/// The versions are looked at first: one that's live by now, or gone, is asked of nobody, and the card is read again (`after`).
pub fn yes_on_card(
    w: Rc<WordBook>,
    taf: VersionsTaf,
    n: i64,
    b: &gtk::Button,
    slot: &gtk::Box,
    after: Rc<dyn Fn()>,
) {
    let Some(source) = Source::of(&taf.chat) else {
        return;
    };
    let me = Rc::new(Opener {
        w,
        source,
        taf,
        agreed: RefCell::default(),
        shown: RefCell::default(),
        pressed: Cell::new(false),
    });
    b.set_sensitive(false);
    let (b, slot) = (b.clone(), slot.clone());
    glib::spawn_future_local(async move {
        let now = read(&me.w, &me.source, &me.taf.id).await;
        b.set_sensitive(true);
        let card = match &now {
            Read::Got(g) if g.0.came_of_yes(n, false) => return after(),
            Read::Got(g) => match g.0.versions.iter().find(|v| v.n == n) {
                Some(v) => v.draft.is_some(),
                None => return after(),
            },
            Read::SignedOut => {
                if let Source::Cloud { signed_out, .. } = &me.source {
                    signed_out();
                }
                return;
            }
            // Not read: tafs cloud has the last word on the act itself.
            _ => false,
        };
        let yes: crate::approval::Then = {
            let (me, after) = (me.clone(), after.clone());
            Rc::new(move || {
                let (me, after) = (me.clone(), after.clone());
                glib::spawn_future_local(async move {
                    for _ in 1..LOOKS {
                        let got = read(&me.w, &me.source, &me.taf.id).await;
                        if matches!(&got, Read::Got(g) if g.0.came_of_yes(n, card)) {
                            break;
                        }
                        glib::timeout_future(LOOK_EVERY).await;
                    }
                    crate::shell::reread_home();
                    after();
                });
            })
        };
        // The card that was pressed says what changes.
        me.install_version(&b, n, card, &slot, None, Ends { yes, drawn: after });
    });
}

/// Decline, wherever a version waits for its person's answer: on a change's card and on a new version's, both Coach's, and beside
/// Install. tafs cloud ends the version on every device, with every older one that waits, and nothing is signed. `done` once it
/// took the no; else why stands in `slot`, and the version goes on waiting.
pub fn decline_button(
    w: &Rc<WordBook>,
    taf: VersionsTaf,
    n: i64,
    words: &str,
    slot: &gtk::Box,
    done: Rc<dyn Fn(versions::Declined)>,
) -> gtk::Button {
    let b = outline(words);
    b.set_widget_name("version.decline");
    let (w, slot) = (w.clone(), slot.clone());
    b.connect_clicked(move |b| {
        let Some(source) = Source::of(&taf.chat) else {
            return;
        };
        let me = Opener {
            w: w.clone(),
            source,
            taf: taf.clone(),
            agreed: RefCell::default(),
            shown: RefCell::default(),
            pressed: Cell::new(false),
        };
        while let Some(c) = slot.first_child() {
            slot.remove(&c);
        }
        b.set_sensitive(false);
        let (b, slot, done) = (b.clone(), slot.clone(), done.clone());
        glib::spawn_future_local(async move {
            let path = versions::decline_path(&me.taf.id, n);
            let no = me
                .send("POST", path, Some(b"{}".to_vec()))
                .await
                .and_then(|body| {
                    versions::read_declined(n, &body).ok_or_else(|| {
                        tafs_core::signin::plain_words(&me.w, 200).unwrap_or_default()
                    })
                });
            match no {
                Ok(no) => {
                    // A yes to it that a phone was asked for isn't wanted any more.
                    for n in &no.versions {
                        crate::ask_phone::take_back(&me.w, &version_act(&me.taf.id, *n));
                    }
                    // Coach's card for it, which may stand behind the page this was pressed on, says so at once.
                    crate::coach::said_no(&me.taf.id, &no);
                    done(no);
                }
                Err(why) => {
                    slot.append(&text(&why, 13, 400, &["tafs-no"]));
                    slot.set_visible(true);
                    b.set_sensitive(true);
                }
            }
        });
    });
    b
}

/// A yes to version `n` that the phone was asked for and hasn't answered yet: a card drawn again shows it as it stands.
pub fn yes_under_way(w: &Rc<WordBook>, taf: &str, n: i64, after: Rc<dyn Fn()>) -> Option<gtk::Box> {
    crate::ask_phone::act_under_way(w, &version_act(taf, n), after)
}

/// A pushed screen's column, at the panel's margins.
fn column_of(body: &gtk::Box) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    column.append(body);
    column
}

/// The link under a tafs cloud taf's name: its versions, and its trial while one is open. Drawn
/// once both are read; nothing while they're read, and nothing when they can't be.
pub fn link(w: Rc<WordBook>, taf: VersionsTaf) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
    row.set_widget_name("taf.versions");
    let Some(source) = Source::of(&taf.chat) else {
        return row;
    };
    let (row2, w2) = (row.clone(), w.clone());
    glib::spawn_future_local(async move {
        let (state, trial) = match read(&w2, &source, &taf.id).await {
            Read::Got(got) => *got,
            Read::SignedOut => {
                if let Source::Cloud { signed_out, .. } = &source {
                    signed_out();
                }
                return;
            }
            Read::Failed(_) => {
                // A trial asked for (its sidebar row) that can't be read: never kept for another page.
                OPEN.with(|o| *o.borrow_mut() = None);
                return;
            }
        };
        // A trial asked for that ended meanwhile: nothing to open, and nothing kept for later.
        if trial.is_none() && OPEN.with(|o| *o.borrow()) == Some("trial") {
            OPEN.with(|o| *o.borrow_mut() = None);
        }
        let open = Rc::new(Opener {
            w: w2.clone(),
            source: source.clone(),
            taf: taf.clone(),
            agreed: RefCell::default(),
            shown: RefCell::default(),
            pressed: Cell::new(false),
        });
        LINK.with(|l| *l.borrow_mut() = Some((taf.id.clone(), row2.downgrade())));
        let Some((b, r)) = open.draw_link(&row2, &state, trial.as_ref()) else {
            return;
        };
        if let Some(r) = r {
            if OPEN.with(|o| *o.borrow()) == Some("trial") {
                OPEN.with(|o| *o.borrow_mut() = None);
                glib::idle_add_local_once(move || r.emit_clicked());
            }
        }
        if matches!(OPEN.with(|o| *o.borrow()), Some("versions" | "try")) {
            // `try`: kept, so the versions' first Try it opens over them once they're drawn.
            OPEN.with(|o| {
                let mut o = o.borrow_mut();
                if *o == Some("versions") {
                    *o = None;
                }
            });
            glib::idle_add_local_once(move || b.emit_clicked());
        }
    });
    row
}

thread_local! {
    /// The open page's Versions link, by its taf: drawn again from what the versions' page reads, so it never names the version
    /// that was live when the page opened.
    static LINK: RefCell<Option<(String, glib::WeakRef<gtk::Box>)>> = const { RefCell::new(None) };
}

/// How often, and how many times, the versions are read after the phone's yes.
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(2);
const LOOKS: u32 = 9;

/// What opens the sheets, for one taf.
/// The Card tab's "Changes to how it runs" (`PanelLink` to `VersionsScreen`), for whoever
/// manages a tafs cloud taf: tafs cloud's title for the versions, else the app's, and its
/// summary ("v1 live · 0 earlier") once Setup's read says it. It opens the versions, as the
/// version line under the taf's name does.
pub fn changes_row(
    w: Rc<WordBook>,
    taf: VersionsTaf,
    setup: crate::setup_pane::SetupSource,
) -> gtk::Button {
    let b = gtk::Button::new();
    b.add_css_class("tafs-panel-link");
    b.set_widget_name("taf.changes");
    let Some(source) = Source::of(&taf.chat) else {
        b.set_visible(false);
        return b;
    };
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 4);
    words.set_hexpand(true);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let icon = symbol(crate::widgets::icon_for("square.stack.3d.up"), 15);
    icon.add_css_class("tafs-amber-text");
    head.append(&icon);
    let title = text(
        &w.line("version.changes_row").unwrap_or_default(),
        15,
        600,
        &["tafs-amber-text"],
    );
    head.append(&title);
    words.append(&head);
    let summary = text("", 13, 400, &["tafs-soft"]);
    summary.set_visible(false);
    words.append(&summary);
    row.append(&words);
    let chevron = symbol("go-next-symbolic", 13);
    chevron.add_css_class("tafs-dim");
    row.append(&chevron);
    b.set_child(Some(&row));
    let open = Rc::new(Opener {
        w: w.clone(),
        source,
        taf: taf.clone(),
        agreed: RefCell::default(),
        shown: RefCell::default(),
        pressed: Cell::new(false),
    });
    b.connect_clicked(move |b| open.versions(b));
    let id = taf.id.clone();
    glib::spawn_future_local(async move {
        if let Some(v) = crate::setup_pane::versions_of(&w, &setup, &id).await {
            if !v.title.trim().is_empty() {
                title.set_label(&v.title);
            }
            if !v.summary.trim().is_empty() {
                summary.set_label(&v.summary);
                summary.set_visible(true);
            }
        }
    });
    b
}

#[derive(Clone)]
struct Opener {
    w: Rc<WordBook>,
    source: Source,
    taf: VersionsTaf,
    /// The draft a version's yes was given under, from that yes to the next drawing of its page and no longer (`draw`).
    agreed: RefCell<Option<versions::Agreed>>,
    /// The versions as its page shows them now, to see whether a later look brings anything else (`look_again`).
    shown: RefCell<Option<(VersionState, Option<OpenTrial>)>>,
    /// Install was pressed, and its question isn't there yet.
    pressed: Cell<bool>,
}

thread_local! {
    /// The versions' pages that are open, each with what fills it.
    static PAGES: RefCell<Vec<(glib::WeakRef<gtk::Box>, Rc<Opener>)>> = const { RefCell::new(vec![]) };
}

/// Home was read again, as it is once anything of the account's moved: a version that got its no, or was installed, on another
/// device takes its buttons from a page that stands open. Drawn anew only where the versions are others than it shows.
pub fn home_read() {
    let pages = PAGES.with(|p| {
        p.borrow_mut().retain(|(body, _)| body.upgrade().is_some());
        p.borrow().clone()
    });
    for (body, me) in pages {
        let Some(body) = body.upgrade().filter(|b| b.is_mapped()) else {
            continue;
        };
        glib::spawn_future_local(async move {
            if me.in_hand(&body) {
                return;
            }
            if let Read::Got(now) = read(&me.w, &me.source, &me.taf.id).await {
                let same = me.shown.borrow().as_ref() == Some(&*now);
                if !same && !me.in_hand(&body) {
                    me.draw(&body, Read::Got(now));
                }
            }
        });
    }
}

/// What a screen reader adds to a button's words: the number of the version its row is of.
fn of_version(b: &gtk::Widget, number: &gtk::Label) {
    b.update_relation(&[gtk::accessible::Relation::DescribedBy(&[
        number.upcast_ref()
    ])]);
}

/// A button in a version's own row. It says the same words on every row, so the button itself says which version it's for: the row's
/// place around it is nothing that a screen reader stops at.
fn in_versions_row(row: &gtk::FlowBox, b: &gtk::Button, number: &gtk::Label) {
    crate::widgets::in_row(row, b);
    of_version(b.upcast_ref(), number);
}

/// Whether a phone is asked, or was, in a box under `at`: `approval.` begins the name of each.
fn asks_a_phone(at: &gtk::Widget) -> bool {
    let mut child = at.first_child();
    while let Some(c) = child {
        if c.widget_name().starts_with("approval.") || asks_a_phone(&c) {
            return true;
        }
        child = c.next_sibling();
    }
    false
}

/// The draft a trial's Card is, as read here: tafs cloud's id for it and KIFF's draft.
type Shown = Rc<RefCell<Option<tafs_core::drafts::AgentDraft>>>;

impl Opener {
    /// Somebody is in the middle of something on this page: a question stands over it, Install was just pressed, or a phone is
    /// asked. What comes of that draws the page itself.
    fn in_hand(&self, body: &gtk::Box) -> bool {
        self.pressed.get()
            || self.agreed.borrow().is_some()
            || body
                .root()
                .and_then(|r| r.downcast::<adw::ApplicationWindow>().ok())
                .is_some_and(|w| w.visible_dialog().is_some())
            || asks_a_phone(body.upcast_ref())
    }

    fn l(&self, key: &str) -> String {
        self.w.line(key).unwrap_or_default()
    }

    /// The session and languages, signed in with KIFF; none for a screenshot's files.
    fn session(&self) -> Option<(String, Vec<&'static str>)> {
        match &self.source {
            Source::Cloud {
                token, languages, ..
            } => Some((token.clone(), languages.clone())),
            Source::File { .. } => None,
        }
    }

    /// A change at tafs cloud as the session (`try`, `PUT …/trial`, `install`), off the main
    /// thread: its answer's body, or why it didn't go, in tafs cloud's words or the app's.
    async fn send(
        &self,
        method: &'static str,
        path: String,
        body: Option<Vec<u8>>,
    ) -> Result<Vec<u8>, String> {
        let Some((token, languages)) = self.session() else {
            return Err(String::new());
        };
        let words = (*self.w).clone();
        gio::spawn_blocking(move || {
            let a = crate::kiff::cloud_send(&token, &languages, method, &path, body.as_deref())
                .map_err(|e| e.words(&words).unwrap_or_default())?;
            if (200..300).contains(&a.status) {
                Ok(a.body)
            } else {
                Err(tafs_core::signin::refusal(&a, Some(&words))
                    .words(&words)
                    .unwrap_or_default())
            }
        })
        .await
        .unwrap_or_else(|_| Err(String::new()))
    }

    /// `kiff.draft(id:)`: KIFF's draft as the session, unsigned.
    async fn draft(&self, id: &str) -> Result<tafs_core::drafts::AgentDraft, String> {
        let Some((token, languages)) = self.session() else {
            return Err(String::new());
        };
        let (words, path) = ((*self.w).clone(), tafs_core::drafts::draft_path(id));
        gio::spawn_blocking(move || {
            let a = crate::kiff::kiff_get(&token, &languages, &path)
                .map_err(|e| e.words(&words).unwrap_or_default())?;
            if !(200..300).contains(&a.status) {
                return Err(tafs_core::signin::refusal(&a, Some(&words))
                    .words(&words)
                    .unwrap_or_default());
            }
            tafs_core::drafts::AgentDraft::read(&a.body)
                .ok_or_else(|| tafs_core::signin::plain_words(&words, 200).unwrap_or_default())
        })
        .await
        .unwrap_or_else(|_| Err(String::new()))
    }

    /// The draft a version's sheet is drawn from, where it's tried or installed: one whose sheet wouldn't say what's signed is none,
    /// with why (`AgentDraft::no_yes_here`), so there's nothing to press.
    async fn sheet_draft(&self, id: &str) -> Result<tafs_core::drafts::AgentDraft, String> {
        let d = self.draft(id).await?;
        match d.no_yes_here(&self.w) {
            Ok(None) => Ok(d),
            why => Err(why.ok().flatten().unwrap_or_default()),
        }
    }

    /// Whether this computer's security key approves a trial Card's confirm here.
    fn key_confirms(&self) -> bool {
        let kept = crate::store::load(chrono::Utc::now().timestamp());
        self.session().is_some()
            && crate::key_approval::can_approve(
                kept.as_ref(),
                &Act::ConfirmDraft {
                    draft: "d".into(),
                    version: "v".into(),
                    trial: true,
                    kinds: None,
                    coach: None,
                },
            )
    }

    /// Whether an act that needs a yes goes to the phone from here (`refuse_then`), signed in with KIFF.
    fn asks_phone(&self) -> bool {
        let kept = crate::store::load(chrono::Utc::now().timestamp());
        self.session().is_some() && crate::ask_phone::offers(kept.as_ref())
    }

    /// Whether this computer's security key approves `act` here, signed in with KIFF.
    fn key_approves(&self, act: &Act) -> bool {
        let kept = crate::store::load(chrono::Utc::now().timestamp());
        self.session().is_some() && crate::key_approval::can_approve(kept.as_ref(), act)
    }

    /// `useVersion`, for a version with no Card draft (`brings_card` false): the switch begun as
    /// the session, then the key approves `POST …/live` and `{}`; the panel is read again after.
    /// A switch that waits on a Card after all is dropped, and says this computer can't approve.
    /// The key's sheet closed drops the switch, so the taf runs as it was. A version that brings a
    /// Card, or a computer whose key can't approve, begins nothing: where the phone is asked, once the version is ready and its Card
    /// was read here (`ready_then`; `shows`: none where the pressed card showed it), and else it says why.
    fn install_version(
        self: &Rc<Self>,
        b: &gtk::Button,
        n: i64,
        brings_card: bool,
        slot: &gtk::Box,
        shows: Option<Shows>,
        ends: Ends,
    ) {
        let act = Act::InstallVersion {
            taf: self.taf.id.clone(),
            version: n,
        };
        if brings_card || !self.key_approves(&act) {
            let call: Rc<dyn Fn(Option<versions::Agreed>)> = {
                let (me, b, slot, yes) = (self.clone(), b.clone(), slot.clone(), ends.yes);
                Rc::new(move |agreed| {
                    let act = version_act(&me.taf.id, n);
                    let (opener, yes) = (me.clone(), yes.clone());
                    let then: crate::approval::Then = Rc::new(move || {
                        *opener.agreed.borrow_mut() = agreed.clone();
                        yes();
                    });
                    crate::approval::refuse(&me.w, Mode::Kiff, &act, &slot, then);
                    crate::ask_phone::in_place_of(&b, &slot);
                })
            };
            if self.asks_phone() {
                return self.ready_then(b, n, slot, shows, call);
            }
            return call(None);
        }
        let Some((token, languages)) = self.session() else {
            return;
        };
        while let Some(c) = slot.first_child() {
            slot.remove(&c);
        }
        b.set_sensitive(false);
        let (me, b, slot) = (self.clone(), b.clone(), slot.clone());
        glib::spawn_future_local(async move {
            let say = |why: &str| {
                slot.append(&text(why, 13, 400, &["tafs-no"]));
                slot.set_visible(true);
            };
            let words = (*me.w).clone();
            let taf = me.taf.id.clone();
            let (t2, l2) = (token.clone(), languages.clone());
            let begun = gio::spawn_blocking(move || {
                let a = crate::kiff::begin_switch(&t2, &l2, &taf, n)
                    .map_err(|e| e.words(&words).unwrap_or_default())?;
                if (200..300).contains(&a.status) {
                    versions::read_switch(&a.body).ok_or_else(|| {
                        tafs_core::signin::plain_words(&words, 200).unwrap_or_default()
                    })
                } else {
                    Err(tafs_core::signin::refusal(&a, Some(&words))
                        .words(&words)
                        .unwrap_or_default())
                }
            })
            .await
            .unwrap_or_else(|_| Err(String::new()));
            let cant = |why: String| {
                me.w.get(
                    "version.cant_go_live",
                    &[("n", &n.to_string()), ("why", &why)],
                )
                .unwrap_or(why)
            };
            match begun {
                Err(why) => {
                    say(&cant(why));
                    b.set_sensitive(true);
                }
                // It waits on a Card: confirmed on the phone, so nothing is left stopped here.
                Ok(Some(_draft)) => {
                    let _ = me
                        .send("DELETE", versions::cancel_switch_path(&me.taf.id), None)
                        .await;
                    crate::approval::refuse(
                        &me.w,
                        Mode::Kiff,
                        &version_act(&me.taf.id, n),
                        &slot,
                        ends.yes,
                    );
                    crate::ask_phone::in_place_of(&b, &slot);
                    b.set_sensitive(true);
                }
                Ok(None) => {
                    let Some(kept) = crate::store::load(chrono::Utc::now().timestamp()) else {
                        let _ = me
                            .send("DELETE", versions::cancel_switch_path(&me.taf.id), None)
                            .await;
                        return (ends.drawn)();
                    };
                    let what =
                        me.w.get(
                            "version.prompt.use",
                            &[("n", &n.to_string()), ("taf", &me.taf.name)],
                        )
                        .ok();
                    let done: crate::key_approval::Approved = {
                        let (me, slot, drawn) = (me.clone(), slot.clone(), ends.drawn.clone());
                        Rc::new(move |outcome| {
                            let (me, slot, drawn) = (me.clone(), slot.clone(), drawn.clone());
                            glib::spawn_future_local(async move {
                                match outcome {
                                    // Live: Coach's held install of it, if KIFF holds one, answered.
                                    Some(Ok(())) => me.answer_held_install(n, slot.upcast_ref()),
                                    // Sent and refused: the switch stays, with Finish and Cancel.
                                    Some(Err(why)) => {
                                        slot.append(&text(
                                            &me.w
                                                .get(
                                                    "version.not_live",
                                                    &[("n", &n.to_string()), ("why", &why)],
                                                )
                                                .unwrap_or(why),
                                            13,
                                            400,
                                            &["tafs-no"],
                                        ));
                                        slot.set_visible(true);
                                    }
                                    // The key's sheet closed: nothing signed, the switch dropped.
                                    None => {
                                        let _ = me
                                            .send(
                                                "DELETE",
                                                versions::cancel_switch_path(&me.taf.id),
                                                None,
                                            )
                                            .await;
                                    }
                                }
                                drawn();
                            });
                        })
                    };
                    crate::key_approval::approve(
                        me.w.clone(),
                        &slot,
                        kept,
                        languages,
                        &act,
                        what.as_deref(),
                        vec![],
                        done,
                    );
                }
            }
        });
    }

    /// Where Install stands on the versions' own page: its panel is read and drawn again after.
    fn ends_here(self: &Rc<Self>, body: &gtk::Box, n: i64) -> Ends {
        let (me, body2) = (self.clone(), body.clone());
        Ends {
            yes: self.after_yes(body, n, false),
            drawn: Rc::new(move || me.fill(&body2)),
        }
    }

    /// `heldCoachInstall`, once version `n` is live from here (Windows' `AnswerHeldInstallAsync`,
    /// Android's tafs#2867): Coach's held install of that same version, if KIFF holds one, is
    /// approved once with the key's own approval (`Act::ApproveInstalled`, Approve once's answer),
    /// so it never waits in Needs you for a version that's live. Matched on KIFF's record only:
    /// held for Coach's agent (`/v1/setup`'s `kiff_agent`, as the Mac and iPhone), this taf's id
    /// and this version, exactly (`held::held_install_for`). No Coach agent, nothing held, a read
    /// that fails, a key that can't approve, or a screen no longer shown asks nothing, and the
    /// hold stays in Needs you to be answered in KIFF. A refusal is said in a dialog of its own
    /// over the window, never in a panel that's filled again.
    fn answer_held_install(self: &Rc<Self>, n: i64, parent: &gtk::Widget) {
        let Some((token, languages)) = self.session() else {
            return;
        };
        let (me, parent) = (self.clone(), parent.clone());
        glib::spawn_future_local(async move {
            let asked = languages.clone();
            // Coach's agent in KIFF first (`GET /v1/setup`): only its held install is answered,
            // and with none read, nothing is.
            let read = gio::spawn_blocking(move || {
                let coach = crate::kiff::cloud(&token, &asked, tafs_core::coach::SETUP_PATH)
                    .ok()
                    .filter(|a| a.status == 200)
                    .and_then(|a| tafs_core::coach::setup_agent(&a.body).ok().flatten())?;
                let held = crate::kiff::held(&token, &asked)
                    .ok()
                    .filter(|a| a.status == 200)?;
                Some((coach, held))
            })
            .await
            .ok()
            .flatten();
            let Some((coach, exceptions)) =
                read.and_then(|(coach, a)| tafs_core::held::read_held(&a.body).map(|e| (coach, e)))
            else {
                return;
            };
            // Read as Needs you reads them, so each install is noted as one (`held::install_held`):
            // what `ApproveInstalled` is signed for, and nothing else.
            let calls: Vec<_> = exceptions
                .iter()
                .filter_map(|e| tafs_core::held::held(&me.w, e, "").ok())
                .collect();
            let Some(call) = tafs_core::held::held_install_for(&calls, &coach, &me.taf.id, n)
            else {
                return;
            };
            let Some(id) = call.kiff_id.clone() else {
                return;
            };
            let act = Act::ApproveInstalled {
                call: id,
                accounting_version: call.accounting_version,
            };
            let Some(kept) = crate::store::load(chrono::Utc::now().timestamp()) else {
                return;
            };
            // Closed meanwhile (the versions or the trial gone): nothing to ask over.
            if !crate::key_approval::can_approve(Some(&kept), &act) || parent.root().is_none() {
                return;
            }
            // The key's sheet names the call it answers, as Needs you's does.
            let what =
                me.w.get("needs_you.prompt.answer", &[("summary", &call.summary)])
                    .ok();
            let done: crate::key_approval::Approved = {
                let (w, over) = (me.w.clone(), parent.clone());
                Rc::new(move |outcome| {
                    let Some(Err(why)) = outcome else {
                        return;
                    };
                    let said = adw::AlertDialog::new(
                        w.line("needs_you.answer_not_taken").ok().as_deref(),
                        Some(&why),
                    );
                    said.add_response("ok", &w.line("common.ok").unwrap_or_default());
                    said.set_close_response("ok");
                    said.present(over.root().is_some().then_some(&over));
                })
            };
            crate::key_approval::approve(
                me.w.clone(),
                &parent,
                kept,
                languages,
                &act,
                what.as_deref(),
                vec![],
                done,
            );
        });
    }

    /// A draft's Cards, as the owner reads them before the key or the phone (`DraftCardsView`), under "Its Card", each in a panel:
    /// its new ones as one, a changed one as it is now and after, and one it takes away struck through (`AgentDraft::shown`).
    fn draw_card(&self, into: &gtk::Box, draft: &tafs_core::drafts::AgentDraft) {
        while let Some(c) = into.first_child() {
            into.remove(&c);
        }
        // What the taf is for is signed with its Cards, so it's read above them.
        match draft.heading(&self.w) {
            Ok(said) if said.quotes_job => into.append(&crate::widgets::card_heading(&said)),
            _ => into.append(&eyebrow(&self.l("card.its_card"), false)),
        }
        // KIFF's lines, what the change takes away and what stays among them, as Coach's card has them. Only where KIFF gave none,
        // each Card by its own; and what goes has no Card to say it.
        if let Ok(Some(m)) = tafs_core::coach_lines::may_do_shown(&self.w, &draft.may_do) {
            into.append(&crate::coach::may_do_section(&m));
            if m.details.is_some() {
                into.append(&crate::coach::may_do_details(&self.w, &draft.id, &m, None));
            }
            return;
        }
        for shown in draft.shown(&self.w).unwrap_or_default() {
            let p = panel(false);
            let head = |key: &str| p.append(&eyebrow(&self.l(key), false));
            let small = |key: &str| p.append(&text(&self.l(key), 12, 600, &["tafs-dim"]));
            let say = |lines: &[String], weight: u16, class: &str| {
                for line in lines {
                    p.append(&text(line, 14, weight, &[class]));
                }
            };
            match &shown {
                CardShown::New(lines) => {
                    head("version.new_card");
                    say(lines, 600, "tafs-ink");
                }
                CardShown::Changes { now, after } => {
                    head("version.changes_card");
                    small("version.now");
                    say(now, 400, "tafs-soft");
                    small("version.after");
                    say(after, 600, "tafs-ink");
                }
                CardShown::Unchanged(lines) => {
                    head("version.unchanged");
                    say(lines, 400, "tafs-soft");
                }
            }
            into.append(&p);
        }
    }

    /// `VersionsScreen`: the panel, read when it opens and again after a change. Pushed on the
    /// taf's page, with Back and its title in the bar, as the iPad's; else in a sheet.
    fn versions(&self, over: &gtk::Button) {
        let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
        let me = Rc::new(self.clone());
        me.fill(&body);
        if let Some(nav) = crate::starts_when::taf_nav(over) {
            nav.push(&crate::starts_when::page(
                &self.l("version.title"),
                &column_of(&body),
            ));
            return;
        }
        let sheet = crate::sheet::new(&self.l("version.title"), &self.l("common.done"), None, 560);
        sheet.column.append(&body);
        sheet.dialog.present(Some(over));
    }

    /// After the phone's yes to version `n`. It's counted before tafs cloud has installed anything, so the versions are read until
    /// they say what came of it (`VersionState::came_of_yes`), and drawn then. At the last look, a version that isn't live and won't be
    /// by itself (`VersionState::not_live`) is said not to be: refused after the yes, or its Card's yes didn't go through. Where the
    /// versions can't be read, or a switch is still under way, nothing is claimed.
    fn after_yes(
        self: &Rc<Self>,
        body: &gtk::Box,
        n: i64,
        card_asked: bool,
    ) -> crate::approval::Then {
        let (me, body) = (self.clone(), body.downgrade());
        Rc::new(move || {
            let (me, body) = (me.clone(), body.clone());
            glib::spawn_future_local(async move {
                let mut look = 1;
                let last = loop {
                    let got = read(&me.w, &me.source, &me.taf.id).await;
                    let done = matches!(&got, Read::Got(g) if g.0.came_of_yes(n, card_asked))
                        || matches!(got, Read::SignedOut);
                    if done || look == LOOKS {
                        break got;
                    }
                    look += 1;
                    glib::timeout_future(LOOK_EVERY).await;
                };
                crate::shell::reread_home();
                let Some(body) = body.upgrade() else { return };
                let refused = matches!(&last, Read::Got(g) if g.0.not_live(n, card_asked));
                me.draw(&body, last);
                if refused {
                    let said =
                        me.w.get("version.not_live", &[("n", &n.to_string()), ("why", "")]);
                    body.append(&text(
                        said.unwrap_or_default().trim(),
                        13,
                        400,
                        &["tafs-no"],
                    ));
                }
            });
        })
    }

    fn fill(self: &Rc<Self>, body: &gtk::Box) {
        let (me, body) = (self.clone(), body.clone());
        glib::spawn_future_local(async move {
            let read = read(&me.w, &me.source, &me.taf.id).await;
            me.draw(&body, read);
        });
    }

    fn draw(self: &Rc<Self>, body: &gtk::Box, read: Read) {
        // Good for this one drawing, whatever it shows: nothing is asked for twice.
        let agreed = self.agreed.take();
        while let Some(c) = body.first_child() {
            body.remove(&c);
        }
        match read {
            Read::Got(got) => {
                *self.shown.borrow_mut() = Some((*got).clone());
                PAGES.with(|p| {
                    let mut p = p.borrow_mut();
                    p.retain(|(b, _)| b.upgrade().is_some_and(|b| b != *body));
                    p.push((body.downgrade(), self.clone()));
                });
                self.panel(body, &got.0, got.1.as_ref(), agreed);
                let link = LINK.with(|l| {
                    let l = l.borrow();
                    let (taf, row) = l.as_ref()?;
                    (*taf == self.taf.id).then(|| row.upgrade()).flatten()
                });
                if let Some(row) = link {
                    self.draw_link(&row, &got.0, got.1.as_ref());
                }
            }
            Read::Failed(why) => body.append(&text(&why, 13, 400, &["tafs-no"])),
            Read::SignedOut => {
                if let Source::Cloud { signed_out, .. } = &self.source {
                    signed_out();
                }
            }
        }
    }

    /// The Versions link and, with a trial open, its Resume, in place of what `row` held.
    fn draw_link(
        self: &Rc<Self>,
        row: &gtk::Box,
        state: &VersionState,
        trial: Option<&OpenTrial>,
    ) -> Option<(gtk::Button, Option<gtk::Button>)> {
        let (title, resume) = versions::link(&self.w, Some(state), trial).ok()?;
        while let Some(c) = row.first_child() {
            row.remove(&c);
        }
        let b = gtk::Button::new();
        b.add_css_class("tafs-plain");
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let clock = symbol("document-open-recent-symbolic", 13);
        clock.add_css_class("tafs-soft");
        inner.append(&clock);
        inner.append(&text(&title, 13, 600, &["tafs-soft"]));
        let chevron = symbol("go-next-symbolic", 11);
        chevron.add_css_class("tafs-dim");
        inner.append(&chevron);
        b.set_child(Some(&inner));
        let open = self.clone();
        b.connect_clicked(move |b| open.versions(b));
        row.append(&b);
        let r = resume.zip(trial).map(|(words, t)| {
            let r = gtk::Button::with_label(&words);
            r.add_css_class("tafs-link");
            r.set_widget_name("taf.trial");
            let (open, t) = (self.clone(), t.clone());
            r.connect_clicked(move |b| open.trial(&t, b));
            row.append(&r);
            r
        });
        Some((b, r))
    }

    fn panel(
        self: &Rc<Self>,
        body: &gtk::Box,
        state: &VersionState,
        trial: Option<&OpenTrial>,
        agreed: Option<versions::Agreed>,
    ) {
        let Ok(l) = versions::lines(&self.w, state, trial) else {
            return;
        };
        let p = panel(false);
        p.append(&eyebrow(&l.title, false));
        p.append(&text(&l.intro, 13, 400, &["tafs-soft"]));
        let slot = crate::approval::refusal_slot();
        if let Some(sw) = &l.switching {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
            v.append(&text(&sw.title, 15, 600, &["tafs-amber-text"]));
            v.append(&text(&sw.waits, 13, 400, &["tafs-soft"]));
            let waits_for = state.switching.as_ref().and_then(|s| s.card());
            let buttons = crate::widgets::wrap_row(8);
            buttons.set_homogeneous(true);
            if let Some(finish) = &sw.finish {
                let b = outline(finish);
                if let Some(draft) = waits_for {
                    self.finish_card((sw.n, draft), agreed, &b, &v, &slot, body);
                } else {
                    let (me, n, slot, body) = (self.clone(), sw.n, slot.clone(), body.clone());
                    b.connect_clicked(move |b| me.finish(b, n, &slot, &body));
                }
                crate::widgets::in_row(&buttons, &b);
            }
            let cancel = outline(&sw.cancel);
            cancel.add_css_class("tafs-no");
            let (me, body2) = (self.clone(), body.clone());
            cancel.connect_clicked(move |b| me.cancel_switch(b, &body2));
            crate::widgets::in_row(&buttons, &cancel);
            v.append(&buttons);
            p.append(&v);
        }
        if let Some(first) = &l.first_only {
            p.append(&text(first, 14, 400, &["tafs-soft"]));
        }
        for row in &l.rows {
            let r = gtk::Box::new(gtk::Orientation::Vertical, 6);
            r.set_widget_name(&format!("version.{}", row.n));
            let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let number = text(&row.number, 15, 600, &["tafs-ink"]);
            head.append(&number);
            if let Some(live) = &row.live {
                head.append(&tag(live, "ok"));
            } else if let Some(trying) = &row.trying {
                head.append(&tag(trying, "amber"));
            }
            r.append(&head);
            if let Some(note) = &row.note {
                r.append(&text(note, 14, 400, &["tafs-ink"]));
            }
            r.append(&text(&row.byline, 12, 400, &["tafs-dim"]));
            for t in &row.tried {
                r.append(&text(t, 12, 400, &["tafs-soft"]));
            }
            let buttons = crate::widgets::wrap_row(8);
            buttons.set_homogeneous(true);
            // On a line of its own: three side by side are wider than Coach's panel.
            let mut no: Option<gtk::Button> = None;
            match &row.offers {
                Offers::None => {}
                Offers::Resume(words) => {
                    if let Some(t) = trial {
                        let b = outline(words);
                        let (me, t) = (self.clone(), t.clone());
                        b.connect_clicked(move |b| me.trial(&t, b));
                        in_versions_row(&buttons, &b, &number);
                    }
                }
                Offers::Declined(said) => r.append(&text(said, 13, 400, &["tafs-dim"])),
                Offers::TryAndInstall {
                    try_it,
                    try_open,
                    install,
                    install_open,
                    decline,
                } => {
                    let t = outline(try_it);
                    t.set_sensitive(*try_open);
                    if let Some(v) = state.versions.iter().find(|v| v.n == row.n) {
                        let (me, v) = (self.clone(), v.clone());
                        t.connect_clicked(move |b| me.start(&v, b));
                        if OPEN.with(|o| *o.borrow()) == Some("try") {
                            OPEN.with(|o| *o.borrow_mut() = None);
                            let t = t.clone();
                            glib::idle_add_local_once(move || t.emit_clicked());
                        }
                    }
                    in_versions_row(&buttons, &t, &number);
                    let i = outline(install);
                    i.set_sensitive(*install_open);
                    let card = state
                        .versions
                        .iter()
                        .find(|v| v.n == row.n)
                        .is_none_or(|v| v.draft.is_some());
                    let version = state.versions.iter().find(|v| v.n == row.n).cloned();
                    let (me, n) = (self.clone(), row.n);
                    let (slot2, body2) = (slot.clone(), body.clone());
                    i.connect_clicked(move |b| {
                        let shows = Some(Shows::of(version.as_ref()));
                        me.install_version(b, n, card, &slot2, shows, me.ends_here(&body2, n))
                    });
                    in_versions_row(&buttons, &i, &number);
                    if let Some(words) = decline {
                        let (me, body2) = (self.clone(), body.clone());
                        let was = (state.clone(), trial.cloned());
                        let done = Rc::new(move |no: versions::Declined| {
                            let (me, body, mut was) = (me.clone(), body2.clone(), was.clone());
                            glib::spawn_future_local(async move {
                                was.0.declined(&no);
                                // What tafs cloud answered stands, though the read after it fails.
                                match read(&me.w, &me.source, &me.taf.id).await {
                                    Read::Failed(_) => me.draw(&body, Read::Got(Box::new(was))),
                                    now => me.draw(&body, now),
                                }
                            });
                        });
                        no = Some(decline_button(
                            &self.w,
                            self.taf.clone(),
                            row.n,
                            words,
                            &slot,
                            done,
                        ));
                    }
                }
            }
            if buttons.first_child().is_some() {
                r.append(&buttons);
            }
            if let Some(no) = no {
                of_version(no.upcast_ref(), &number);
                r.append(&no);
            }
            p.append(&r);
        }
        p.append(&slot);
        body.append(&p);
    }

    /// Finish, for a switch with no Card to wait for. The versions are looked at first: one that's live by now, after a yes that took
    /// longer than it was waited for, is shown so, and nobody is asked for it again.
    fn finish(self: &Rc<Self>, b: &gtk::Button, n: i64, slot: &gtk::Box, body: &gtk::Box) {
        b.set_sensitive(false);
        let (me, b, slot, body) = (self.clone(), b.clone(), slot.clone(), body.clone());
        glib::spawn_future_local(async move {
            let now = read(&me.w, &me.source, &me.taf.id).await;
            if matches!(&now, Read::Got(g) if g.0.came_of_yes(n, false)) {
                return me.draw(&body, now);
            }
            b.set_sensitive(true);
            // Not read: said so, and nobody is asked for a version that can't be told.
            let Read::Got(got) = &now else {
                return me.draw(&body, now);
            };
            let shows = Some(Shows::of(got.0.versions.iter().find(|v| v.n == n)));
            me.install_version(&b, n, false, &slot, shows, me.ends_here(&body, n));
        });
    }

    /// Finish, for a switch that waits for its version's Card: the Card is read from KIFF and drawn here, and the press asks for
    /// that very draft's confirm, of the phone or this computer's security key. The version's own yes was the one before it.
    /// tafs cloud makes the version live once KIFF has the Card, at the next read of the versions (`after_yes`).
    /// `agreed`: the version's yes was just given from this page, under that draft. While the page is still shown and the switch
    /// waits for that very draft, the phone is asked for it without another press, once; it signs nothing. Else Finish stands.
    fn finish_card(
        self: &Rc<Self>,
        (n, draft): (i64, &str),
        agreed: Option<versions::Agreed>,
        finish: &gtk::Button,
        into: &gtk::Box,
        slot: &gtk::Box,
        body: &gtk::Box,
    ) {
        finish.set_sensitive(false);
        // A screenshot's file: nothing is read.
        if self.session().is_none() {
            return;
        }
        let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
        into.append(&card);
        let (me, id, finish, slot, body) = (
            self.clone(),
            draft.to_string(),
            finish.clone(),
            slot.clone(),
            body.clone(),
        );
        glib::spawn_future_local(async move {
            let why = match me.sheet_draft(&id).await {
                Ok(d) => match Act::confirm_draft(&d, false) {
                    Some(act) => {
                        me.draw_card(&card, &d);
                        // Confirmed already, here or on another device: nobody is asked again, and what came of it is read.
                        let signed = d.signed();
                        let goes_on = agreed.is_some_and(|a| a.still_asks(n, &d))
                            && me.asks_phone()
                            && !me.key_confirms();
                        let page = body.clone();
                        finish.connect_clicked(move |_| {
                            let then = me.after_yes(&body, n, true);
                            if signed {
                                then();
                            } else {
                                crate::approval::refuse(&me.w, Mode::Kiff, &act, &slot, then);
                            }
                        });
                        finish.set_sensitive(true);
                        if goes_on && page.is_mapped() {
                            finish.emit_clicked();
                        }
                        return;
                    }
                    // KIFF sent no words for it: never drawn in the app's own, and never asked for.
                    None => me.l("approval.card_words_missing"),
                },
                Err(why) => why,
            };
            let said = me.w.get("version.card_not_read", &[("why", &why)]);
            card.append(&text(&said.unwrap_or(why), 13, 400, &["tafs-no"]));
        });
    }

    /// `cancelSwitch`: the switch dropped at tafs cloud, as the session, then read again.
    fn cancel_switch(self: &Rc<Self>, b: &gtk::Button, body: &gtk::Box) {
        let Source::Cloud {
            token, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        b.set_sensitive(false);
        let (me, body, taf) = (self.clone(), body.clone(), self.taf.id.clone());
        glib::spawn_future_local(async move {
            let _ = gio::spawn_blocking(move || {
                crate::kiff::cloud_send(
                    &token,
                    &languages,
                    "DELETE",
                    &versions::cancel_switch_path(&taf),
                    None,
                )
            })
            .await;
            me.fill(&body);
        });
    }

    /// `TrialStartSheet`: what trying the version means, its Card as KIFF's draft says it, and
    /// Start trying. With a security key, Start trying reads the draft again (changed since it
    /// was shown, it's shown again to read first), the key approves KIFF's confirm of it as a
    /// trial, and once KIFF says it's trying, tafs cloud opens the trial and its chat opens.
    /// Without one, it stands disabled with why.
    fn start(self: &Rc<Self>, v: &Version, over: &gtk::Button) {
        let Ok(l) = versions::start_lines(&self.w, v, None) else {
            return;
        };
        let sheet = crate::sheet::new(&l.title, &self.l("common.cancel"), Some(&l.start), 520);
        if let Some(start) = &sheet.confirm {
            start.set_sensitive(false);
        }
        sheet
            .column
            .append(&text(&l.heading, 17, 600, &["tafs-ink"]));
        let p = panel(false);
        p.append(&eyebrow(&l.while_trying, false));
        let lines = gtk::Box::new(gtk::Orientation::Vertical, 6);
        for line in &l.lines {
            lines.append(&text(line, 14, 400, &["tafs-ink"]));
        }
        p.append(&lines);
        sheet.column.append(&p);
        // Why it can't go from here, unless this computer's security key approves it: hidden
        // once tafs cloud says there's no Card of its own to try, which needs no key.
        let notice = gtk::Box::new(gtk::Orientation::Vertical, 0);
        if let (false, Ok(Some(n))) = (
            self.key_confirms(),
            tafs_core::approval::notice(&self.w, Mode::Kiff, tafs_core::approval::THIS_COMPUTER),
        ) {
            notice.append(&crate::approval::not_ready(&n));
        }
        // Its Card, then Start trying, with the key.
        self.trial_card(v, &sheet, over, &lines, &notice);
        sheet.column.append(&notice);
        sheet.dialog.present(Some(over));
    }

    /// The trial's Card in the start sheet, read when it opens (`trialCard`: tafs cloud's draft
    /// for it, then KIFF's), and Start trying wired to the key.
    fn trial_card(
        self: &Rc<Self>,
        v: &Version,
        sheet: &crate::sheet::Sheet,
        over: &gtk::Button,
        lines: &gtk::Box,
        notice: &gtk::Box,
    ) {
        if self.session().is_none() {
            // A screenshot's draft, from its file: drawn, and Start trying stays as it is.
            let file = DRAFT.with(|d| d.borrow().clone());
            if let Some(d) = file
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|b| tafs_core::drafts::AgentDraft::read(&b))
            {
                let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
                self.draw_card(&card, &d);
                sheet.column.append(&card);
            }
            return;
        }
        let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
        card.append(
            &gtk::Spinner::builder()
                .spinning(true)
                .halign(gtk::Align::Start)
                .build(),
        );
        sheet.column.append(&card);
        let error = text("", 13, 400, &["tafs-no"]);
        error.set_visible(false);
        sheet.column.append(&error);
        let slot = crate::approval::refusal_slot();
        sheet.column.append(&slot);
        let shown: Shown = Rc::default();
        // No Card of its own to try (tafs cloud's answer): its lines, and Start trying with no key.
        let cardless: Rc<RefCell<Option<Vec<String>>>> = Rc::default();
        let n = v.n;
        let start = sheet.confirm.clone();
        {
            let (me, card, error, shown, start, cardless, lines, notice) = (
                self.clone(),
                card.clone(),
                error.clone(),
                shown.clone(),
                start.clone(),
                cardless.clone(),
                lines.clone(),
                notice.clone(),
            );
            glib::spawn_future_local(async move {
                let read = match me
                    .send("POST", versions::try_path(&me.taf.id, n), None)
                    .await
                {
                    Ok(body) => match versions::read_try(&body) {
                        Some(versions::Tried::Draft(id)) => me.sheet_draft(&id).await,
                        Some(versions::Tried::Cardless(words)) => {
                            while let Some(c) = card.first_child() {
                                card.remove(&c);
                            }
                            if !words.is_empty() {
                                while let Some(c) = lines.first_child() {
                                    lines.remove(&c);
                                }
                                for line in &words {
                                    lines.append(&text(line, 14, 400, &["tafs-ink"]));
                                }
                            }
                            notice.set_visible(false);
                            *cardless.borrow_mut() = Some(words);
                            if let Some(start) = &start {
                                start.set_sensitive(true);
                            }
                            return;
                        }
                        None => Err(tafs_core::signin::plain_words(&me.w, 200).unwrap_or_default()),
                    },
                    Err(why) => Err(why),
                };
                match read {
                    Ok(d) if d.cards.is_some() => {
                        me.draw_card(&card, &d);
                        *shown.borrow_mut() = Some(d);
                        if let Some(start) = &start {
                            start.set_sensitive(me.key_confirms());
                        }
                    }
                    other => {
                        while let Some(c) = card.first_child() {
                            card.remove(&c);
                        }
                        let why = other.err().unwrap_or_default();
                        error.set_label(&if why.is_empty() {
                            me.l("version.trial_card_unreadable")
                        } else {
                            me.w.get(
                                "version.trial.card_not_read",
                                &[("n", &n.to_string()), ("why", &why)],
                            )
                            .unwrap_or_default()
                        });
                        error.set_visible(true);
                    }
                }
            });
        }
        let Some(start) = start else { return };
        let (me, dialog, over) = (self.clone(), sheet.dialog.clone(), over.clone());
        let label = start.label().unwrap_or_default();
        start.connect_clicked(move |b| {
            // No Card of its own: `PUT …/trial {n}`, nothing in KIFF and no key; only a trial
            // tafs cloud opens with no Card is taken for one.
            if cardless.borrow().is_some() {
                b.set_sensitive(false);
                b.set_label(&me.l("common.starting"));
                let (me, b, error, dialog, over, label) = (
                    me.clone(),
                    b.clone(),
                    error.clone(),
                    dialog.clone(),
                    over.clone(),
                    label.clone(),
                );
                glib::spawn_future_local(async move {
                    let opened = me
                        .send(
                            "PUT",
                            versions::trial_path(&me.taf.id),
                            Some(versions::open_trial_body(n, None)),
                        )
                        .await
                        .and_then(|body| {
                            versions::read_opened(&body)
                                .filter(|t| t.cardless)
                                .ok_or_else(|| {
                                    tafs_core::signin::plain_words(&me.w, 200).unwrap_or_default()
                                })
                        });
                    match opened {
                        Ok(t) => {
                            dialog.close();
                            me.trial(&t, &over);
                        }
                        Err(why) => {
                            error.set_label(
                                &me.w
                                    .get(
                                        "version.trial.not_started",
                                        &[("n", &n.to_string()), ("why", &why)],
                                    )
                                    .unwrap_or_default(),
                            );
                            error.set_visible(true);
                            b.set_label(&label);
                            b.set_sensitive(true);
                        }
                    }
                });
                return;
            }
            let Some(was) = shown.borrow().clone() else {
                return;
            };
            b.set_sensitive(false);
            b.set_label(&me.l("common.starting"));
            let (me, b, card, error, slot, shown, dialog, over, label) = (
                me.clone(),
                b.clone(),
                card.clone(),
                error.clone(),
                slot.clone(),
                shown.clone(),
                dialog.clone(),
                over.clone(),
                label.clone(),
            );
            glib::spawn_future_local(async move {
                let back = |b: &gtk::Button| {
                    b.set_label(&label);
                    b.set_sensitive(true);
                };
                error.set_visible(false);
                // What the owner read is what the key approves: changed since, read it again.
                let now = match me.sheet_draft(&was.id).await {
                    Ok(d) => d,
                    Err(why) => {
                        error.set_label(
                            &me.w
                                .get(
                                    "version.trial.cant_try",
                                    &[("n", &n.to_string()), ("why", &why)],
                                )
                                .unwrap_or_default(),
                        );
                        error.set_visible(true);
                        return back(&b);
                    }
                };
                if now.version != was.version {
                    me.draw_card(&card, &now);
                    *shown.borrow_mut() = Some(now);
                    error.set_label(&me.l("version.trial.changed"));
                    error.set_visible(true);
                    return back(&b);
                }
                // Signed only through `Act::confirm_draft`: never a Card whose words only KIFF can give, sent without them.
                let Some(act) = Act::confirm_draft(&now, true) else {
                    error.set_label(&me.l("approval.card_words_missing"));
                    error.set_visible(true);
                    return back(&b);
                };
                let what =
                    me.w.get(
                        "version.trial.prompt",
                        &[("n", &n.to_string()), ("taf", &me.taf.name)],
                    )
                    .ok();
                let opened: Rc<dyn Fn()> = {
                    let (me, b, error, dialog, over, draft) = (
                        me.clone(),
                        b.clone(),
                        error.clone(),
                        dialog.clone(),
                        over.clone(),
                        was.id.clone(),
                    );
                    Rc::new(move || {
                        let (me, b, error, dialog, over, draft) = (
                            me.clone(),
                            b.clone(),
                            error.clone(),
                            dialog.clone(),
                            over.clone(),
                            draft.clone(),
                        );
                        glib::spawn_future_local(async move {
                            me.opened(n, &draft, &b, &error, &dialog, &over).await;
                        });
                    })
                };
                crate::approval::refuse_then(&me.w, Mode::Kiff, &act, what, vec![], &slot, opened);
                back(&b);
            });
        });
    }

    /// The key's confirm went: only a KIFF that runs trials answers "trying", and anything else
    /// is never taken for a trial. Then tafs cloud opens it, and its chat opens.
    async fn opened(
        self: &Rc<Self>,
        n: i64,
        draft: &str,
        b: &gtk::Button,
        error: &gtk::Label,
        dialog: &adw::Dialog,
        over: &gtk::Button,
    ) {
        let say = |why: String| {
            error.set_label(&why);
            error.set_visible(true);
        };
        let trying = match self.draft(draft).await {
            Ok(d) if d.status == "trying" => true,
            Ok(d) if d.status == "confirmed" => {
                say(self.l("version.not_a_trial.confirmed"));
                false
            }
            Ok(d) => {
                say(self
                    .w
                    .get("version.not_a_trial.other", &[("status", &d.status)])
                    .unwrap_or_default());
                false
            }
            Err(why) => {
                say(self
                    .w
                    .get(
                        "version.trial.not_started",
                        &[("n", &n.to_string()), ("why", &why)],
                    )
                    .unwrap_or_default());
                false
            }
        };
        if !trying {
            b.set_sensitive(false);
            return;
        }
        let opened = self
            .send(
                "PUT",
                versions::trial_path(&self.taf.id),
                Some(versions::open_trial_body(n, Some(draft))),
            )
            .await
            .and_then(|body| {
                versions::read_opened(&body)
                    .ok_or_else(|| tafs_core::signin::plain_words(&self.w, 200).unwrap_or_default())
            });
        match opened {
            Ok(t) => {
                dialog.close();
                self.trial(&t, over);
            }
            Err(why) => say(self
                .w
                .get(
                    "version.trial.not_started",
                    &[("n", &n.to_string()), ("why", &why)],
                )
                .unwrap_or_default()),
        }
    }

    /// `installTrial`: KIFF's draft read first, so its Card stands on the question. A draft that can't be read, or that KIFF sent
    /// no words for, isn't asked about.
    fn install(
        self: &Rc<Self>,
        t: &OpenTrial,
        l: &versions::TrialLines,
        b: &gtk::Button,
        slot: &gtk::Box,
        dialog: &adw::Dialog,
        over: &gtk::Button,
    ) {
        let Some(draft) = t.card().map(str::to_string) else {
            return self.ask_install(t, l, None, b, slot, dialog, over);
        };
        b.set_sensitive(false);
        let (me, t, l, b, slot, dialog, over) = (
            self.clone(),
            t.clone(),
            l.clone(),
            b.clone(),
            slot.clone(),
            dialog.clone(),
            over.clone(),
        );
        glib::spawn_future_local(async move {
            let read = me.sheet_draft(&draft).await;
            b.set_sensitive(true);
            while let Some(said) = slot.first_child() {
                slot.remove(&said);
            }
            let why = match read {
                Ok(d) if d.confirmed() || Act::confirm_draft(&d, false).is_some() => {
                    return me.ask_install(&t, &l, Some(d), &b, &slot, &dialog, &over);
                }
                Ok(_) => me.l("approval.card_words_missing"),
                Err(why) => {
                    me.w.get(
                        "version.trial.install_unfinished",
                        &[("n", &t.n.to_string()), ("why", &why)],
                    )
                    .unwrap_or_default()
                }
            };
            slot.append(&text(&why, 13, 400, &["tafs-no"]));
            slot.set_visible(true);
        });
    }

    /// "Install version 3?", with the Card that its yes is for under it.
    fn install_question(
        &self,
        title: &str,
        body: &str,
        card: Option<gtk::Box>,
    ) -> adw::AlertDialog {
        let ask = adw::AlertDialog::new(Some(title), Some(body));
        if let Some(card) = card {
            let scroller = gtk::ScrolledWindow::new();
            scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
            scroller.set_propagate_natural_height(true);
            scroller.set_max_content_height(360);
            scroller.set_child(Some(&card));
            ask.set_extra_child(Some(&scroller));
        }
        ask.add_response("cancel", &self.l("common.cancel"));
        ask.add_response("install", &self.l("version.install"));
        ask.set_response_appearance("install", adw::ResponseAppearance::Suggested);
        ask.set_default_response(Some("cancel"));
        ask.set_close_response("cancel");
        ask
    }

    /// Before a phone is called for version `n`: tafs cloud makes it ready, and what would refuse the yes is said here, with nobody
    /// called. Then its Card is shown and asked about (`shows`), unless the card that was pressed showed it already; and
    /// only then `call`.
    fn ready_then(
        self: &Rc<Self>,
        b: &gtk::Button,
        n: i64,
        slot: &gtk::Box,
        shows: Option<Shows>,
        call: Rc<dyn Fn(Option<versions::Agreed>)>,
    ) {
        while let Some(c) = slot.first_child() {
            slot.remove(&c);
        }
        b.set_sensitive(false);
        self.pressed.set(true);
        let (me, b, slot) = (self.clone(), b.clone(), slot.clone());
        glib::spawn_future_local(async move {
            let ready = match me
                .send(
                    "POST",
                    versions::ready_path(&me.taf.id, n),
                    Some(b"{}".to_vec()),
                )
                .await
            {
                Err(why) => Err(why),
                Ok(body) => versions::read_ready(&body)
                    .ok_or_else(|| tafs_core::signin::plain_words(&me.w, 200).unwrap_or_default()),
            };
            // The Card still to sign; or the version's own, which has its yes already.
            let own = shows.as_ref().and_then(|s| s.card.as_deref());
            let made = match ready.map(|r| r.shown(own)) {
                Err(why) => Err(why),
                Ok(Some(id)) => me.sheet_draft(&id).await.map(Some),
                Ok(None) => Ok(None),
            };
            b.set_sensitive(true);
            me.pressed.set(false);
            let draft = match made {
                Ok(d) => d,
                Err(why) => {
                    let said =
                        me.w.get(
                            "version.cant_go_live",
                            &[("n", &n.to_string()), ("why", &why)],
                        )
                        .unwrap_or(why);
                    slot.append(&text(&said, 13, 400, &["tafs-no"]));
                    slot.set_visible(true);
                    return;
                }
            };
            let Some(shows) = shows else {
                return call(None);
            };
            let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
            match &draft {
                Some(d) => me.draw_card(&card, d),
                // It brings no Card: the taf's stays as it is.
                None => card.append(&text(&me.l("version.unchanged"), 14, 400, &["tafs-ink"])),
            }
            let title =
                me.w.get("version.install_title", &[("version", &n.to_string())])
                    .unwrap_or_default();
            let ask = me.install_question(&title, &shows.note, Some(card));
            let agreed = draft.map(|d| versions::Agreed {
                n,
                draft: d.id,
                version: d.version,
            });
            ask.connect_response(None, move |_, response| {
                if response == "install" {
                    call(agreed.clone());
                }
            });
            ask.present(Some(&b));
        });
    }

    /// Asked with the Card as `read`; not confirmed live yet, the key approves KIFF's confirm of that very draft; then tafs cloud
    /// installs it (the version goes live, the trial ends) and the sheet closes.
    #[allow(clippy::too_many_arguments)]
    fn ask_install(
        self: &Rc<Self>,
        t: &OpenTrial,
        l: &versions::TrialLines,
        read: Option<tafs_core::drafts::AgentDraft>,
        b: &gtk::Button,
        slot: &gtk::Box,
        dialog: &adw::Dialog,
        over: &gtk::Button,
    ) {
        let card = read.as_ref().map(|d| {
            let card = gtk::Box::new(gtk::Orientation::Vertical, 8);
            self.draw_card(&card, d);
            card
        });
        let ask = self.install_question(&l.install_title, &l.install_body, card);
        let (me, t, slot, dialog, over) = (
            self.clone(),
            t.clone(),
            slot.clone(),
            dialog.clone(),
            over.clone(),
        );
        ask.connect_response(None, move |_, response| {
            if response != "install" {
                return;
            }
            let read = read.clone();
            let (me, t, slot, dialog, over) = (
                me.clone(),
                t.clone(),
                slot.clone(),
                dialog.clone(),
                over.clone(),
            );
            glib::spawn_future_local(async move {
                let installed: Rc<dyn Fn()> = {
                    let (me, t, slot, dialog, over) = (
                        me.clone(),
                        t.clone(),
                        slot.clone(),
                        dialog.clone(),
                        over.clone(),
                    );
                    Rc::new(move || {
                        let (me, t, slot, dialog, over) = (
                            me.clone(),
                            t.clone(),
                            slot.clone(),
                            dialog.clone(),
                            over.clone(),
                        );
                        glib::spawn_future_local(async move {
                            match me
                                .send("POST", versions::install_path(&me.taf.id), None)
                                .await
                            {
                                // Live: the trial ends, and Coach's held install of it is answered.
                                Ok(_) => {
                                    dialog.close();
                                    me.answer_held_install(t.n, over.upcast_ref());
                                }
                                Err(why) => {
                                    slot.append(&text(
                                        &me.w
                                            .get(
                                                "version.trial.install_unfinished",
                                                &[("n", &t.n.to_string()), ("why", &why)],
                                            )
                                            .unwrap_or_default(),
                                        13,
                                        400,
                                        &["tafs-no"],
                                    ));
                                    slot.set_visible(true);
                                }
                            }
                        });
                    })
                };
                let what =
                    me.w.get(
                        "version.prompt.install",
                        &[("n", &t.n.to_string()), ("taf", &me.taf.name)],
                    )
                    .ok();
                // No Card of its own: nothing in KIFF to confirm, so the install itself is what
                // the key approves, and tafs cloud has KIFF check it.
                let Some(d) = read else {
                    let done: Rc<dyn Fn()> = {
                        let (me, n, dialog, over) = (me.clone(), t.n, dialog.clone(), over.clone());
                        Rc::new(move || {
                            dialog.close();
                            me.answer_held_install(n, over.upcast_ref());
                        })
                    };
                    crate::approval::refuse_then(
                        &me.w,
                        Mode::Kiff,
                        &Act::InstallTrial {
                            taf: me.taf.id.clone(),
                        },
                        what,
                        vec![],
                        &slot,
                        done,
                    );
                    return;
                };
                if d.confirmed() {
                    return installed();
                }
                // Signed only through `Act::confirm_draft`, on the draft that stood on the question: KIFF refuses it once it changed.
                if let Some(act) = Act::confirm_draft(&d, false) {
                    crate::approval::refuse_then(
                        &me.w,
                        Mode::Kiff,
                        &act,
                        what,
                        vec![],
                        &slot,
                        installed,
                    );
                }
            });
        });
        ask.present(Some(b));
    }

    /// `TrialScreen`: the bar (trying, not live, Go back and Install with their asks), what the
    /// trial is before its first message, and the trial's own chat.
    fn trial(self: &Rc<Self>, t: &OpenTrial, over: &gtk::Button) {
        let Ok(l) = versions::trial_lines(&self.w, t, &self.taf.name) else {
            return;
        };
        let sheet = crate::sheet::new(
            &self
                .w
                .get(
                    "version.trial.chat_name",
                    &[("taf", &self.taf.name), ("n", &t.n.to_string())],
                )
                .unwrap_or_default(),
            &self.l("common.done"),
            None,
            720,
        );
        let bar = gtk::Box::new(gtk::Orientation::Vertical, 8);
        bar.add_css_class("tafs-trial-bar");
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        head.append(&text(&l.trying, 15, 600, &["tafs-ink"]));
        head.append(&tag(&l.not_live, "amber"));
        bar.append(&head);
        let buttons = crate::widgets::wrap_row(8);
        buttons.set_homogeneous(true);
        let slot = crate::approval::refusal_slot();
        let back = outline(&l.go_back);
        back.add_css_class("tafs-no");
        {
            let (w, slot, title, body, yes) = (
                self.w.clone(),
                slot.clone(),
                l.go_back_title.clone(),
                l.go_back_body.clone(),
                l.go_back.clone(),
            );
            // KIFF's trial Card ended with the key; none for a trial with no Card of its own.
            let act = t.card().map(|draft| Act::EndTrial {
                draft: draft.to_string(),
            });
            // Then tafs cloud's trial, as the session, and the sheet closes.
            let ended: Rc<dyn Fn()> = {
                let (me, slot, dialog) = (self.clone(), slot.clone(), sheet.dialog.clone());
                Rc::new(move || {
                    let (me, slot, dialog) = (me.clone(), slot.clone(), dialog.clone());
                    glib::spawn_future_local(async move {
                        match me
                            .send("DELETE", versions::trial_path(&me.taf.id), None)
                            .await
                        {
                            Ok(_) => {
                                dialog.close();
                            }
                            Err(why) => {
                                slot.append(&text(
                                    &me.w
                                        .get("version.trial.not_ended", &[("why", &why)])
                                        .unwrap_or(why),
                                    13,
                                    400,
                                    &["tafs-no"],
                                ));
                                slot.set_visible(true);
                            }
                        }
                    });
                })
            };
            back.connect_clicked(move |b| {
                ask(
                    &w,
                    b,
                    &title,
                    &body,
                    &yes,
                    true,
                    act.clone(),
                    &slot,
                    ended.clone(),
                )
            });
        }
        crate::widgets::in_row(&buttons, &back);
        // Install: asked, then KIFF's confirm of the draft goes live with this computer's key or on
        // the phone, then tafs cloud installs it. With no Card of its own, the key approves the
        // install itself; without one, disabled, with why under the bar.
        let keyed = match t.card() {
            // Its yes is KIFF's confirm of the draft, which a phone draws with its Card: asked there where there's no key here.
            Some(_) => self.key_confirms() || self.asks_phone(),
            // The install itself is what's signed, and no phone draws that yet.
            None => self.key_approves(&Act::InstallTrial {
                taf: self.taf.id.clone(),
            }),
        };
        let install = outline(&l.install);
        install.set_sensitive(keyed);
        {
            let (me, t, l, slot, dialog, over) = (
                self.clone(),
                t.clone(),
                l.clone(),
                slot.clone(),
                sheet.dialog.clone(),
                over.clone(),
            );
            install.connect_clicked(move |b| me.install(&t, &l, b, &slot, &dialog, &over));
        }
        crate::widgets::in_row(&buttons, &install);
        bar.append(&buttons);
        // Why it can't go from here, unless this computer's security key approves it.
        if let (false, Ok(Some(n))) = (
            keyed,
            tafs_core::approval::notice(&self.w, Mode::Kiff, tafs_core::approval::THIS_COMPUTER),
        ) {
            bar.append(&crate::approval::not_ready(&n));
        }
        bar.append(&slot);
        sheet.column.append(&bar);
        let guide = gtk::Box::new(gtk::Orientation::Vertical, 8);
        for line in &l.guide {
            guide.append(&text(line, 14, 400, &["tafs-ink"]));
        }
        guide.append(&text(&l.guide_foot, 13, 400, &["tafs-soft"]));
        sheet.column.append(&guide);
        let chat = crate::taf_chat::pane(
            self.w.clone(),
            crate::taf_chat::ChatTaf {
                id: self.taf.id.clone(),
                name: self.taf.name.clone(),
                ask_coach: false,
                held: vec![],
                trial: true,
                reread: None,
                record: vec![],
                doors: crate::doors::DoorsSource::None,
                activity: None,
            },
            self.taf.chat.clone(),
        );
        chat.set_size_request(-1, 420);
        sheet.column.append(&chat);
        // Before its first message only, what this trial is and what to try (kiff/tafs#247).
        let g = guide.downgrade();
        crate::taf_chat::on_drawn(
            &chat,
            Rc::new(move |any| {
                if let Some(g) = g.upgrade() {
                    g.set_visible(!any);
                }
            }),
        );
        sheet.dialog.present(Some(over));
    }
}

/// Install this version, or Finish: the switch the device begins and signs.
fn version_act(taf: &str, n: i64) -> Act {
    Act::MakeLive {
        taf: taf.to_string(),
        version: n,
    }
}

/// A tag after a version's number: "Live now" in green, "Trying" or "not live" in amber.
fn tag(words: &str, tone: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(words));
    l.add_css_class("tafs-version-tag");
    l.add_css_class(tone);
    l.set_valign(gtk::Align::Center);
    l
}

/// An ask before a signed act (`confirmationDialog`): its title, its words, and its yes. The yes
/// has the security key approve `act` and then runs `then`, or says this computer can't approve,
/// in `slot`, and nothing is sent; with no act to sign, it runs `then` straight away.
#[allow(clippy::too_many_arguments)]
fn ask(
    w: &Rc<WordBook>,
    over: &gtk::Button,
    title: &str,
    body: &str,
    yes: &str,
    destructive: bool,
    act: Option<Act>,
    slot: &gtk::Box,
    then: Rc<dyn Fn()>,
) {
    let a = adw::AlertDialog::new(Some(title), Some(body));
    a.add_response("no", &w.line("common.cancel").unwrap_or_default());
    a.add_response("yes", yes);
    if destructive {
        a.set_response_appearance("yes", adw::ResponseAppearance::Destructive);
    }
    a.set_default_response(Some("no"));
    a.set_close_response("no");
    let (w, slot) = (w.clone(), slot.clone());
    a.connect_response(None, move |_, r| {
        if r != "yes" {
            return;
        }
        match &act {
            Some(act) => {
                crate::approval::refuse_then(&w, Mode::Kiff, act, None, vec![], &slot, then.clone())
            }
            None => then(),
        }
    });
    a.present(Some(over));
}

#[cfg(test)]
mod tests {
    /// A yes can take longer than it's waited for, and then "Finish" stands over a version that's live by now: with the versions
    /// not read first, its person was asked for a second yes that nothing needs.
    /// Attack: a version is installed after its try with a yes to a Card that isn't on the question, or to another than the one
    /// that is. Every yes to a draft here is given under its Card.
    #[test]
    fn a_tried_version_is_installed_under_its_card() {
        let page = include_str!("versions.rs")
            .split("mod tests")
            .next()
            .unwrap();
        let ask = page.split("    fn ask_install(").nth(1).unwrap();
        let ask = ask.split("\n    }\n").next().unwrap();
        let at = |what: &str| ask.find(what).unwrap_or_else(|| panic!("no {what}"));
        assert!(at("self.draw_card(&card, d);") < at("ask.connect_response("));
        assert!(at("ask.connect_response(") < at("Act::confirm_draft(&d, false)"));
        assert!(
            !ask.contains(".draft("),
            "what stood there is what's signed"
        );
        // The two others: a version's own Card, and a try's.
        assert_eq!(page.matches("Act::confirm_draft(").count(), 4);
        assert_eq!(page.matches("draw_card(&card, ").count(), 6);
        // Every sheet a version is signed on is drawn from a draft that says what's signed; what came of a yes is read as it is.
        assert_eq!(page.matches(".sheet_draft(").count(), 5);
        assert_eq!(page.matches("me.draft(").count(), 0);
        assert_eq!(page.matches("self.draft(").count(), 2);
        // Without a key it's asked of the phone; a try, which no phone draws, isn't.
        let bar = page.split("    fn trial(").nth(1).unwrap();
        assert!(bar.contains("Some(_) => self.key_confirms() || self.asks_phone(),"));
        // Asked for in two places: Install after a try, and Install of a version, made ready first (`ready_then`).
        assert_eq!(page.matches("self.asks_phone()").count(), 2);
        // And before a Card's ask goes by itself (`finish_card`).
        assert_eq!(page.matches("me.asks_phone()").count(), 1);
    }

    #[test]
    fn finish_looks_before_it_asks() {
        let page = include_str!("versions.rs")
            .split("mod tests")
            .next()
            .unwrap();
        assert_eq!(page.matches("me.finish(b, n, &slot, &body)").count(), 1);
        // Asked for as it's pressed in one place alone: Install, on a version that isn't under way.
        // And on a change's card in Coach's chat, once its version was looked at.
        assert_eq!(page.matches("me.install_version(").count(), 3);
        let card = page.split("pub fn yes_on_card(").nth(1).unwrap();
        let at = |what: &str| card.find(what).unwrap_or_else(|| panic!("no {what}"));
        assert!(at("read(&me.w") < at("came_of_yes(n, false)"));
        assert!(at("came_of_yes(n, false)") < at("me.install_version("));
        // Both ways to the phone take the button away.
        let install = page.split("    fn install_version(").nth(1).unwrap();
        let install = install.split("\n    }\n").next().unwrap();
        assert_eq!(install.matches("crate::approval::refuse(").count(), 2);
        assert_eq!(install.matches("ask_phone::in_place_of(").count(), 2);
        // Where the phone is asked, tafs cloud makes the version ready first, and its Card is read and asked about here.
        let at = |what: &str| install.find(what).unwrap_or_else(|| panic!("no {what}"));
        assert!(at("if self.asks_phone() {") < at("return self.ready_then("));
        assert!(at("return self.ready_then(") < at("return call(None);"));
        let ready = page.split("    fn ready_then(").nth(1).unwrap();
        let ready = ready.split("\n    }\n").next().unwrap();
        assert_eq!(ready.matches("call(").count(), 2);
        let at = |what: &str| ready.find(what).unwrap_or_else(|| panic!("no {what}"));
        assert!(at("versions::ready_path(") < at("me.sheet_draft(&id)"));
        assert!(at("r.shown(own)") < at("me.sheet_draft(&id)"));
        assert!(at("me.sheet_draft(&id)") < at("version.cant_go_live"));
        assert!(at("version.cant_go_live") < at("return call(None);"));
        assert!(at("me.draw_card(&card, d)") < at("if response == \"install\""));
        // The card in Coach's chat showed it already; the list and Finish show it now.
        assert_eq!(page.matches("&slot, None, Ends").count(), 1);
        let finish = page.split("fn finish(").nth(1).unwrap();
        let finish = finish.split("\n    }\n").next().unwrap();
        let at = |what: &str| finish.find(what).unwrap_or_else(|| panic!("no {what}"));
        assert!(at("read(&me.w") < at("came_of_yes(n, false)"));
        assert!(at("came_of_yes(n, false)") < at("return me.draw("));
        assert!(at("return me.draw(") < at("me.install_version("));
    }

    /// After the version's yes the page asks for its Card by itself: under the draft that stood on the question, at the first drawing
    /// after that yes and at no other, and while the page is shown. A no leaves nothing to go by: the yes alone sets it.
    #[test]
    fn a_cards_ask_goes_by_itself_once_after_the_versions_yes() {
        let page = include_str!("versions.rs")
            .split("mod tests")
            .next()
            .unwrap();
        let part = |name: &str| {
            let f = page
                .split(name)
                .nth(1)
                .unwrap_or_else(|| panic!("no {name}"));
            f.split("\n    }\n").next().unwrap()
        };
        let at = |of: &str, what: &str| of.find(what).unwrap_or_else(|| panic!("no {what}"));
        // Set in one place: what runs once the phone said yes.
        assert_eq!(page.matches("agreed.borrow_mut()").count(), 1);
        let install = part("    fn install_version(");
        let then = at(install, "let then: crate::approval::Then");
        assert!(then < at(install, "*opener.agreed.borrow_mut() = agreed.clone();"));
        assert!(at(install, "agreed.borrow_mut()") < at(install, "&slot, then);"));
        // Gone at the next drawing, whatever that shows.
        assert_eq!(page.matches("self.agreed.take()").count(), 1);
        let draw = part("    fn draw(self");
        assert!(at(draw, "self.agreed.take()") < at(draw, "match read {"));
        // The very draft, the phone's to answer, and a page that's still shown.
        let card = part("    fn finish_card(");
        assert!(at(card, "a.still_asks(n, &d)") < at(card, "&& me.asks_phone()"));
        assert!(at(card, "finish.connect_clicked(") < at(card, "if goes_on && page.is_mapped() {"));
        assert_eq!(page.matches("finish.emit_clicked()").count(), 1);
        // The question's own draft is what the yes carries.
        let ready = part("    fn ready_then(");
        assert!(at(ready, "draft: d.id,") < at(ready, "call(agreed.clone());"));
        assert!(ready.contains("return call(None);"));
    }

    /// Attack: Decline on one card and not on the other, or one that signs, ends nothing, or leaves the phone asking. One piece of
    /// code draws it: on Coach's two cards and beside Install.
    #[test]
    fn a_no_to_a_version_is_one_piece_of_code_in_three_places() {
        let code = |file: &'static str| file.split("mod tests").next().unwrap();
        let (page, coach) = (code(include_str!("versions.rs")), include_str!("coach.rs"));
        assert_eq!(page.matches("versions::decline_path(").count(), 1);
        assert_eq!(coach.matches("crate::versions::decline_button(").count(), 1);
        assert_eq!(coach.matches("&decline(page, no, &slot)").count(), 2);
        assert_eq!(page.matches("no = Some(decline_button(").count(), 1);
        // Three side by side don't fit in Coach's panel, in any language.
        let row = page.split("for row in &l.rows {").nth(1).unwrap();
        assert!(row.contains("r.append(&no);") && !row.contains("buttons.append(&no"));
        let button = page.split("pub fn decline_button(").nth(1).unwrap();
        let button = button.split("\n}\n").next().unwrap();
        let at = |what: &str| button.find(what).unwrap_or_else(|| panic!("no {what}"));
        assert!(at("versions::read_declined(n, &body)") < at("ask_phone::take_back("));
        assert!(at("ask_phone::take_back(") < at("coach::said_no(&me.taf.id, &no);"));
        assert!(at("coach::said_no(") < at("done(no);"));
        assert!(!button.contains("approve") && !button.contains("refuse("));
        // A read that fails after the no leaves what tafs cloud answered.
        assert!(page.contains("Read::Failed(_) => me.draw(&body, Read::Got(Box::new(was))),"));
        let told = coach.split("pub fn said_no(").nth(1).unwrap();
        let told = told.split("\n}\n").next().unwrap();
        assert!(told.find("v.declined(no);").unwrap() < told.find("page.draw();").unwrap());
    }

    /// Attack: a version that got its no on the phone keeps Install and Decline on a page that stands open here; or the look that
    /// takes them away does so under somebody's question, or while their phone is asked.
    #[test]
    fn an_open_page_looks_again_once_home_was_read() {
        let page = include_str!("versions.rs")
            .split("mod tests")
            .next()
            .unwrap();
        let (coach, shell) = (include_str!("coach.rs"), include_str!("shell.rs"));
        assert_eq!(shell.matches("crate::versions::home_read();").count(), 1);
        assert_eq!(shell.matches("crate::coach::home_read(").count(), 1);
        let look = page.split("pub fn home_read()").nth(1).unwrap();
        let look = look.split("\n}\n").next().unwrap();
        assert_eq!(
            look.matches("me.in_hand(&body)").count(),
            2,
            "before the read and after it"
        );
        assert!(look.find("let same = ").unwrap() < look.find("me.draw(").unwrap());
        assert!(
            !look.contains("Read::Failed"),
            "a look that failed leaves the page"
        );
        let hand = page.split("fn in_hand(").nth(1).unwrap();
        let hand = hand.split("\n    }\n").next().unwrap();
        for what in [
            "self.pressed",
            "self.agreed",
            "visible_dialog()",
            "asks_a_phone(",
        ] {
            assert!(hand.contains(what), "{what}");
        }
        let read = coach.split("pub fn home_read(").nth(1).unwrap();
        let read = read.split("\n}\n").next().unwrap();
        assert!(read.contains("versions_moved()") && read.contains("page.read_versions("));
        assert_eq!(
            page.matches("of_version(").count(),
            3,
            "in the row, on its own line, and what it is"
        );
        // Go on, Try and Install: each put in with its number.
        assert_eq!(page.matches("in_versions_row(&buttons, &").count(), 3);
    }

    /// Attack: the row wraps each button in a place of its own, the place is told the version, and a screen reader hears "Install"
    /// alone on every row.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn a_versions_button_itself_says_which_version() {
        use gtk::prelude::*;
        let said = |w: &gtk::Widget| unsafe {
            gtk::ffi::gtk_test_accessible_has_relation(
                w.upcast_ref::<gtk::Accessible>().as_ptr(),
                gtk::ffi::GTK_ACCESSIBLE_RELATION_DESCRIBED_BY,
            ) != 0
        };
        let (row, number) = (
            crate::widgets::wrap_row(8),
            gtk::Label::new(Some("Version 2")),
        );
        let install = gtk::Button::with_label("Install");
        assert!(!said(install.upcast_ref()));
        super::in_versions_row(&row, &install, &number);
        assert!(said(install.upcast_ref()));
        assert!(!said(&install.parent().unwrap()));
    }
}
