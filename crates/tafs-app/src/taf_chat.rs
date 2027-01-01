//! A taf's chat on its page's Chat tab (`TafChatView`), for a taf tafs cloud runs, signed in with
//! KIFF: its thread as tafs cloud reads it, drawn as the iPad draws it, with the message box. The
//! owner writes to the taf as the session, unsigned: a message into its live chat, or, while it
//! works, words to its run; Stop cancels the run. An answer is drawn as it streams; while nothing
//! streams and the taf owes an answer or works, the thread is read again, backing off
//! (`followChat`'s plain reads). What the chat
//! holds is kept per taf while the app runs, so the page drawn again keeps it. The lines are
//! `tafs-core/src/taf_chat.rs`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::glib;
use tafs_core::chat_links::LinkFrom;
use tafs_core::coach_send::{self, Delivery, Refusal, Steered, Submit};
use tafs_core::needs_you::CardLines;
use tafs_core::taf_chat::{
    self, ChatLines, Line, Polls, SendRefused, TafChat, TafThread, UnsentLines, Whose,
};
use tafs_core::words::WordBook;

use crate::chat::{owner, Composer};
use crate::widgets::{outline, panel, symbol, text};

/// Where a taf's chat is read from, and where what's written goes.
#[derive(Clone)]
pub enum ChatSource {
    /// tafs cloud, as the session. `signed_out` is called when tafs cloud says the session is over.
    Cloud {
        token: String,
        languages: Vec<&'static str>,
        signed_out: Rc<dyn Fn()>,
    },
    /// A thread as tafs cloud answers it, from a file (`--chat`): nothing is read again or sent.
    /// `report`: Report this answer opens over its last answer that can be reported (`--report`).
    File {
        thread: std::path::PathBuf,
        report: bool,
        /// A stream's events (`--chat-stream`): an answer as it streams, after the thread.
        stream: Option<std::path::PathBuf>,
        /// What it's handling (`--handling`), the list's page as tafs cloud answers it, and
        /// whether it opens at once (`--open-handling`).
        handling: Option<(std::path::PathBuf, bool)>,
    },
    /// The sample's chat (`sampleReply`): nothing is read or sent. `now_line`: what the taf is
    /// doing, for its hello; `done`, its Record lines' titles, newest first; `waiting`, its calls
    /// waiting on the owner; `beat_ms`, half of how long it takes to answer (0: at once).
    Sample {
        now_line: String,
        done: Vec<String>,
        waiting: usize,
        beat_ms: u64,
    },
    /// No chat here: a taf tafs cloud doesn't run.
    None,
}

impl ChatSource {
    pub fn is_none(&self) -> bool {
        matches!(self, ChatSource::None)
    }
}

/// The taf the chat is with.
pub struct ChatTaf {
    /// Its id at tafs cloud.
    pub id: String,
    pub name: String,
    /// May use Coach and manages it: its Ask Coach cards offer Ask Coach.
    pub ask_coach: bool,
    /// Its held calls' cards, as Needs you draws them, placed where they were held.
    pub held: Vec<CardLines>,
    /// Its open trial's own chat (`TrialScreen`), not the taf's: read and sent at the trial's
    /// paths, kept apart, and with no files.
    pub trial: bool,
    /// How its held calls are read again, from KIFF, for a tafs cloud taf.
    pub reread: Option<HeldReread>,
    /// Its Record lines as the page had them (`entries(for:)`): what became of its calls, until
    /// KIFF's activity is read again here.
    pub record: Vec<tafs_core::record::Entry>,
    /// Where its doors are read, where tafs cloud offers doors (`doorsOffered`): their knocks sit
    /// among the messages. None for a trial's chat.
    pub doors: crate::doors::DoorsSource,
    /// What the running list's rows open on the taf's page: none where the chat isn't on one.
    pub activity: Option<crate::running_list::ChatActivity>,
}

/// What reading a taf's held calls again takes (`refresh`'s, for this taf): its KIFF agent, and
/// what its cards show of it.
#[derive(Clone)]
pub struct HeldReread {
    pub agent: String,
    pub key: String,
    pub name: String,
    pub initial: String,
    pub color: i64,
    /// When its newest run began, by the Home this was made from.
    pub last_run: Option<chrono::DateTime<chrono::Utc>>,
    /// May answer held calls (`canAnswerHolds`).
    pub may_answer: tafs_core::needs_you::MayAnswer,
    /// Manages Cards (`canManageCards`): Extra room on a call over a total.
    pub manages_cards: bool,
    /// KIFF names `holds.allow`: "Allow this from now on" is live.
    pub allow_live: bool,
}

impl ChatTaf {
    /// What the app keeps its chat and draft under: the trial's apart from the taf's.
    fn key(&self) -> String {
        if self.trial {
            format!("trial:{}", self.id)
        } else {
            self.id.clone()
        }
    }
}

/// When a taf's chat, as kept while the app runs, last had a message: Home's order counts it as
/// the taf being used (`byRecent`'s `chats`). None for a chat not opened since the app started.
pub fn last_message_at(key: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    CHATS.with(|c| {
        c.borrow()
            .get(key)
            .and_then(|chat| chat.borrow().thread.messages.iter().map(|m| m.at).max())
    })
}

/// Whether a sample taf is paused now (`state == .paused`), for its Setup's Pause or Resume.
pub fn sample_paused_now(key: &str) -> bool {
    sample_paused(key) == Some(true)
}

/// What hears a sample taf's pause: true while it's still there to hear it.
type PauseSeen = Box<dyn Fn() -> bool>;

/// `seen` hears each pause or resume of a sample taf, until it answers false.
pub fn on_sample_pause_seen(seen: impl Fn() -> bool + 'static) {
    SAMPLE_PAUSE_SEEN.with(|s| s.borrow_mut().push(Box::new(seen)));
}

/// A sample taf paused or set back to work (its Setup): its page's state draws it again
/// at once; one that answers false is gone and is dropped.
fn sample_pause_seen() {
    let seen = SAMPLE_PAUSE_SEEN.with(|s| std::mem::take(&mut *s.borrow_mut()));
    let kept: Vec<PauseSeen> = seen.into_iter().filter(|f| f()).collect();
    SAMPLE_PAUSE_SEEN.with(|s| {
        let mut s = s.borrow_mut();
        let added = std::mem::take(&mut *s);
        *s = kept;
        s.extend(added);
    });
}

/// `togglePause` on a sample taf from its Setup: paused, or back to work. The sidebar's row says
/// so at once (`shell::reread_home`).
pub fn toggle_sample_pause(key: &str) -> bool {
    let paused = !sample_paused_now(key);
    SAMPLE_PAUSED.with(|s| s.borrow_mut().insert(key.to_string(), paused));
    crate::shell::reread_home();
    sample_pause_seen();
    paused
}

/// How often a chat that isn't on screen is looked at while something waits in it.
const AWAY: Duration = Duration::from_secs(5);

thread_local! {
    /// Each sample taf the owner paused (true) or set back to work (false) from its Setup, by its
    /// key: kept while the app runs, as the sample keeps no chats either.
    static SAMPLE_PAUSED: RefCell<HashMap<String, bool>> = RefCell::new(HashMap::new());
    /// What else shows a sample taf's pause (its page's state chip), each kept while it's there:
    /// one that answers false is gone and is dropped.
    static SAMPLE_PAUSE_SEEN: RefCell<Vec<PauseSeen>> = RefCell::default();
    /// Each taf's chat as the app holds it (`chats`, `chatStates`), by its id at tafs cloud: kept
    /// while the app runs, so its page drawn again keeps what was sent and not sent.
    static CHATS: RefCell<HashMap<String, Rc<RefCell<TafChat>>>> = RefCell::new(HashMap::new());
    /// What the owner is typing to each taf, not sent yet.
    static DRAFTS: RefCell<HashMap<String, String>> = RefCell::new(HashMap::new());
    /// The files picked for it, by the same key: its page is made again at each visit, and they stay.
    static TRAYS: RefCell<HashMap<String, Rc<crate::attach::Tray>>> = RefCell::default();
    /// A chat's page while a message waits in it, on screen or not: it goes by itself from there too.
    static WAITS: RefCell<HashMap<String, Rc<Page>>> = RefCell::new(HashMap::new());
    /// Each taf's chat page while it's open, to draw again when something changes it from
    /// elsewhere (an approval that landed after its run ended).
    static OPEN: RefCell<HashMap<String, std::rc::Weak<Page>>> = RefCell::new(HashMap::new());
}

/// Coach's card hands this taf the person's words (`ask_taf`): ahead of what's in its box, never
/// twice, and nothing is sent; its chat, if it's open, shows them at once.
pub fn bring(taf: &str, words: &str) {
    let now = DRAFTS.with(|d| {
        let mut d = d.borrow_mut();
        let now = tafs_core::taf_chat::brought(words, d.get(taf).map_or("", String::as_str));
        d.insert(taf.to_string(), now.clone());
        now
    });
    if let Some(page) = OPEN.with(|o| o.borrow().get(taf).and_then(|p| p.upgrade())) {
        page.composer.set_draft(&now);
    }
}

/// An approval given on a held card landed after its run had ended (`runEndedAfterApproval`):
/// tafs cloud's words in the taf's chat, with Retry on the owner's last message, drawn again if
/// it's open. A chat not opened yet reads its thread when it opens, as before.
pub fn run_ended_after_approval(taf: &str, words: &str) {
    let Some(chat) = CHATS.with(|c| c.borrow().get(taf).cloned()) else {
        return;
    };
    if !chat.borrow_mut().run_ended_after_approval(words) {
        return;
    }
    if let Some(page) = OPEN.with(|o| o.borrow().get(taf).and_then(|p| p.upgrade())) {
        page.draw();
    }
}

/// A sample taf as its Setup left it: paused (true), set back to work (false), or as it was.
pub fn sample_paused(key: &str) -> Option<bool> {
    SAMPLE_PAUSED.with(|s| s.borrow().get(key).copied())
}

/// Home was read again, as it is once a held call came or was answered anywhere: a chat that stands open and shows other held calls
/// than Home has, or whose taf began a run since, reads them and its thread again, and follows the taf anew. Without it a yes given
/// on the phone, after the two minutes a chat looks by itself, left it offering Approve for a call that was made, with the taf's
/// answer missing; and what a taf did at its hour came only once it was opened again.
pub fn home_read(tafs: &[crate::taf::TafPage]) {
    let open: Vec<_> = OPEN.with(|o| o.borrow().values().filter_map(|p| p.upgrade()).collect());
    for page in open.into_iter().filter(|p| p.open()) {
        let Some(key) = page.taf.reread.as_ref().map(|r| &r.key) else {
            continue;
        };
        let Some(home) = tafs.iter().find(|t| &t.key == key) else {
            continue;
        };
        let shown = page.held.borrow();
        let same = same_calls(
            shown.iter().map(|h| h.record.as_str()),
            home.held.iter().map(|h| h.record.as_str()),
        );
        drop(shown);
        let ran = home.held_reread.as_ref().and_then(|r| r.last_run);
        let ran_since = page.last_run.replace(ran) != ran;
        if same && !ran_since {
            continue;
        }
        glib::spawn_future_local(async move {
            page.reread_held().await;
            // A stream shows what the taf does, and reads the thread itself.
            if page.chat.borrow().live.is_none() {
                page.load_now().await;
                page.polls.borrow_mut().seen_again();
            }
            if page.open() {
                page.draw();
            }
        });
    }
}

/// Whether two lists hold the same calls, in any order.
fn same_calls<'a>(a: impl Iterator<Item = &'a str>, b: impl Iterator<Item = &'a str>) -> bool {
    let (mut a, mut b): (Vec<_>, Vec<_>) = (a.collect(), b.collect());
    a.sort_unstable();
    b.sort_unstable();
    a == b
}

/// How many messages wait for the internet in the tafs' chats, on screen or not.
pub fn waiting() -> usize {
    CHATS.with(|c| {
        c.borrow()
            .values()
            .filter_map(|chat| chat.try_borrow().ok())
            .map(|chat| tafs_core::waiting::count(&chat.unsent))
            .sum()
    })
}

/// Signed out: nothing written for the last account stays.
pub fn forget() {
    SAMPLE_PAUSED.with(|s| s.borrow_mut().clear());
    SAMPLE_PAUSE_SEEN.with(|s| s.borrow_mut().clear());
    CHATS.with(|c| c.borrow_mut().clear());
    DRAFTS.with(|d| d.borrow_mut().clear());
    TRAYS.with(|t| t.borrow_mut().clear());
    crate::attach::forget_waiting();
    let left = WAITS.with(|k| std::mem::take(&mut *k.borrow_mut()));
    drop(left);
    OPEN.with(|o| o.borrow_mut().clear());
}

/// Which page sees to what waits in a chat: `last`, the one drawn last for it. A chat opened again has a new page while the one
/// before still lives, and both hear that the internet is back: with each taking the other's place, neither sent. What's
/// let go is given back, to be dropped once `kept` is free.
fn sees_to_it<T>(
    kept: &mut HashMap<String, Rc<T>>,
    last: Option<&Rc<T>>,
    key: &str,
    me: &Rc<T>,
    waits: bool,
) -> Option<Rc<T>> {
    if waits && last.is_some_and(|l| Rc::ptr_eq(l, me)) {
        return kept.insert(key.to_string(), me.clone());
    }
    let mine = kept.get(key).is_some_and(|p| Rc::ptr_eq(p, me));
    if mine && !waits {
        kept.remove(key)
    } else {
        None
    }
}

/// The pane and what it holds while it's open.
/// What hears whether a drawn chat holds anything (`on_drawn`).
type Drawn = Rc<dyn Fn(bool)>;

struct Page {
    /// Told, each time the chat is drawn, whether it holds anything yet (`chatItems` not empty):
    /// the trial's sheet shows its guide before the first message only.
    on_drawn: RefCell<Option<Drawn>>,
    /// How much of the answer streaming now shows (`SteadyMarkdown`).
    live_shown: crate::chat::Shown,
    w: Rc<WordBook>,
    taf: ChatTaf,
    /// Its held calls' cards: as the page opened, then as KIFF was read again here.
    held: RefCell<Vec<CardLines>>,
    source: ChatSource,
    chat: Rc<RefCell<TafChat>>,
    drawn: RefCell<Option<ChatLines>>,
    reading: Cell<bool>,
    /// planque's grants were read for the tools' titles (`toolTitle`), once per chat opened.
    titled: Cell<bool>,
    polls: RefCell<Polls>,
    /// The thread goes to its latest at the next draw.
    follow: Cell<bool>,
    /// When the thread was last read for a run's result still to come.
    /// The last read for a result still to come: none reads at once.
    results_read: Cell<Option<ResultsRead>>,
    /// When it's read again though nothing is awaited (`follow::QUIET`): counted anew from each read.
    quiet_due: Cell<Instant>,
    /// The newest run of its taf that Home told of.
    last_run: Cell<Option<chrono::DateTime<chrono::Utc>>>,
    root: gtk::Box,
    column: gtk::Box,
    scroller: gtk::ScrolledWindow,
    /// ↓ and the Needs you pill over the thread.
    jump: Rc<crate::chat::Jump>,
    error: gtk::Label,
    composer: Composer,
    /// Talk, just above the box at its end side, the Calling still on its face (voice F,
    /// `design/voice-f-mockup`): drawn only where tafs cloud's `voice` says it's available.
    talk: gtk::Button,
    /// Where the account's voice is read (`GET /v1/me/voice`), and what it said: Talk is drawn
    /// only where a tap does something.
    voice_source: Option<crate::ai_consent::Source>,
    voice: RefCell<Option<tafs_core::voice::VoiceAccount>>,
    /// Over the whole chat: the call screen while a call is open.
    call_layer: gtk::Overlay,
    call: RefCell<Option<Rc<crate::voice_call::CallScreen>>>,
    /// The open call's socket, and whether a start is on its way to tafs cloud.
    link: RefCell<Option<crate::voice_link::Link>>,
    starting: Cell<bool>,
    /// While a call is open: what ends it when the screen locks (`call_lock`).
    lock_watch: RefCell<Option<crate::call_lock::Watch>>,
    /// The call made small: its bar over the chat, the call screen put aside until the bar opens it.
    bar: RefCell<Option<Rc<crate::voice_bar::CallBar>>>,
    /// The call as last drawn (Muted included), and when it began, for the bar's time.
    call_now: RefCell<tafs_core::voice_socket::Call>,
    call_since: Cell<Option<std::time::Instant>>,
    /// The files picked for the next message (`chatFiles[taf]`).
    attach: Rc<crate::attach::Attach>,
    /// Its doors (`doors(for:)`), shared with its Activity and its doors sheet, and how many
    /// messages the thread had when they were last read: they're read again when that changes.
    doors: Option<(crate::doors::DoorsModel, Cell<Option<usize>>)>,
    /// What it's handling: the line above the thread, and the list in its place.
    running: Rc<crate::running_list::RunningList>,
}

/// The Chat tab's pane: the thread, the line above the box, and the box.
/// A chat's reads for a result still to come: when its results last changed, what they were
/// (hashed), and when the next read is due (none: stopped until the person comes back).
#[derive(Clone, Copy)]
struct ResultsRead {
    changed: Instant,
    signature: u64,
    next: Option<Instant>,
}

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Talk follows the account's voice, read once as the chat opens, and a tap asks consent A first
/// where the person's yes isn't the version in force.
fn talk_follows(page: &Rc<Page>) {
    let Some(source) = page.voice_source.clone() else {
        return;
    };
    {
        let (p, source) = (Rc::downgrade(page), source.clone());
        glib::spawn_future_local(async move {
            let read = crate::voice_consent::account(&source).await;
            if let Some(p) = p.upgrade() {
                *p.voice.borrow_mut() = read;
                p.talk_state();
            }
        });
    }
    let p = Rc::downgrade(page);
    page.talk.connect_clicked(move |_| {
        let Some(p) = p.upgrade() else { return };
        let tap = p.voice.borrow().as_ref().map(|a| a.tap());
        match tap {
            Some(tafs_core::voice::Tap::Consent(words)) => ask_consent(&p, words),
            Some(tafs_core::voice::Tap::Start) => start_call(&p),
            Some(tafs_core::voice::Tap::Nothing) | None => {}
        }
    });
}

/// Consent A over the chat; a yes starts the call.
fn ask_consent(p: &Rc<Page>, words: tafs_core::voice::ConsentWords) {
    let Some(source) = p.voice_source.clone() else {
        return;
    };
    let weak = Rc::downgrade(p);
    let again = source.clone();
    crate::voice_consent::ask(
        p.talk.upcast_ref(),
        p.w.clone(),
        source,
        words,
        move |given| {
            let Some(p) = weak.upgrade() else { return };
            match given {
                Some(account) => {
                    *p.voice.borrow_mut() = Some(account);
                    p.talk_state();
                    start_call(&p);
                }
                // Not now, or closed: the page's account is read again, so after a 409 the next
                // tap asks the words now in force, never the old ones.
                None => {
                    let weak = Rc::downgrade(&p);
                    glib::spawn_future_local(async move {
                        let read = crate::voice_consent::account(&again).await;
                        if let Some(p) = weak.upgrade() {
                            *p.voice.borrow_mut() = read;
                            p.talk_state();
                        }
                    });
                }
            }
        },
    );
}

/// The call over the chat. From files (`--voice-call`), its messages play at once. At tafs cloud:
/// the microphone first (nothing is asked of tafs cloud without it), then the start, then the
/// socket with the microphone and the speaker.
fn start_call(p: &Rc<Page>) {
    // A chat no longer on screen (a consent yes landing after it was left) starts nothing.
    if p.call.borrow().is_some() || p.starting.get() || !p.call_layer.is_mapped() {
        return;
    }
    if let Some((start, messages)) = crate::voice_consent::call_from_files() {
        let screen = call_screen(p, start.as_ref());
        let mut call = tafs_core::voice_socket::Call::default();
        for m in &messages {
            if call.take_text(m) == tafs_core::voice_socket::Then::End {
                break;
            }
        }
        screen.show(&call);
        *p.call_now.borrow_mut() = call;
        let (small, muted) = crate::voice_consent::take_small();
        if small {
            // At the mockup's time, 0:42 made small and 0:58 muted: a call from files has no
            // start of its own, so its bar would read 0:00.
            let ago = std::time::Duration::from_secs(if muted { 58 } else { 42 });
            p.call_since.set(std::time::Instant::now().checked_sub(ago));
            make_small(p);
            if muted {
                set_muted(p, true);
            }
        } else if muted {
            set_muted(p, true);
        }
        return;
    }
    let Some(source) = p.voice_source.clone() else {
        return;
    };
    p.starting.set(true);
    // A locked screen, or the window put away or minimised, ends the start too: its watch goes, so
    // the answer opens nothing.
    *p.lock_watch.borrow_mut() = Some(lock_watch(p));
    let weak = Rc::downgrade(p);
    let path = tafs_core::voice::session_path(&p.taf.id);
    let body =
        tafs_core::voice::start_body(p.w.language(), &tafs_core::account_time::local_identifier());
    let w = p.w.clone();
    glib::spawn_future_local(async move {
        let mic_ok = gtk::gio::spawn_blocking(|| crate::voice_audio::Audio::microphone().is_some())
            .await
            .unwrap_or(false);
        let sent = if mic_ok {
            // At most 15 s, as the iPhone's: a start over a line that dropped gives Talk back then.
            Some(
                crate::ai_consent::send_within(
                    &w,
                    &source,
                    "POST",
                    path,
                    Some(body),
                    Some(tafs_core::voice::START_WITHIN),
                )
                .await,
            )
        } else {
            None
        };
        let Some(p) = weak.upgrade() else { return };
        p.starting.set(false);
        let watch = p.lock_watch.borrow_mut().take();
        // Left while the start was on its way (Back, another taf, or the window put away), or the
        // screen locked or the window went out of view then (its watch gone, and the window read
        // again here): as leaving the app, it opens nothing, no call screen, no socket, no
        // microphone, and asks nothing. Signed out still signs out.
        if !p.call_layer.is_mapped()
            || watch.is_none()
            || crate::call_lock::out_of_view(p.root.upcast_ref())
        {
            if matches!(&sent, Some(Ok(Some(r))) if r.status == 401) {
                p.signed_out();
            }
            return;
        }
        let said = |line: String| {
            p.chat.borrow_mut().error = Some(line);
            p.draw();
        };
        let unavailable = || w.line("voice.call.unavailable").unwrap_or_default();
        let Some(sent) = sent else {
            return said(w.line("voice.call.mic_refused").unwrap_or_default());
        };
        match sent {
            Ok(Some(r)) if r.status == 401 => p.signed_out(),
            Ok(Some(r)) if (200..300).contains(&r.status) => {
                match tafs_core::voice::VoiceStart::read(&r.body) {
                    Some(start) => open_call(&p, start, watch),
                    None => said(unavailable()),
                }
            }
            Ok(Some(r)) => match tafs_core::voice::refused(&r.body, &w) {
                // The yes isn't the version in force any more: consent A again, then the call.
                tafs_core::voice::Refused::Consent(words) => {
                    crate::voice_consent::forget();
                    let words = match words {
                        Some(words) => Some(words),
                        None => crate::voice_consent::account(&source)
                            .await
                            .and_then(|a| a.words),
                    };
                    if let Some(a) = p.voice.borrow_mut().as_mut() {
                        a.consent = None;
                    }
                    p.talk_state();
                    match words {
                        Some(words) => ask_consent(&p, words),
                        None => said(unavailable()),
                    }
                }
                tafs_core::voice::Refused::Said(line) => said(line),
            },
            Ok(None) => {}
            Err(why) => said(if why.is_empty() { unavailable() } else { why }),
        }
    });
}

/// What a locked screen, this session leaving it, the computer going to sleep, or the window put
/// away or minimised does (`call_lock`): the open call ends as End call ends it; a start on its way
/// loses its watch, so its answer opens nothing. The watch goes with the call (`end_call`).
fn lock_watch(p: &Rc<Page>) -> crate::call_lock::Watch {
    let weak = Rc::downgrade(p);
    let watch = crate::call_lock::watch(move || {
        let Some(p) = weak.upgrade() else { return };
        if p.call.borrow().is_some() {
            end_call(&p);
        } else {
            p.lock_watch.borrow_mut().take();
        }
    });
    watch.window(p.root.upcast_ref());
    watch
}

/// The call screen over the chat, End focused.
fn call_screen(
    p: &Rc<Page>,
    start: Option<&tafs_core::voice::VoiceStart>,
) -> Rc<crate::voice_call::CallScreen> {
    let about = p.voice.borrow().as_ref().and_then(|a| a.words.clone());
    let (weak, small) = (Rc::downgrade(p), Rc::downgrade(p));
    let (mute, pick, on) = (Rc::downgrade(p), Rc::downgrade(p), Rc::downgrade(p));
    let screen = crate::voice_call::CallScreen::new(
        p.w.clone(),
        &p.taf.name,
        start,
        about,
        Rc::new(move || {
            if let Some(p) = small.upgrade() {
                make_small(&p);
            }
        }),
        Rc::new(move || {
            if let Some(p) = weak.upgrade() {
                end_call(&p);
            }
        }),
        Rc::new(move |muted| {
            if let Some(p) = mute.upgrade() {
                set_muted(&p, muted);
            }
        }),
        // Audio's pick: the call's speaker plays there from now.
        Rc::new(move |sink| {
            if let Some(p) = pick.upgrade() {
                if let Some(link) = p.link.borrow().as_ref() {
                    link.use_output(sink);
                }
            }
        }),
        Rc::new(move || {
            on.upgrade()
                .and_then(|p| p.link.borrow().as_ref().and_then(|l| l.output()))
        }),
    );
    p.call_layer.add_overlay(&screen.root);
    screen.focus_end();
    *p.call.borrow_mut() = Some(screen.clone());
    *p.call_now.borrow_mut() = Default::default();
    p.call_since.set(Some(std::time::Instant::now()));
    p.talk_state();
    screen
}

/// The live call: the screen, then the socket; what the relay says is drawn as it comes. Once it
/// has ended, the screen says why for a moment and the chat comes back.
fn open_call(
    p: &Rc<Page>,
    start: tafs_core::voice::VoiceStart,
    watch: Option<crate::call_lock::Watch>,
) {
    let screen = call_screen(p, Some(&start));
    *p.lock_watch.borrow_mut() = watch;
    let (tell, heard) = async_channel::unbounded();
    let weak = Rc::downgrade(p);
    glib::spawn_future_local(async move {
        let audio = gtk::gio::spawn_blocking(|| {
            (
                crate::voice_audio::Audio::microphone(),
                crate::voice_audio::Audio::speaker(),
            )
        })
        .await;
        let Some(p) = weak.upgrade() else { return };
        // Ended before the audio was open: nothing is connected.
        if !p
            .call
            .borrow()
            .as_ref()
            .is_some_and(|s| Rc::ptr_eq(s, &screen))
        {
            return;
        }
        let Ok((Some(mic), speaker)) = audio else {
            end_call(&p);
            p.chat.borrow_mut().error =
                Some(p.w.line("voice.call.mic_refused").unwrap_or_default());
            p.draw();
            return;
        };
        let link = crate::voice_link::open(start, mic, speaker, tell);
        link.set_muted(p.call_now.borrow().muted);
        *p.link.borrow_mut() = Some(link);
        drop(p);
        let mut call = tafs_core::voice_socket::Call::default();
        let mut in_thread = 0;
        while let Ok(h) = heard.recv().await {
            let Some(p) = weak.upgrade() else { return };
            // End call took the screen away: nothing more is drawn.
            if !p
                .call
                .borrow()
                .as_ref()
                .is_some_and(|s| Rc::ptr_eq(s, &screen))
            {
                return;
            }
            match h {
                crate::voice_link::Heard::Level(level) => screen.set_level(level),
                crate::voice_link::Heard::Text(text) => {
                    let then = call.take_text(&text);
                    call.muted = p.call_now.borrow().muted;
                    let before = p.call_now.replace(call.clone());
                    show_call(&p, &call);
                    // A turn just ended: the chat under the bar is read again for it.
                    if tafs_core::voice_socket::turn_ended(before.doing, call.doing) {
                        let p = p.clone();
                        glib::spawn_future_local(async move { p.load().await });
                    }
                    // What the call sent or held is in the thread: it's read again.
                    if call.sent.len() + call.held.len() > in_thread {
                        in_thread = call.sent.len() + call.held.len();
                        let p = p.clone();
                        glib::spawn_future_local(async move { p.load().await });
                    }
                    if then == tafs_core::voice_socket::Then::End {
                        break;
                    }
                }
                crate::voice_link::Heard::Closed(why) => {
                    if call.ended.is_none() {
                        call.ended = Some(why.unwrap_or("error").to_string());
                    }
                    *p.call_now.borrow_mut() = call.clone();
                    show_call(&p, &call);
                    break;
                }
            }
        }
        if let Some(p) = weak.upgrade() {
            p.link.borrow_mut().take();
            match call.after() {
                tafs_core::voice_socket::After::SignOut => {
                    end_call(&p);
                    p.signed_out();
                    return;
                }
                // Consent A is read again, so the next tap asks it with the words in force.
                tafs_core::voice_socket::After::AskConsent => {
                    crate::voice_consent::forget();
                    if let Some(a) = p.voice.borrow_mut().as_mut() {
                        a.consent = None;
                    }
                    if let Some(source) = p.voice_source.clone() {
                        let p = p.clone();
                        glib::spawn_future_local(async move {
                            if let Some(a) = crate::voice_consent::account(&source).await {
                                *p.voice.borrow_mut() = Some(a);
                            }
                            p.talk_state();
                        });
                    }
                }
                tafs_core::voice_socket::After::Nothing => {}
            }
        }
        glib::timeout_future(std::time::Duration::from_secs(3)).await;
        if let Some(p) = weak.upgrade() {
            if p.call
                .borrow()
                .as_ref()
                .is_some_and(|c| Rc::ptr_eq(c, &screen))
            {
                end_call(&p);
            }
        }
    });
}

/// The call as it is now, on the call screen and on its bar when it's made small.
fn show_call(p: &Rc<Page>, call: &tafs_core::voice_socket::Call) {
    if let Some(screen) = p.call.borrow().as_ref() {
        screen.show(call);
    }
    if let Some(bar) = p.bar.borrow().as_ref() {
        bar.show(call);
    }
}

/// The chevron: the call screen is put aside and the bar goes over the chat, which is read again
/// and lands at its newest, so the turns show under the bar as they're said.
fn make_small(p: &Rc<Page>) {
    if p.bar.borrow().is_some() {
        return;
    }
    let Some(screen) = p.call.borrow().clone() else {
        return;
    };
    p.call_layer.remove_overlay(&screen.root);
    let (open, mute, end) = (Rc::downgrade(p), Rc::downgrade(p), Rc::downgrade(p));
    let bar = crate::voice_bar::CallBar::new(
        p.w.clone(),
        &p.taf.name,
        p.call_since.get().unwrap_or_else(std::time::Instant::now),
        Rc::new(move || {
            if let Some(p) = open.upgrade() {
                open_full(&p);
            }
        }),
        Rc::new(move |muted| {
            if let Some(p) = mute.upgrade() {
                set_muted(&p, muted);
            }
        }),
        Rc::new(move || {
            if let Some(p) = end.upgrade() {
                end_call(&p);
            }
        }),
    );
    bar.show(&p.call_now.borrow());
    p.root.prepend(&bar.root);
    bar.focus_open();
    *p.bar.borrow_mut() = Some(bar);
    p.jump.to_latest();
    let page = p.clone();
    glib::spawn_future_local(async move {
        if page.open() {
            page.load_now().await;
        }
    });
}

/// The bar tapped: the full call screen again, End focused.
fn open_full(p: &Rc<Page>) {
    let Some(bar) = p.bar.borrow_mut().take() else {
        return;
    };
    p.root.remove(&bar.root);
    if let Some(screen) = p.call.borrow().clone() {
        p.call_layer.add_overlay(&screen.root);
        screen.show(&p.call_now.borrow());
        screen.focus_end();
    }
}

/// Mute or Unmute from the bar or the call screen: the microphone's frames go as silence until
/// Unmute, and the status says Muted on both.
fn set_muted(p: &Rc<Page>, muted: bool) {
    if let Some(link) = p.link.borrow().as_ref() {
        link.set_muted(muted);
    }
    p.call_now.borrow_mut().muted = muted;
    let call = p.call_now.borrow().clone();
    show_call(p, &call);
}

/// End call, Esc, or the chat going away: the relay is told, the screen goes, and the chat is
/// where the results are, at its latest (`Jump::call_ended`), as Android and the iPhone land:
/// read again from tafs cloud then, so what the call sent and its answer are there at once.
fn end_call(p: &Rc<Page>) {
    p.lock_watch.borrow_mut().take();
    if let Some(link) = p.link.borrow_mut().take() {
        link.hangup();
    }
    let screen = p.call.borrow_mut().take();
    if let Some(bar) = p.bar.borrow_mut().take() {
        p.root.remove(&bar.root);
    }
    *p.call_now.borrow_mut() = Default::default();
    p.call_since.set(None);
    if let Some(screen) = screen {
        if screen.root.parent().is_some() {
            p.call_layer.remove_overlay(&screen.root);
        }
        p.talk_state();
        p.jump.call_ended();
        if p.talk.is_mapped() {
            p.talk.grab_focus();
        }
        let page = p.clone();
        glib::spawn_future_local(async move {
            if page.open() {
                page.load_now().await;
            }
        });
    }
}

/// Tab reaches Talk after the box and before Send or Stop (voice F §6.1), though it's drawn over
/// the thread: GTK's own order would put it before the box.
fn talk_tab_order(composer: &Composer, talk: &gtk::Button) {
    fn on_tab(
        widget: &impl IsA<gtk::Widget>,
        next: impl Fn() -> Option<gtk::Widget> + 'static,
        back: impl Fn() -> Option<gtk::Widget> + 'static,
    ) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, mods| {
            let to = match key {
                gtk::gdk::Key::Tab if mods.is_empty() => next(),
                gtk::gdk::Key::ISO_Left_Tab | gtk::gdk::Key::Tab
                    if mods.contains(gtk::gdk::ModifierType::SHIFT_MASK) =>
                {
                    back()
                }
                _ => None,
            };
            match to {
                Some(to) if to.grab_focus() => glib::Propagation::Stop,
                _ => glib::Propagation::Proceed,
            }
        });
        widget.add_controller(keys);
    }
    let shown = |w: &gtk::Widget| w.is_visible().then(|| w.clone());
    let (send, stop) = (composer.send.clone(), composer.stop.clone());
    let end = move || {
        [send.upcast_ref::<gtk::Widget>(), stop.upcast_ref()]
            .into_iter()
            .find(|b| b.is_visible() && b.is_sensitive())
            .cloned()
    };
    let end = Rc::new(end);
    let t = talk.clone().upcast::<gtk::Widget>();
    on_tab(&composer.view, move || shown(&t), || None);
    let (view, e) = (composer.view.clone().upcast::<gtk::Widget>(), end.clone());
    on_tab(talk, move || e(), move || Some(view.clone()));
    let t = talk.clone().upcast::<gtk::Widget>();
    for b in [&composer.send, &composer.stop] {
        let t = t.clone();
        on_tab(b, || None, move || shown(&t));
    }
}

pub fn pane(w: Rc<WordBook>, taf: ChatTaf, source: ChatSource) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.set_vexpand(true);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    column.set_valign(gtk::Align::Start);
    column.set_widget_name("chat-thread");
    // A readable column on a wide window: the owner's words and the taf's sit together.
    let clamp = adw::Clamp::new();
    clamp.set_maximum_size(720);
    clamp.set_tightening_threshold(720);
    clamp.set_child(Some(&column));
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&clamp));
    let jump = crate::chat::Jump::new(&w, &scroller);
    root.append(&jump.overlay);
    let error = text("", 13, 400, &["tafs-no"]);
    error.set_margin_start(16);
    error.set_margin_end(16);
    error.set_margin_bottom(4);
    error.set_visible(false);
    root.append(&error);
    let composer = crate::chat::composer(crate::chat::Whose::Taf);
    let bar_clamp = adw::Clamp::new();
    bar_clamp.set_maximum_size(720);
    bar_clamp.set_tightening_threshold(720);
    let field = composer.bar.first_child().expect("the composer's field");
    composer.bar.remove(&field);
    bar_clamp.set_child(Some(&field));
    composer.bar.append(&bar_clamp);
    root.append(&composer.bar);
    let talk_face = crate::mascot::Mascot::new(
        tafs_core::mascot_motion::timing().button_face_pt,
        tafs_core::mascot_motion::timing().button_pt,
        tafs_core::mascot_motion::TALK_BUTTON_FACE,
    );
    talk_face.in_chat();
    talk_face.without_rings();
    let talk =
        crate::mascot::talk_button(&talk_face, &w.line("voice.bubble.talk").unwrap_or_default());
    talk.set_widget_name("chat.talk");
    talk.update_property(&[gtk::accessible::Property::Label(
        &w.get("voice.bubble.label", &[("taf", &taf.name)])
            .unwrap_or_default(),
    )]);
    // Over the thread's foot, at the end side (the start in a right-to-left language: GTK flips
    // `End`), clear of ↓ in the middle.
    talk.set_halign(gtk::Align::End);
    talk.set_valign(gtk::Align::End);
    talk.set_margin_end(14);
    talk.set_margin_bottom(8);
    talk.set_visible(false);
    jump.overlay.add_overlay(&talk);
    talk_tab_order(&composer, &talk);
    // The taf's files go to it at tafs cloud (`filesTarget`); a screenshot's go nowhere.
    let attach = crate::attach::Attach::new(
        w.clone(),
        match &source {
            ChatSource::Cloud {
                token, languages, ..
            } => Some(crate::attach::Target {
                token: token.clone(),
                languages: languages.clone(),
                taf: taf.id.clone(),
            }),
            _ => None,
        },
    );
    if matches!(source, ChatSource::Cloud { .. }) {
        attach.show(TRAYS.with(|t| t.borrow_mut().entry(taf.key()).or_default().clone()));
    }
    attach.place(&composer);
    // No files in the sample's chat (`filesTarget` is the session's).
    attach.button.set_visible(
        !source.is_none() && !taf.trial && !matches!(source, ChatSource::Sample { .. }),
    );

    let chat = CHATS.with(|c| {
        c.borrow_mut()
            .entry(taf.key())
            .or_insert_with(|| {
                // What was taken here before this launch stays taken (`wasSettled`).
                let mut c = TafChat::new(&taf.id);
                c.remember(crate::store::settled_chat());
                Rc::new(RefCell::new(c))
            })
            .clone()
    });
    // What became of its calls, as the page had them: from the same read as its held cards, so a
    // card answered since shows what became of it (a trial's chat has none).
    if !taf.trial {
        chat.borrow_mut().record = taf.record.clone();
    }
    // The account's voice, read as the session; a chat from a file reads `--voice`'s, if any.
    let (source_voice, trial_chat) = (
        match &source {
            ChatSource::Cloud {
                token, languages, ..
            } => Some((token.clone(), languages.clone())),
            _ => None,
        },
        taf.trial || matches!(source, ChatSource::Sample { .. } | ChatSource::None),
    );
    let doors = match (&taf.doors, taf.trial) {
        (crate::doors::DoorsSource::None, _) | (_, true) => None,
        (source, false) => Some((
            crate::doors::shared(w.clone(), taf.id.clone(), source.clone()),
            Cell::new(None),
        )),
    };
    let running = crate::running_list::RunningList::new(
        w.clone(),
        taf.id.clone(),
        match (&source, taf.trial) {
            (
                ChatSource::Cloud {
                    token,
                    languages,
                    signed_out,
                },
                false,
            ) => Some(crate::running_list::ListSource::Cloud {
                token: token.clone(),
                languages: languages.clone(),
                signed_out: signed_out.clone(),
            }),
            (
                ChatSource::File {
                    handling: Some((path, open)),
                    ..
                },
                false,
            ) => Some(crate::running_list::ListSource::File {
                path: path.clone(),
                open: *open,
            }),
            _ => None,
        },
        taf.activity.clone(),
        doors.as_ref().map(|(m, _)| m.clone()),
    );
    // The line above the thread; the list, in the thread's place, with no composer under it.
    root.prepend(&running.line);
    root.append(&running.page);
    running.stands_for(vec![
        jump.overlay.clone().upcast(),
        error.clone().upcast(),
        composer.bar.clone().upcast(),
    ]);
    let call_layer = gtk::Overlay::new();
    call_layer.set_child(Some(&root));
    let last_run = Cell::new(taf.reread.as_ref().and_then(|r| r.last_run));
    let page = Rc::new(Page {
        running,
        live_shown: crate::chat::Shown::default(),
        w,
        doors,
        held: RefCell::new(taf.held.clone()),
        taf,
        source,
        chat,
        drawn: RefCell::new(None),
        reading: Cell::new(false),
        titled: Cell::new(false),
        polls: RefCell::new(taf_chat::polls()),
        follow: Cell::new(true),
        results_read: Cell::new(None),
        last_run,
        quiet_due: Cell::new(Instant::now()),
        on_drawn: RefCell::new(None),
        root: root.clone(),
        column,
        scroller,
        jump,
        error,
        composer,
        talk,
        voice_source: match (&source_voice, trial_chat) {
            (_, true) => None,
            (Some(tl), false) => crate::voice_consent::source(Some(tl.clone())),
            (None, false) => crate::voice_consent::source(None),
        },
        voice: RefCell::new(None),
        call_layer: call_layer.clone(),
        call: RefCell::new(None),
        link: RefCell::new(None),
        starting: Cell::new(false),
        lock_watch: RefCell::new(None),
        bar: RefCell::new(None),
        call_now: RefCell::new(Default::default()),
        call_since: Cell::new(None),
        attach,
    });
    {
        // Back from the list: the thread as it is, its error included.
        let p = Rc::downgrade(&page);
        page.running.on_close(Rc::new(move || {
            if let Some(p) = p.upgrade() {
                p.drawn.replace(None);
                p.draw();
            }
        }));
    }
    talk_follows(&page);
    {
        // Closed, minimised or put away: the call ends with it.
        let p = Rc::downgrade(&page);
        call_layer.connect_unmap(move |_| {
            if let Some(p) = p.upgrade() {
                end_call(&p);
            }
        });
    }
    wire_composer(&page);
    // Opened again: this page has the same chat, and what waits in it goes from here.
    let before = WAITS.with(|k| k.borrow_mut().remove(&page.taf.key()));
    drop(before);
    OPEN.with(|o| {
        let mut o = o.borrow_mut();
        o.retain(|_, p| p.strong_count() > 0);
        o.insert(page.taf.key(), Rc::downgrade(&page));
    });
    // No doors offered (or a trial's chat): no knocks kept from an earlier read.
    if page.doors.is_none() {
        page.chat.borrow_mut().knocks.clear();
    }
    // Its doors' open knocks, as they're read or answered: drawn again among the messages.
    if let Some((model, _)) = &page.doors {
        let p = Rc::downgrade(&page);
        let listening = model.listen(Rc::new(move || {
            if let Some(p) = p.upgrade() {
                let knocks = p.doors.as_ref().map(|(m, _)| m.open_knocks());
                p.chat.borrow_mut().knocks = knocks.unwrap_or_default();
                // Busy or not, the cards' buttons change with it.
                p.drawn.take();
                if p.open() {
                    p.draw();
                }
            }
        }));
        page.chat.borrow_mut().knocks = model.open_knocks();
        let model = model.clone();
        page.root
            .connect_destroy(move |_| model.unlisten(listening));
        // A result being read aloud stops once its chat is off screen.
        page.root.connect_unmap(|_| crate::speech::stop());
    }
    {
        let p = Rc::downgrade(&page);
        crate::internet::on_change(move || match p.upgrade() {
            Some(p) => {
                p.composer_state();
                if p.open() {
                    // What couldn't be read while it was gone is read by itself.
                    if crate::internet::here() && p.chat.borrow().error.is_some() {
                        let p = p.clone();
                        glib::spawn_future_local(async move {
                            let unread = || match p.open() {
                                true => p.chat.borrow().error.clone(),
                                false => None,
                            };
                            crate::internet::read_again(unread, || p.load()).await
                        });
                    }
                    p.send_waiting();
                } else {
                    p.go_on_away();
                }
                true
            }
            None => false,
        });
    }
    {
        let p = Rc::downgrade(&page);
        page.attach.on_change(Rc::new(move || {
            if let Some(p) = p.upgrade() {
                p.composer_state();
            }
        }));
    }
    match page.source.clone() {
        ChatSource::File {
            thread: path,
            report,
            stream,
            ..
        } => {
            let read = std::fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                .and_then(|v| serde_json::to_vec(v.get("answer").unwrap_or(&v)).ok())
                .and_then(|b| TafThread::read(&b));
            match read {
                Some(t) => {
                    // A screenshot's chat starts from its file alone, with the page's Record.
                    let mut fresh = TafChat::new(&page.taf.id);
                    fresh.record = page.taf.record.clone();
                    *page.chat.borrow_mut() = fresh;
                    page.chat.borrow_mut().took(&page.w, t, chrono::Utc::now());
                    // Kept while it's open, as a read's loop keeps a signed-in chat: what's read
                    // after it's drawn (its doors) still reaches it.
                    let p = page.clone();
                    glib::spawn_future_local(async move {
                        glib::timeout_future(std::time::Duration::from_secs(1)).await;
                        while p.open() {
                            glib::timeout_future(std::time::Duration::from_secs(1)).await;
                        }
                    });
                    match stream {
                        Some(stream) if crate::chat::PIN_CHECK.with(|c| c.get()) => {
                            page.pin_check(&stream)
                        }
                        Some(stream) => page.stream_from(&stream),
                        None => {}
                    }
                }
                None => {
                    eprintln!(
                        "{} isn't a taf's thread as tafs cloud answers it",
                        path.display()
                    );
                    std::process::exit(2);
                }
            }
            page.draw();
            if report {
                let last = page
                    .chat
                    .borrow()
                    .thread
                    .messages
                    .iter()
                    .rev()
                    .find_map(tafs_core::report::reportable);
                if let Some(r) = last {
                    let (w, taf, at) = (page.w.clone(), page.taf.id.clone(), page.root.clone());
                    glib::idle_add_local_once(move || {
                        crate::report_sheet::open(
                            w,
                            at.upcast_ref(),
                            taf,
                            r,
                            crate::report_sheet::ReportTo::Nowhere,
                        )
                    });
                }
            }
        }
        ChatSource::Cloud { .. } => {
            page.draw();
            let p = page.clone();
            glib::spawn_future_local(async move {
                p.load().await;
                p.resume().await;
                p.follow_chat().await;
            });
        }
        // The sample's: its hello, and Support replies' question answered, once.
        ChatSource::Sample {
            now_line,
            done,
            waiting,
            ..
        } => {
            if !page.chat.borrow().loaded {
                if let Ok(o) = tafs_core::sample_chat::opening(
                    &page.w,
                    &page.taf.id,
                    &page.taf.name,
                    &now_line,
                    &done,
                    waiting,
                    chrono::Utc::now(),
                ) {
                    page.chat.borrow_mut().sample_seed(o);
                }
            }
            page.draw();
            // Kept while it's open, as a read's loop keeps a signed-in chat: nothing else holds
            // it, and its box and answers need it.
            let p = page.clone();
            glib::spawn_future_local(async move {
                glib::timeout_future(std::time::Duration::from_secs(1)).await;
                while p.open() {
                    glib::timeout_future(std::time::Duration::from_secs(1)).await;
                }
            });
        }
        ChatSource::None => page.draw(),
    }
    // SAFETY: only ever read back as the type it's stored as, by `on_drawn`.
    unsafe { call_layer.set_data("taf-chat", page.clone()) };
    call_layer.upcast()
}

/// `told` hears, at once and each time the chat `pane` is drawn, whether it holds anything yet.
pub fn on_drawn(pane: &gtk::Widget, told: Drawn) {
    // SAFETY: stored by `pane` as an `Rc<Page>`, and read back only as that.
    let page = unsafe {
        pane.data::<Rc<Page>>("taf-chat")
            .map(|p| p.as_ref().clone())
    };
    if let Some(page) = page {
        *page.on_drawn.borrow_mut() = Some(told);
        page.draw();
    }
}

fn wire_composer(page: &Rc<Page>) {
    let c = &page.composer;
    let buffer = c.view.buffer();
    let id = page.taf.key();
    DRAFTS.with(|d| buffer.set_text(d.borrow().get(&id).map_or("", String::as_str)));
    {
        let p = Rc::downgrade(page);
        buffer.connect_changed(move |b| {
            let words = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
            DRAFTS.with(|d| d.borrow_mut().insert(id.clone(), words));
            if let Some(p) = p.upgrade() {
                p.composer_state();
            }
        });
    }
    {
        let p = Rc::downgrade(page);
        c.send.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.send();
            }
        });
    }
    {
        let p = Rc::downgrade(page);
        c.stop.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.stop();
            }
        });
    }
    let (p, q) = (Rc::downgrade(page), Rc::downgrade(page));
    c.keys(
        move || {
            if let Some(p) = p.upgrade() {
                p.send();
            }
        },
        move || {
            if let Some(q) = q.upgrade() {
                q.stop();
            }
        },
    );
}

impl Page {
    fn signed_out(&self) {
        if let ChatSource::Cloud { signed_out, .. } = &self.source {
            signed_out();
        }
    }

    /// Still on screen: the reads go on only while the pane is in the window.
    fn open(&self) -> bool {
        self.root.root().is_some()
    }

    fn sends(&self) -> bool {
        matches!(
            self.source,
            ChatSource::Cloud { .. } | ChatSource::Sample { .. }
        )
    }

    /// The sample's answer (`deliverChatOnce`'s sample branch, kiff/tafs#285): worked out as
    /// it's sent; then written as a run would stream it, what
    /// it's thinking, its notes read, its words; then kept, with what it worked on. Left mid-way
    /// (the chat closed), it's given up and the message stays.
    async fn sample_reply(self: &Rc<Self>, d: Delivery) {
        let ChatSource::Sample {
            done,
            waiting,
            beat_ms,
            ..
        } = self.source.clone()
        else {
            return;
        };
        // Every message gets its record (`sampleReply`): no word in it pauses or resumes the taf,
        // which is its Setup's Pause button.
        let Ok(answer) = tafs_core::sample_chat::reply(&self.w, &done, waiting) else {
            self.chat.borrow_mut().sample_gone();
            return;
        };
        let started = std::time::Instant::now();
        self.chat.borrow_mut().sample_live(chrono::Utc::now());
        self.draw();
        let script = tafs_core::sample_chat::script(&self.w, &answer, beat_ms).unwrap_or_default();
        let mut f = taf_chat::Following::default();
        for (ms, e) in &script {
            glib::timeout_future(std::time::Duration::from_millis(*ms)).await;
            if !self.open() {
                self.chat.borrow_mut().sample_gone();
                return;
            }
            let _ = self
                .chat
                .borrow_mut()
                .stream_event(&self.w, e, None, &mut f);
            self.draw();
        }
        let work = (beat_ms > 0)
            .then(|| tafs_core::sample_chat::work(started.elapsed().as_millis() as i64));
        self.chat
            .borrow_mut()
            .sample_answered(&d, &answer, work, chrono::Utc::now());
        self.draw();
    }

    /// `loadChat`: the thread from tafs cloud, with what was sent from here that it doesn't have.
    async fn load(self: &Rc<Self>) {
        let ChatSource::Cloud {
            token, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        if self.reading.replace(true) {
            return;
        }
        self.quiet_due.set(
            Instant::now()
                + tafs_core::follow::jitter(tafs_core::follow::QUIET, glib::random_double()),
        );
        let path = if self.taf.trial {
            tafs_core::versions::trial_conversation_path(&self.taf.id)
        } else {
            taf_chat::conversation_path(&self.taf.id)
        };
        let words = (*self.w).clone();
        let read = gtk::gio::spawn_blocking(move || {
            let a = crate::kiff::cloud(&token, &languages, &path)
                .map_err(|e| Some(e.words(&words).unwrap_or_default()))?;
            if a.status == 401 {
                return Err(None);
            }
            if !(200..300).contains(&a.status) {
                return Err(Some(
                    tafs_core::signin::refusal(&a, Some(&words))
                        .words(&words)
                        .unwrap_or_default(),
                ));
            }
            TafThread::read(&a.body).ok_or_else(|| {
                Some(tafs_core::signin::plain_words(&words, 200).unwrap_or_default())
            })
        })
        .await
        .unwrap_or_else(|_| Err(Some(String::new())));
        self.reading.set(false);
        // A run seen at work here, over now: what it did reaches the record (`loadChat`'s
        // `refresh`).
        let run_over = matches!(&read, Ok(t) if t.working.is_none())
            && self.chat.borrow().thread.working.is_some();
        match read {
            Err(None) => return self.signed_out(),
            Ok(t) => self.chat.borrow_mut().took(&self.w, t, chrono::Utc::now()),
            Err(Some(why)) => {
                self.chat.borrow_mut().error = Some(
                    self.w
                        .get("chat.thread_not_loaded", &[("why", &why)])
                        .unwrap_or(why),
                )
            }
        }
        if self.open() {
            self.draw();
        }
        if !self.titled.replace(true) {
            self.read_tool_titles();
        }
        if run_over {
            crate::shell::home_moved();
            self.reread_held().await;
            if self.open() {
                self.draw();
            }
        }
    }

    /// `followChat`: while the taf owes an answer or works and nothing streams, the thread read
    /// again as `follow` says: 2.5 s after the owner wrote, then further apart while nothing
    /// changes (5, 10, 30 s, each ±20%), for two minutes. Nothing is read while the window isn't
    /// seen, and it's read at once when it is again. The timer is local; a read never overlaps
    /// another; leaving the chat ends it.
    async fn follow_chat(self: &Rc<Self>) {
        let mut hidden = false;
        loop {
            glib::timeout_future(tafs_core::follow::TICK).await;
            if !self.open() {
                return;
            }
            // Neither its window nor its tab: a chat behind Activity isn't seen, and is read as it's come back to.
            if !crate::chat::seen(self.root.upcast_ref()) || !self.root.is_mapped() {
                hidden = true;
                continue;
            }
            let back = std::mem::take(&mut hidden);
            if back {
                self.polls.borrow_mut().seen_again();
                // Coming back to the chat reads its results again at once, and starts over.
                self.results_read.set(None);
            }
            // A stream shows what the taf does, and reads the thread itself.
            if self.reading.get() || self.chat.borrow().live.is_some() {
                continue;
            }
            self.resume().await;
            if self.chat.borrow().live.is_some() {
                continue;
            }
            // Read seldom whatever it awaits: its taf may say something by itself at any hour.
            let quiet = Instant::now() >= self.quiet_due.get();
            let owner = self.chat.borrow().to_follow();
            let Some(owner) = owner else {
                // A run no chat started works or waits: its card is read again until it's done,
                // less often the longer nothing changes (`result_wait`), and not at all after 30
                // quiet minutes until the person comes back to the chat.
                let to_come = self.chat.borrow().result_to_come();
                let due = match self.results_read.get() {
                    None => true,
                    Some(ResultsRead { next, .. }) => next.is_some_and(|t| Instant::now() >= t),
                };
                // Back at it, it's read whatever it owed: its taf may have run at its hour meanwhile, or by Run now.
                if back || quiet || (to_come && due) {
                    self.load().await;
                    let now = Instant::now();
                    let signature = self.chat.borrow().results_signature();
                    let changed = match self.results_read.get() {
                        Some(ResultsRead {
                            changed,
                            signature: was,
                            ..
                        }) if was == hash(&signature) => changed,
                        _ => now,
                    };
                    let next = tafs_core::taf_result::result_wait(now - changed)
                        .map(|w| now + tafs_core::follow::jitter(w, glib::random_double()));
                    self.results_read.set(Some(ResultsRead {
                        changed,
                        signature: hash(&signature),
                        next,
                    }));
                }
                continue;
            };
            let lasts = self.chat.borrow().followed_for();
            let due = {
                let mut polls = self.polls.borrow_mut();
                polls.lasts(lasts);
                polls.tick(tafs_core::follow::TICK, Some(owner), glib::random_double())
            };
            if due || quiet {
                self.load().await;
                let thread = self.chat.borrow().thread.clone();
                self.polls.borrow_mut().read(&thread, glib::random_double());
            }
        }
    }

    /// Each connected tool's title from planque's grants, read once with this computer's device
    /// key (`toolTitle`), so the taf's steps say what it does in its connection's words. A read
    /// that fails leaves the steps in their KIFF names' words, as before.
    fn read_tool_titles(self: &Rc<Self>) {
        let Some(source) = crate::onboarding::chrome_source() else {
            return;
        };
        let p = self.clone();
        glib::spawn_future_local(async move {
            let Ok(titles) =
                gtk::gio::spawn_blocking(move || crate::chrome::tool_titles(&source)).await
            else {
                return;
            };
            if titles.is_empty() {
                return;
            }
            p.chat.borrow_mut().tool_titles = titles;
            if p.open() {
                p.draw();
            }
        });
    }

    async fn post(&self, path: String, body: Vec<u8>) -> Option<crate::chat::Sent> {
        let ChatSource::Cloud {
            token, languages, ..
        } = &self.source
        else {
            return None;
        };
        Some(crate::chat::post(&self.w, token, languages, path, body).await)
    }

    /// The AI-data consent's screen, for a turn tafs cloud refused for want of it.
    fn consent(&self, refusal: &[u8]) {
        let (
            ChatSource::Cloud {
                token, languages, ..
            },
            Some(window),
        ) = (&self.source, self.root.root())
        else {
            return;
        };
        crate::ai_consent::required(
            self.w.clone(),
            crate::ai_consent::Source::Cloud {
                token: token.clone(),
                languages: languages.clone(),
            },
            refusal,
            window.upcast(),
        );
    }

    /// Send: what's in the box.
    fn send(self: &Rc<Self>) {
        let words = self.composer.draft();
        if self.waits() && !tafs_core::coach_send::too_long(&words) {
            if (!self.attach.held().is_empty() || !words.trim().is_empty())
                && self.attach.can_wait()
            {
                let files = self.attach.take_all();
                let now = chrono::Utc::now();
                let id = {
                    let mut c = self.chat.borrow_mut();
                    let row = c.wait(&words, files.clone(), now);
                    c.unsent
                        .iter()
                        .find(|u| u.id == row)
                        .and_then(|u| u.client_id.clone())
                };
                if let Some(id) = id {
                    self.attach.wait_with(&id, files);
                }
                self.composer.set_draft("");
                self.follow.set(true);
                self.draw();
            }
            return;
        }
        // A message with files goes as a message of its own.
        let taken = self.attach.take();
        if !taken.is_empty() {
            if !self.sends() {
                self.attach.put_back(taken);
                return;
            }
            let refs: Vec<_> = taken
                .iter()
                .filter_map(|f| f.attachment().cloned())
                .collect();
            let delivery = self
                .chat
                .borrow_mut()
                .deliver_with(&words, refs, chrono::Utc::now());
            let Some(d) = delivery else {
                self.attach.put_back(taken);
                return;
            };
            self.jump.sent(&d.text);
            self.composer.set_draft("");
            self.follow.set(true);
            self.draw();
            let p = self.clone();
            glib::spawn_future_local(async move {
                if !p.deliver(d).await {
                    if p.composer.draft().is_empty() {
                        p.composer.set_draft(&words);
                    }
                    p.attach.put_back(taken);
                }
            });
            return;
        }
        self.send_words(&words, true);
    }

    /// The words go (`submitChat`): a message now, or, while the taf works, to its run. Words that
    /// weren't taken go back in the box. `from_box`: they were the box's.
    fn send_words(self: &Rc<Self>, words: &str, from_box: bool) {
        if !self.sends() {
            return;
        }
        let submit = self
            .chat
            .borrow_mut()
            .submit(&self.w, words, chrono::Utc::now())
            .unwrap_or(Submit::Stay);
        let words = words.to_string();
        let back = move |p: &Rc<Page>| {
            if p.composer.draft().is_empty() {
                p.composer.set_draft(&words);
            }
        };
        match submit {
            Submit::Stay => {
                if !from_box {
                    back(self);
                }
                self.draw();
            }
            Submit::Send(d) => {
                self.jump.sent(&d.text);
                self.composer.set_draft("");
                self.follow.set(true);
                self.draw();
                let p = self.clone();
                if matches!(self.source, ChatSource::Sample { .. }) {
                    glib::spawn_future_local(async move { p.sample_reply(d).await });
                    return;
                }
                glib::spawn_future_local(async move {
                    if !p.deliver(d).await {
                        back(&p);
                    }
                });
            }
            Submit::Steer {
                run,
                text,
                client_id,
            } => {
                self.jump.sent(&text);
                self.composer.set_draft("");
                let p = self.clone();
                glib::spawn_future_local(async move {
                    if !p.steer(&run, &text, &client_id).await {
                        back(&p);
                    }
                });
            }
        }
    }

    /// Whether this chat's messages can wait: tafs cloud's own, and no trial's, whose messages have no id of their own.
    fn may_wait(&self) -> bool {
        matches!(self.source, ChatSource::Cloud { .. }) && !self.taf.trial
    }

    /// Whether what's written now waits for the internet.
    fn waits(&self) -> bool {
        self.may_wait()
            && tafs_core::waiting::waits(crate::internet::here(), &self.chat.borrow().unsent)
    }

    /// This page stays while a message waits in its chat, and is let go once none does.
    fn stay_while_waiting(self: &Rc<Self>) {
        if !self.may_wait() {
            return;
        }
        let key = self.taf.key();
        let waits = tafs_core::waiting::count(&self.chat.borrow().unsent) > 0;
        let last = OPEN.with(|o| o.borrow().get(&key).and_then(|p| p.upgrade()));
        let left =
            WAITS.with(|k| sees_to_it(&mut k.borrow_mut(), last.as_ref(), &key, self, waits));
        drop(left);
    }

    /// The internet is back and this chat isn't on screen: it's read, and what waits in it goes, until nothing does.
    fn go_on_away(self: &Rc<Self>) {
        let p = self.clone();
        glib::spawn_future_local(async move {
            while !p.open()
                && crate::internet::here()
                && tafs_core::waiting::count(&p.chat.borrow().unsent) > 0
                && WAITS.with(|k| {
                    k.borrow()
                        .get(&p.taf.key())
                        .is_some_and(|x| Rc::ptr_eq(x, &p))
                })
            {
                p.load().await;
                p.send_waiting();
                glib::timeout_future(AWAY).await;
            }
            p.stay_while_waiting();
        });
    }

    /// The files of what waits, as they are now; each change of them draws the chat again.
    fn look_at_waiting(self: &Rc<Self>) {
        let mut c = self.chat.borrow_mut();
        crate::attach::waiting_now(&mut c.unsent);
        for id in c
            .unsent
            .iter()
            .filter(|u| !u.files.is_empty())
            .filter_map(|u| u.client_id.as_deref())
        {
            let p = Rc::downgrade(self);
            crate::attach::tell_waiting(
                id,
                Rc::new(move || {
                    if let Some(p) = p.upgrade() {
                        p.draw();
                    }
                }),
            );
        }
    }

    /// What waited goes, once the internet is back and the taf is free. Looked at each time the chat is drawn.
    fn send_waiting(self: &Rc<Self>) {
        if !self.may_wait() || !self.sends() {
            return;
        }
        self.look_at_waiting();
        let next = self.chat.borrow_mut().next_waiting(crate::internet::here());
        let Some(message) = next else { return };
        let gone = message.client_id.as_deref().map(crate::attach::waited);
        let files = message.attachments().unwrap_or_default();
        let submit = if files.is_empty() {
            self.chat
                .borrow_mut()
                .submit(&self.w, &message.text, chrono::Utc::now())
                .unwrap_or(Submit::Stay)
        } else {
            self.chat
                .borrow_mut()
                .deliver_with(&message.text, files, chrono::Utc::now())
                .map_or(Submit::Stay, Submit::Send)
        };
        self.follow.set(true);
        self.draw();
        let p = self.clone();
        glib::spawn_future_local(async move {
            let taken = match submit {
                Submit::Send(d) => p.deliver(d).await,
                _ => false,
            };
            // Not taken: its words are its person's again, in the box, and nothing tries them by itself.
            if !taken {
                let since = p.composer.draft();
                let words = if since.trim().is_empty() {
                    message.text
                } else {
                    format!("{}\n{since}", message.text)
                };
                p.composer.set_draft(&words);
                p.attach.put_back(gone.unwrap_or_default());
            }
        });
    }

    /// `deliverChatOnce`'s send: true once the message is taken (sent, or kept as not sent).
    async fn deliver(self: &Rc<Self>, d: Delivery) -> bool {
        // The trial's chat takes its words alone (`trialMessage`).
        let (path, body) = if self.taf.trial {
            (
                tafs_core::versions::trial_messages_path(&self.taf.id),
                serde_json::json!({ "text": d.text })
                    .to_string()
                    .into_bytes(),
            )
        } else {
            (
                coach_send::messages_path(&self.taf.id),
                coach_send::answered_body(
                    coach_send::message_body(
                        &d.text,
                        &d.target,
                        &d.files,
                        (!self.taf.trial).then_some(d.client_id.as_str()),
                    ),
                    d.answers.as_ref(),
                ),
            )
        };
        // Streamed, so the taf's words show as it writes them; sent plainly when the stream can't
        // open. A trial's turn runs in the background, and its chat is read as it goes. A line
        // that answers the taf's question goes plainly alone: the run that asked it takes it.
        let streamed = match (&self.source, self.taf.trial || d.answers.is_some()) {
            (
                ChatSource::Cloud {
                    token, languages, ..
                },
                false,
            ) => crate::chat::open_stream(token, languages, &self.taf.id, body.clone()).await,
            _ => crate::chat::Streamed::Plain,
        };
        let answer = match streamed {
            crate::chat::Streamed::Opened(events) => {
                self.chat.borrow_mut().streaming(chrono::Utc::now());
                self.draw();
                let p = self.clone();
                let (text, local) = (d.text.clone(), d.local.clone());
                glib::spawn_future_local(async move {
                    p.follow_stream(events, text, Some(local)).await;
                });
                return true;
            }
            crate::chat::Streamed::Refused(a) => Ok(a),
            crate::chat::Streamed::Plain => match self.post(path, body).await {
                Some(answer) => answer,
                None => return false,
            },
        };
        let now = chrono::Utc::now();
        let taken = match answer {
            Ok(a) if a.status == 401 => {
                self.signed_out();
                return false;
            }
            Ok(a) if (200..300).contains(&a.status) => match if self.taf.trial {
                tafs_core::versions::trial_sent(&a.body)
            } else {
                coach_send::sent(&a.body)
            } {
                Some(sent) => {
                    self.chat.borrow_mut().delivered(&d, &sent, now);
                    self.draw();
                    self.load().await;
                    return true;
                }
                None => {
                    let why = tafs_core::signin::plain_words(&self.w, 200).unwrap_or_default();
                    self.chat
                        .borrow_mut()
                        .not_sent(&d, &why, None, false, Some(200), now);
                    true
                }
            },
            Ok(a) => {
                let r = Refusal::read(a.status, &a.body);
                match taf_chat::refused(&self.w, &r, &self.taf.name, false) {
                    Ok(SendRefused::Consent) => {
                        // Its screen says why; the words go back in the box, with no Not sent row.
                        self.chat.borrow_mut().not_tried(&d, None);
                        self.consent(&a.body);
                        false
                    }
                    Ok(SendRefused::Box(words)) => {
                        self.chat.borrow_mut().not_tried(&d, Some(words));
                        false
                    }
                    Ok(SendRefused::NotSent { why, halted, busy }) => {
                        self.chat.borrow_mut().not_sent(
                            &d,
                            &why,
                            halted,
                            busy,
                            Some(r.status),
                            now,
                        );
                        true
                    }
                    Err(_) => {
                        self.chat.borrow_mut().not_tried(&d, None);
                        false
                    }
                }
            }
            Err(why) => {
                self.chat
                    .borrow_mut()
                    .not_sent(&d, &why, None, false, None, now);
                if !crate::internet::here() && self.may_wait() {
                    self.chat.borrow_mut().cut_off();
                }
                true
            }
        };
        self.draw();
        taken
    }

    /// `followChatStream`: the taf's answer drawn as it streams, its words in the order they came.
    /// A stream that drops leaves the reads to show the rest, as they do without one; leaving the
    /// chat stops following it (the run goes on at tafs cloud).
    async fn follow_stream(
        self: &Rc<Self>,
        events: async_channel::Receiver<tafs_core::stream::Event>,
        text: String,
        sent: Option<String>,
    ) {
        let mut f = taf_chat::Following::default();
        while let Ok(e) = events.recv().await {
            if !self.open() {
                self.chat.borrow_mut().live_gone();
                return;
            }
            let then = self
                .chat
                .borrow_mut()
                .stream_event(&self.w, &e, sent.as_deref(), &mut f);
            // A call held: KIFF is read for its card, where the call was made.
            if matches!(e, tafs_core::stream::Event::Held { .. }) {
                let p = self.clone();
                crate::shell::home_moved();
                glib::spawn_future_local(async move {
                    p.reread_held().await;
                    p.draw();
                });
            }
            // Words come many a second: drawn once the ones already here are taken.
            if matches!(then, Ok(coach_send::Then::Draw)) && !events.is_empty() {
                continue;
            }
            self.draw();
            if let Ok(coach_send::Then::Load(_)) = then {
                self.load_now().await;
            }
        }
        if !self.open() {
            self.chat.borrow_mut().live_gone();
            return;
        }
        // The recorded answer first, then the live one goes: no gap between them. KIFF is read
        // again (`refresh`), and each held call keeps its place, after what the taf wrote before
        // it (`anchorHeld`).
        self.chat.borrow_mut().stream_over(&f, &text);
        self.load_now().await;
        crate::shell::home_moved();
        self.reread_held().await;
        self.draw();
        let mut c = self.chat.borrow_mut();
        c.anchor_held();
        c.live_gone();
        drop(c);
        self.draw();
    }

    /// `refresh`, for this taf: KIFF's held calls read again, and its cards as Needs you draws
    /// them; then KIFF's activity, for what became of its calls. A read that fails changes
    /// nothing.
    async fn reread_held(self: &Rc<Self>) {
        // Signed out by the first read: the second isn't sent.
        if self.reread_calls().await {
            return;
        }
        self.reread_record().await;
    }

    /// `refresh`'s activity, for this taf (`activityCalls`, `KIFFMapping.record`): its Record
    /// lines, for the outcomes in its chat and what each call moved. A read that fails changes
    /// nothing.
    async fn reread_record(self: &Rc<Self>) {
        let (
            Some(r),
            ChatSource::Cloud {
                token,
                languages,
                signed_out,
            },
        ) = (self.taf.reread.clone(), &self.source)
        else {
            return;
        };
        let (token, languages, signed_out) = (token.clone(), languages.clone(), signed_out.clone());
        let read = gtk::gio::spawn_blocking(move || crate::kiff::activity(&token, &languages).ok())
            .await
            .ok()
            .flatten();
        let Some(answer) = read else { return };
        if answer.status == 401 {
            signed_out();
            return;
        }
        let Some(calls) = (answer.status == 200)
            .then(|| tafs_core::record::read_activity(&answer.body))
            .flatten()
        else {
            return;
        };
        let taf_of = |actor: &str| (actor == r.agent).then(|| r.key.clone());
        // `toolVendors`: none, as this computer doesn't read planque's connections (the Record's).
        let vendors = tafs_core::connections::tool_vendors(&[]);
        if let Ok(entries) = tafs_core::record::record(&self.w, &calls, &taf_of, &vendors) {
            self.chat.borrow_mut().record = entries;
        }
    }

    /// KIFF's held calls read again, for this taf, and its cards as Needs you draws them. True
    /// when KIFF said the session is over, and this computer was signed out.
    async fn reread_calls(self: &Rc<Self>) -> bool {
        let (
            Some(r),
            ChatSource::Cloud {
                token,
                languages,
                signed_out,
            },
        ) = (self.taf.reread.clone(), &self.source)
        else {
            return false;
        };
        let (token, languages, signed_out) = (token.clone(), languages.clone(), signed_out.clone());
        let asked = std::time::Instant::now();
        let read = gtk::gio::spawn_blocking(move || crate::kiff::held(&token, &languages).ok())
            .await
            .ok()
            .flatten();
        let Some(answer) = read else { return false };
        if answer.status == 401 {
            signed_out();
            return true;
        }
        let Some(mut exceptions) = (answer.status == 200)
            .then(|| tafs_core::held::read_held(&answer.body))
            .flatten()
        else {
            return false;
        };
        crate::needs_you::still_held(&mut exceptions, asked);
        let calls: Vec<_> = exceptions
            .iter()
            .filter(|e| e.subject == r.agent)
            .filter_map(|e| tafs_core::held::held(&self.w, e, &r.key).ok())
            .collect();
        let holders = [tafs_core::needs_you::Holder {
            key: &r.key,
            name: &r.name,
            initial: &r.initial,
            color: r.color,
        }];
        if let Ok(l) = tafs_core::needs_you::lines(
            &self.w,
            &calls,
            &holders,
            &r.may_answer,
            r.manages_cards,
            r.allow_live,
            chrono::Local::now(),
        ) {
            *self.held.borrow_mut() = l.cards;
        }
        false
    }

    /// A screenshot's stream, from its file: each line read as the stream's are, taken as
    /// `follow_stream` takes them, with no thread read between.
    fn stream_from(&self, path: &std::path::Path) {
        let Ok(lines) = std::fs::read_to_string(path) else {
            eprintln!("{} isn't a stream's events", path.display());
            std::process::exit(2);
        };
        let mut c = self.chat.borrow_mut();
        c.streaming(chrono::Utc::now());
        let (mut reader, mut f) = (
            tafs_core::stream::Reader::default(),
            taf_chat::Following::default(),
        );
        for line in lines.lines() {
            if let Some(e) = reader.line(line) {
                let _ = c.stream_event(&self.w, &e, None, &mut f);
            }
        }
    }

    /// `resumeChat`: a run of the person's that tafs cloud says is at work while nothing here
    /// follows it is picked back up (`GET …/runs/{run}/stream?after=0`): its steps so far, then
    /// the rest as it goes, and its end reads the thread, as a message's stream does. Once per
    /// run: one whose stream can't open is left to the reads. Never a trial's.
    async fn resume(self: &Rc<Self>) {
        let ChatSource::Cloud {
            token, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        if self.taf.trial {
            return;
        }
        let Some((run, session)) = self.chat.borrow_mut().to_resume() else {
            return;
        };
        let path = tafs_core::stream::resume_path(&self.taf.id, &run, 0);
        let opened = gtk::gio::spawn_blocking(move || {
            crate::kiff::cloud_stream(&token, &languages, "GET", &path, None)
        })
        .await;
        let Ok(Ok(crate::kiff::Opened::Events(events))) = opened else {
            return;
        };
        if !self.open() || self.chat.borrow().live.is_some() {
            return;
        }
        let text = self
            .chat
            .borrow_mut()
            .resuming(&run, &session, chrono::Utc::now());
        self.draw();
        let p = self.clone();
        glib::spawn_future_local(async move {
            p.follow_stream(events, text, None).await;
        });
    }

    /// `--pin-check`: a message sent here, its stream's events played as they come, and the run's
    /// end as tafs cloud's reload brings it, with the pin checked as the iPad's `ChatPinUITests`.
    /// Nothing is sent.
    fn pin_check(self: &Rc<Self>, path: &std::path::Path) {
        const WORDS: &str = "Which refunds went out this morning?";
        let events = crate::chat::events_from(path);
        let sent: Rc<RefCell<Option<Delivery>>> = Rc::default();
        let f: Rc<RefCell<taf_chat::Following>> = Rc::default();
        let send = {
            let (p, sent) = (self.clone(), sent.clone());
            Box::new(move || {
                let now = chrono::Utc::now();
                let d = p.chat.borrow_mut().deliver(WORDS, now);
                p.jump.sent(WORDS);
                p.chat.borrow_mut().streaming(now);
                *sent.borrow_mut() = d;
                p.follow.set(true);
                p.draw();
            })
        };
        let event = {
            let (p, sent, f) = (self.clone(), sent.clone(), f.clone());
            Box::new(move |e: &tafs_core::stream::Event| {
                let local = sent.borrow().as_ref().map(|d| d.local.clone());
                let _ = p.chat.borrow_mut().stream_event(
                    &p.w,
                    e,
                    local.as_deref(),
                    &mut f.borrow_mut(),
                );
                p.draw();
            })
        };
        let finish = {
            let (p, sent, f) = (self.clone(), sent.clone(), f.clone());
            Box::new(move || {
                let now = chrono::Utc::now();
                let mut c = p.chat.borrow_mut();
                c.stream_over(&f.borrow(), WORDS);
                let live = c.live.clone().unwrap_or_default();
                let session = live.session.clone().unwrap_or_else(|| "live".into());
                // tafs cloud's copy of the message, in its chat (another id than the one shown
                // while it worked), and the answer recorded.
                let _ = sent.borrow();
                for m in c.thread.messages.iter_mut() {
                    if m.session == tafs_core::coach::PENDING {
                        m.session = session.clone();
                    }
                }
                let mut words: Vec<String> = live
                    .parts
                    .iter()
                    .filter_map(|p| match p {
                        tafs_core::stream::ReplyPart::Text(t) => Some(t.clone()),
                        _ => None,
                    })
                    .collect();
                words.push(live.text.clone());
                let mut answer = c
                    .thread
                    .messages
                    .last()
                    .cloned()
                    .unwrap_or_else(|| unreachable!("the message just sent"));
                answer.from = tafs_core::coach::From::Taf;
                answer.text = words.concat();
                answer.session = session;
                answer.at = now;
                answer.server_id = None;
                answer.attachments = vec![];
                c.thread.messages.push(answer);
                c.awaiting = None;
                c.anchor_held();
                c.live_gone();
                drop(c);
                p.draw();
            })
        };
        crate::chat::pin_check(
            self.jump.clone(),
            events,
            crate::chat::PinSteps {
                send,
                event,
                finish,
                root: self.column.clone().upcast(),
            },
        );
    }

    /// The thread read now, after a read already going ends.
    async fn load_now(self: &Rc<Self>) {
        while self.reading.get() {
            glib::timeout_future(std::time::Duration::from_millis(50)).await;
        }
        self.load().await;
    }

    /// Retry on a run that failed part-way (`retryChatRun`): its message, sent again.
    fn retry_run(self: &Rc<Self>) {
        let retry = self.chat.borrow_mut().retry_run();
        if let Some(text) = retry {
            self.send_words(&text, false);
        }
    }

    /// Written to the run while the taf works (`steer`, once, with `hold`): true once taken, held
    /// or kept as not sent. More than tafs cloud holds leaves the words in the box.
    /// `id`: the message's `client_message_id`.
    async fn steer(self: &Rc<Self>, run: &str, words: &str, id: &str) -> bool {
        let Some(answer) = self
            .post(
                coach_send::steer_path(&self.taf.id),
                coach_send::steer_body(run, words, (!self.taf.trial).then_some(id)),
            )
            .await
        else {
            return false;
        };
        let now = chrono::Utc::now();
        let taken = match answer {
            Ok(a) if a.status == 401 => {
                self.signed_out();
                return false;
            }
            Ok(a) if (200..300).contains(&a.status) => match coach_send::steered(&a.body) {
                Some(s) => {
                    self.chat.borrow_mut().steered(run, words, &s, now);
                    self.draw();
                    if matches!(s, Steered::Kept { sent: Some(_), .. }) {
                        self.load().await;
                    }
                    return true;
                }
                None => {
                    let why = tafs_core::signin::plain_words(&self.w, 200).unwrap_or_default();
                    self.chat.borrow_mut().steer_not_sent(
                        words,
                        (id, Some(200)),
                        &why,
                        None,
                        false,
                        now,
                    );
                    true
                }
            },
            Ok(a) => {
                let r = Refusal::read(a.status, &a.body);
                if r.arrived_before() {
                    self.load().await;
                    return true;
                }
                match taf_chat::refused(&self.w, &r, &self.taf.name, true) {
                    Ok(SendRefused::Consent) => {
                        self.consent(&a.body);
                        false
                    }
                    Ok(SendRefused::Box(why)) => {
                        self.chat.borrow_mut().error = Some(why);
                        false
                    }
                    Ok(SendRefused::NotSent { why, halted, busy }) => {
                        self.chat.borrow_mut().steer_not_sent(
                            words,
                            (id, Some(a.status)),
                            &why,
                            halted,
                            busy,
                            now,
                        );
                        true
                    }
                    Err(_) => false,
                }
            }
            Err(why) => {
                self.chat
                    .borrow_mut()
                    .steer_not_sent(words, (id, None), &why, None, false, now);
                true
            }
        };
        self.draw();
        taken
    }

    /// A run's result (`ResultCard`, work#337): where it came from and when, its kind and title,
    /// then its body by kind. Every word may be a stranger's, so each is plain text: nothing made
    /// clickable, no markup drawn, nothing it names loaded. The only file it opens is the one
    /// tafs cloud made from its body, saved where the person picks.
    fn result_card(self: &Rc<Self>, r: &tafs_core::taf_result::ResultLines) -> gtk::Widget {
        use tafs_core::taf_result::CardBody;
        let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
        crate::widgets::own_card(&v, &format!("taf-chat.{}", r.id));
        v.append(&text(&r.from, 12, 400, &["tafs-dim"]));
        let p = panel(false);
        p.set_accessible_role(gtk::AccessibleRole::Group);
        p.update_property(&[gtk::accessible::Property::Label(&r.label)]);
        if let Some(head) = &r.head {
            p.append(&crate::widgets::one_line(head, 12, 600, &["tafs-dim"]));
        }
        if let Some(title) = &r.title {
            p.append(&text(title, 15, 600, &["tafs-ink"]));
        }
        let words = |s: &str| {
            let l = text(s, 14, 400, &["tafs-ink"]);
            l.set_selectable(true);
            l
        };
        match &r.body {
            CardBody::Note(n) | CardBody::Short(n) => {
                p.append(&text(n, 14, 400, &["tafs-soft"]));
            }
            CardBody::Answer { text: a, cut } => {
                p.append(&words(&if *cut { format!("{a}…") } else { a.clone() }));
            }
            CardBody::Summary { text: t, fields } => {
                if let Some(t) = t {
                    p.append(&words(t));
                }
                if !fields.is_empty() {
                    if t.is_some() {
                        p.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
                    }
                    let g = gtk::Grid::new();
                    g.set_column_spacing(16);
                    g.set_row_spacing(6);
                    for (i, (label, value)) in fields.iter().enumerate() {
                        let l = text(label, 13, 400, &["tafs-dim"]);
                        l.set_valign(gtk::Align::Start);
                        g.attach(&l, 0, i as i32, 1, 1);
                        let x = words(value);
                        x.set_hexpand(true);
                        g.attach(&x, 1, i as i32, 1, 1);
                    }
                    p.append(&g);
                }
            }
            CardBody::List(items) => {
                let g = gtk::Grid::new();
                g.set_column_spacing(12);
                g.set_row_spacing(6);
                for (i, item) in items.iter().enumerate() {
                    let n = text(&(i + 1).to_string(), 13, 600, &["tafs-dim"]);
                    n.set_valign(gtk::Align::Start);
                    g.attach(&n, 0, i as i32, 1, 1);
                    let x = words(item);
                    x.set_hexpand(true);
                    g.attach(&x, 1, i as i32, 1, 1);
                }
                p.append(&g);
            }
            // Its columns in full; a wide one scrolls sideways.
            CardBody::Table { columns, rows } => {
                let g = gtk::Grid::new();
                g.set_column_spacing(16);
                g.set_row_spacing(6);
                for (c, column) in columns.iter().enumerate() {
                    let l = text(column, 13, 600, &["tafs-dim"]);
                    l.set_wrap(false);
                    g.attach(&l, c as i32, 0, 1, 1);
                }
                for (i, row) in rows.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        // One line each, so the rows' height holds however wide the table
                        // scrolls; a long cell is cut, whole in its tooltip (plain text too).
                        let x = words(cell);
                        x.set_wrap(false);
                        x.set_ellipsize(gtk::pango::EllipsizeMode::End);
                        x.set_max_width_chars(40);
                        x.set_tooltip_text(Some(cell));
                        g.attach(&x, c as i32, i as i32 + 1, 1, 1);
                    }
                }
                let s = gtk::ScrolledWindow::new();
                s.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
                // Its natural width, up to the card's, so its rows' height is measured at the width drawn.
                s.set_propagate_natural_width(true);
                s.set_propagate_natural_height(true);
                s.set_child(Some(&g));
                p.append(&s);
            }
            CardBody::File { short, file, line } => {
                p.append(&text(short, 14, 400, &["tafs-soft"]));
                p.append(&text(line, 13, 600, &["tafs-ink"]));
                if let ChatSource::Cloud {
                    token, languages, ..
                } = &self.source
                {
                    let source = crate::files::FilesSource::Cloud {
                        token: token.clone(),
                        languages: languages.clone(),
                    };
                    let download = outline(&self.w.line("files.download").unwrap_or_default());
                    download.set_widget_name(&format!("taf-chat.{}.download", r.id));
                    let note = text("", 13, 400, &["tafs-ok"]);
                    note.set_visible(false);
                    let failed = text("", 13, 400, &["tafs-no"]);
                    failed.set_visible(false);
                    let name = tafs_core::files::name(&file.name, &file.id);
                    crate::files::save_as(
                        &download, &self.w, &source, &file.id, &name, &note, &failed,
                    );
                    p.append(&download);
                    p.append(&note);
                    p.append(&failed);
                }
            }
        }
        // ▶ reads it aloud where this computer can speak (speech-dispatcher): its short line, then a
        // list's items; then "Want more?" reads the rest the taf wrote. Read as plain text, acted on by
        // nothing.
        if let Some((lines, read)) = &r.read_aloud {
            if crate::speech::available() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let play = gtk::Button::from_icon_name("media-playback-start-symbolic");
                play.add_css_class("flat");
                play.set_tooltip_text(Some(read));
                play.update_property(&[gtk::accessible::Property::Label(read)]);
                play.set_widget_name(&format!("taf-chat.{}.read", r.id));
                row.append(&play);
                let more = r.more.as_ref().map(|(words, ask)| {
                    let b = outline(ask);
                    b.set_widget_name(&format!("taf-chat.{}.more", r.id));
                    b.set_visible(false);
                    let (words, lang) = (words.clone(), self.w.language().to_string());
                    b.connect_clicked(move |_| {
                        crate::speech::say(std::slice::from_ref(&words), &lang)
                    });
                    row.append(&b);
                    b
                });
                let (lines, lang) = (lines.clone(), self.w.language().to_string());
                play.connect_clicked(move |_| {
                    crate::speech::say(&lines, &lang);
                    if let Some(m) = &more {
                        m.set_visible(true);
                    }
                });
                p.append(&row);
            }
        }
        v.append(&p);
        v.upcast()
    }

    /// The loop card (`LoopCardView`): "Still reading" and its line, in tafs cloud's words; its
    /// answers (the first one primary) while the run waits on it, else how it was answered.
    fn loop_card(
        self: &Rc<Self>,
        id: &str,
        title: &str,
        words: &str,
        options: &[tafs_core::coach::Choice],
        answered: Option<&str>,
        taken: bool,
    ) -> gtk::Widget {
        let p = panel(false);
        crate::widgets::own_card(&p, &format!("taf-chat.loop.{id}"));
        if !title.is_empty() {
            p.append(&text(title, 15, 600, &["tafs-ink"]));
        }
        if !words.is_empty() {
            p.append(&text(words, 14, 400, &["tafs-soft"]));
        }
        match answered {
            Some(how) => {
                if !how.is_empty() {
                    p.append(&text(how, 13, 400, &["tafs-dim"]));
                }
            }
            None => {
                for (i, o) in options.iter().enumerate() {
                    let b = if i == 0 {
                        crate::widgets::primary(&o.label)
                    } else {
                        outline(&o.label)
                    };
                    b.set_widget_name(&format!("taf-chat.loop.{}", o.value));
                    b.set_sensitive(!taken);
                    let (me, id, value) = (self.clone(), id.to_string(), o.value.clone());
                    b.connect_clicked(move |_| me.answer_loop(&id, &value));
                    p.append(&b);
                }
            }
        }
        p.upcast()
    }

    /// The taf's own question (`AskOwnerCard`), on the panel with an amber edge: its title and
    /// words, then one outlined button per choice in the taf's own labels while it waits, else how
    /// it was answered. With no choices it's the question alone: a message typed in this chat
    /// answers it. It's words, never an approval: nothing is signed.
    fn question_card(
        self: &Rc<Self>,
        id: &str,
        title: &str,
        words: &str,
        options: &[tafs_core::coach::Choice],
        answered: Option<&str>,
        taken: bool,
    ) -> gtk::Widget {
        let p = panel(false);
        p.add_css_class("amber-edge");
        crate::widgets::own_card(&p, &format!("taf-chat.question.{id}"));
        if !title.is_empty() {
            p.append(&text(title, 15, 600, &["tafs-ink"]));
        }
        if !words.is_empty() {
            p.append(&text(words, 14, 400, &["tafs-ink"]));
        }
        match answered {
            Some(how) => {
                if !how.is_empty() {
                    p.append(&text(how, 13, 400, &["tafs-dim"]));
                }
            }
            None => {
                for o in options {
                    let b = outline(&o.label);
                    b.set_widget_name(&format!("taf-chat.question.{id}.{}", o.value));
                    b.set_sensitive(!taken);
                    let (me, id, value) = (self.clone(), id.to_string(), o.value.clone());
                    b.connect_clicked(move |_| me.answer_question(&id, &value));
                    p.append(&b);
                }
            }
        }
        p.upcast()
    }

    /// A choice on the taf's question (Android's `answerCard`): its value to the taf's own route
    /// with the question's own chat, then as a loop card's answer.
    fn answer_question(self: &Rc<Self>, id: &str, value: &str) {
        if !matches!(self.source, ChatSource::Cloud { .. }) {
            return;
        }
        let Some(sent) = self.chat.borrow_mut().answer_question(id, value) else {
            return;
        };
        self.send_answer(sent);
    }

    /// `answerLoopCard`: the answer goes to the taf's own route with the card's chat
    /// (`POST /v1/tafs/{id}/components/{component}/answer`), unsigned as the session. Taken, the
    /// thread is read again and the run that waited is followed to its end. A card that no
    /// longer waits (409) is read again; anything else says why above the box.
    fn answer_loop(self: &Rc<Self>, id: &str, value: &str) {
        if !matches!(self.source, ChatSource::Cloud { .. }) {
            return;
        }
        let Some(sent) = self.chat.borrow_mut().answer_loop(id, value) else {
            return;
        };
        self.send_answer(sent);
    }

    /// A card's answer taken off here (a loop card's or a question's): sent, then as
    /// `answer_loop` says.
    fn send_answer(self: &Rc<Self>, (component, body, what): (String, Vec<u8>, String)) {
        self.draw();
        let p = self.clone();
        glib::spawn_future_local(async move {
            let Some(answer) = p
                .post(coach_send::answer_path(&p.taf.id, &component), body)
                .await
            else {
                return;
            };
            let failed = match answer {
                Ok(a) if a.status == 401 => return p.signed_out(),
                Ok(a) if a.status == 409 => None,
                Ok(a) if (200..300).contains(&a.status) => {
                    match coach_send::card_answered(&a.body) {
                        Some(r) => {
                            p.chat
                                .borrow_mut()
                                .loop_answered(&r.run, chrono::Utc::now());
                            p.draw();
                            p.load().await;
                            p.resume().await;
                            return;
                        }
                        None => Some(tafs_core::signin::plain_words(&p.w, 200).unwrap_or_default()),
                    }
                }
                Ok(a) => Some(
                    Refusal::read(a.status, &a.body)
                        .words(&p.w)
                        .unwrap_or_default(),
                ),
                Err(why) => Some(why),
            };
            let why = failed.map(|why| {
                p.w.get("common.didnt_go_through", &[("what", &what), ("why", &why)])
                    .unwrap_or(why)
            });
            let reread = why.is_none();
            p.chat.borrow_mut().loop_not_taken(&component, why);
            p.draw();
            if reread {
                p.load().await;
            }
        });
    }

    /// Stop (`stopChat`): the taf's current run is cancelled, over here at once, then the thread
    /// read again.
    fn stop(self: &Rc<Self>) {
        if !self.sends() {
            return;
        }
        let Some(session) = self.chat.borrow_mut().stop() else {
            return;
        };
        self.draw();
        let p = self.clone();
        glib::spawn_future_local(async move {
            let Some(answer) = p
                .post(
                    coach_send::stop_path(&p.taf.id),
                    coach_send::stop_body(&session),
                )
                .await
            else {
                return;
            };
            let failed = match answer {
                Ok(a) if a.status == 401 => return p.signed_out(),
                Ok(a) if (200..300).contains(&a.status) && coach_send::stopped(&a.body) => None,
                Ok(a) if (200..300).contains(&a.status) => {
                    Some(tafs_core::signin::plain_words(&p.w, 200).unwrap_or_default())
                }
                Ok(a) => Some(
                    Refusal::read(a.status, &a.body)
                        .words(&p.w)
                        .unwrap_or_default(),
                ),
                Err(why) => Some(why),
            };
            {
                let mut c = p.chat.borrow_mut();
                match failed {
                    None => c.stopped(&session),
                    Some(why) => {
                        c.error = Some(
                            p.w.get("work.did_not_stop", &[("why", &why)])
                                .unwrap_or(why),
                        )
                    }
                }
            }
            p.draw();
            p.load().await;
        });
    }

    /// Retry on a message that didn't go (`retryChat`): sent once more; not taken, it goes back.
    fn retry(self: &Rc<Self>, id: u64) {
        if !self.sends() {
            return;
        }
        let Some((at, message)) = self.chat.borrow_mut().retry(id) else {
            return;
        };
        let left = self.chat.borrow().unsent.len();
        let submit = self
            .chat
            .borrow_mut()
            .submit(&self.w, &message.text, chrono::Utc::now())
            .unwrap_or(Submit::Stay);
        if !matches!(submit, Submit::Stay) {
            self.jump.sent(&message.text);
        }
        self.draw();
        let p = self.clone();
        glib::spawn_future_local(async move {
            let taken = match submit {
                Submit::Stay => false,
                Submit::Send(d) => p.deliver(d).await,
                Submit::Steer {
                    run,
                    text,
                    client_id,
                } => p.steer(&run, &text, &client_id).await,
            };
            if taken {
                p.chat.borrow_mut().retry_kept(left, &message);
            } else {
                p.chat.borrow_mut().retry_back(at, message);
            }
            p.keep_taken();
            p.draw();
        });
    }

    /// Delete (`discardUnsentChat`): out of the thread, not sent.
    fn discard(self: &Rc<Self>, id: u64) {
        self.chat.borrow_mut().discard(id);
        self.keep_taken();
        self.draw();
    }

    /// `rememberTaken`: what Retry, Edit or Delete took, kept across launches by its hash. The
    /// sample's and a screenshot's chats keep nothing.
    fn keep_taken(&self) {
        let taken = std::mem::take(&mut self.chat.borrow_mut().taken);
        if !matches!(self.source, ChatSource::Cloud { .. }) {
            return;
        }
        crate::store::keep_settled_chat(&taken);
    }

    /// Edit: out of the thread, its words back in the box.
    fn edit(self: &Rc<Self>, id: u64) {
        let (words, files) = {
            let mut c = self.chat.borrow_mut();
            let row = c.unsent.iter().find(|u| u.id == id).cloned();
            (c.edit(id), row.map(crate::attach::back_from))
        };
        self.keep_taken();
        self.attach.put_back(files.unwrap_or_default());
        if let Some(words) = words {
            self.composer
                .set_draft(&crate::attach::before(&words, &self.composer.draft()));
            self.composer.view.grab_focus();
        }
        self.draw();
    }

    /// The box's placeholder and button: Stop while the taf works and nothing is written.
    /// Talk: drawn only where tafs cloud's `voice` says it's available, never in a trial's chat
    /// (nor Coach's, which has a panel of its own), its face the Calling mascot, the call's own.
    fn talk_state(&self) {
        use tafs_core::taf_chat::Voice;
        let c = self.chat.borrow();
        // Hidden while a call is on, the call screen's or its bar's: the bar stands in its place.
        let drawn = !self.taf.trial
            && self.call.borrow().is_none()
            && tafs_core::voice::talkable(
                Voice::talk_drawn(c.thread.voice.as_ref()),
                self.voice.borrow().as_ref(),
            );
        drop(c);
        self.talk.set_visible(drawn);
        // Room under the thread's last line for Talk, so it never covers the taf's words: its
        // height and its gap above the box.
        let room = if drawn {
            let (_, natural, _, _) = self.talk.measure(gtk::Orientation::Vertical, -1);
            natural + self.talk.margin_bottom() + 8
        } else {
            12
        };
        if self.column.margin_bottom() != room {
            self.column.set_margin_bottom(room);
        }
        if drawn && crate::voice_consent::take_tap_on_draw() {
            let talk = self.talk.clone();
            glib::idle_add_local_once(move || talk.emit_clicked());
        }
    }

    fn composer_state(&self) {
        self.composer.internet(
            &self.w,
            tafs_core::waiting::count(&self.chat.borrow().unsent),
        );
        // The sample's taf is never at work on its chat: no Stop, no steering.
        let thinking =
            self.chat.borrow().thinking() && !matches!(self.source, ChatSource::Sample { .. });
        if let Ok(k) = taf_chat::composer(&self.w, Some(&self.taf.name), thinking) {
            let (ready, held) = if self.waits() {
                (
                    !self.attach.held().is_empty() && self.attach.can_wait(),
                    None,
                )
            } else {
                self.attach.send_state(&k.send, thinking)
            };
            self.composer.show_with(
                &k.placeholder,
                &k.send,
                &k.stop,
                thinking,
                Some((ready, held.as_deref())),
            );
        }
    }

    /// Draws what the chat holds now, unless it's what's drawn already.
    fn draw(self: &Rc<Self>) {
        self.stay_while_waiting();
        {
            let p = Rc::downgrade(self);
            glib::idle_add_local_once(move || {
                if let Some(p) = p.upgrade() {
                    p.send_waiting();
                }
            });
        }
        self.composer_state();
        self.talk_state();
        let told = self.on_drawn.borrow().clone();
        if let Some(told) = told {
            let c = self.chat.borrow();
            let any = !c.thread.messages.is_empty() || !c.unsent.is_empty() || c.live.is_some();
            drop(c);
            told(any);
        }
        // The doors read again each time the thread's messages change, and once it's read: their
        // knocks sit among them (`.task(id: chats[tafID]?.count)`).
        if let Some((model, seen)) = &self.doors {
            let c = self.chat.borrow();
            let count = c.loaded.then_some(c.thread.messages.len());
            drop(c);
            if count.is_some() && seen.get() != count {
                seen.set(count);
                model.load();
            }
        }
        // Which call each held card is, by KIFF's id: a streamed answer names its held calls so.
        let known: Vec<(String, String)> = self
            .held
            .borrow()
            .iter()
            .filter_map(|h| Some((h.kiff_id.clone()?, h.record.clone())))
            .collect();
        self.chat.borrow_mut().know_held(known);
        let held: Vec<(String, chrono::DateTime<chrono::Utc>)> = self
            .held
            .borrow()
            .iter()
            .map(|h| (h.record.clone(), h.held_at.with_timezone(&chrono::Utc)))
            // One nobody answered in time stands where it was asked.
            .chain(
                crate::needs_you::ran_out_of(&self.taf.id)
                    .into_iter()
                    .map(|r| (r.from.id, r.from.asked)),
            )
            .collect();
        // What a typed line answers is read back over the held cards as drawn here.
        self.chat.borrow_mut().held_drawn = held.clone();
        let c = self.chat.borrow();
        self.running
            .show_line(c.thread.handling.as_ref(), self.taf.trial);
        self.running.open_if_asked();
        // The list in the thread's place keeps the error out of view until Back.
        match &c.error {
            Some(why) => {
                self.error.set_label(why);
                self.error.set_visible(!self.running.is_open());
            }
            None => self.error.set_visible(false),
        }
        if !c.loaded && c.error.is_none() && c.unsent.is_empty() {
            return;
        }
        let whose = Whose {
            name: Some(&self.taf.name),
            ask_coach: self.taf.ask_coach,
        };
        let lines = match taf_chat::lines(&self.w, &c, &whose, &held, chrono::Utc::now()) {
            Ok(l) => l,
            Err(e) => {
                self.error.set_label(&e.to_string());
                self.error.set_visible(true);
                return;
            }
        };
        drop(c);
        if self.drawn.borrow().as_ref() == Some(&lines) {
            return;
        }
        let keep = self.scroller.vadjustment().value();
        let before = self.drawn.borrow().as_ref().map(|d| d.lines.len());
        self.jump.hold();
        self.jump.begin();
        let held = crate::widgets::let_go(&self.column);
        while let Some(child) = self.column.first_child() {
            self.column.remove(&child);
        }
        self.draw_lines(&lines);
        // The keyboard stays where it was, on what stands there now.
        if let Some(held) = held {
            crate::widgets::back_to(&self.column, &held);
        }
        // The held call waiting for the owner (`chatWaiting`): the taf's latest, where the
        // thread shows it, and whether it's among its last few items.
        let waiting = self
            .taf
            .held
            .iter()
            .filter_map(|h| {
                let at = lines
                    .lines
                    .iter()
                    .position(|l| matches!(l, Line::Held(k) if k == &h.record))?;
                Some((h, at))
            })
            .max_by_key(|(h, _)| h.held_at);
        let near_end = waiting.is_none_or(|(_, at)| lines.lines.len() - at <= 3);
        let pill = waiting.and_then(|(h, _)| {
            let card =
                crate::coach::named(self.column.upcast_ref(), &format!("held.{}", h.record))?;
            let words = self.w.get("chat.needs_you", &[]).ok()? + &h.summary;
            Some((words, card))
        });
        self.jump.waiting(
            pill.as_ref()
                .map(|(words, card)| (words.as_str(), card.clone())),
        );
        let (ready, grew) = (
            !lines.lines.is_empty(),
            before.is_some_and(|b| lines.lines.len() > b),
        );
        // What the pin can hold, in the thread's order (`pinNext`, `pinned`).
        let candidates = crate::chat::pin_candidates(
            &lines.pins,
            lines.unsent.iter().map(|u| (u.id, u.words.clone())),
            &lines.steering,
            lines.queued.as_ref(),
        );
        *self.drawn.borrow_mut() = Some(lines);
        // Something new below while the owner reads back: ↓'s dot.
        if grew {
            self.jump.arrived();
        }
        // The thread follows what arrives while its latest is in view (a message sent brings it
        // there), and lands first on the held call waiting, or at the newest.
        if self.follow.replace(false) {
            self.jump.following.set(true);
        }
        let jump = self.jump.clone();
        let column = self.column.clone();
        // Ahead of the window's next frame: a busy computer's frames don't hold the pin back.
        glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
            jump.drawn(&column, &candidates, keep, ready, near_end);
            glib::ControlFlow::Break
        });
    }

    fn draw_lines(self: &Rc<Self>, lines: &ChatLines) {
        let column = &self.column;
        if let Some(empty) = &lines.empty {
            let l = text(empty, 14, 400, &["tafs-dim"]);
            l.set_xalign(0.5);
            l.set_justify(gtk::Justification::Center);
            l.set_margin_top(30);
            l.set_margin_bottom(30);
            column.append(&l);
        }
        // The answer streaming now: its work block, before its first words.
        let live_at = lines.live.as_ref().and_then(|(_, at)| *at);
        // Only the words being written now are paced; those before a tool call are whole.
        let pacing = lines.lines.iter().rposition(|l| {
            matches!(
                l,
                Line::Taf {
                    streaming: true,
                    ..
                }
            )
        });
        if pacing.is_none() {
            self.live_shown.set(None);
        }
        for (i, line) in lines.lines.iter().enumerate() {
            if let (Some((work, _)), true) = (&lines.live, live_at == Some(i)) {
                column.append(&crate::chat::live_work(work));
            }
            let row: gtk::Widget = match line {
                Line::Day(said) => crate::chat::day(said),
                Line::Kickoff(note) => crate::chat::kickoff(note),
                Line::Owner {
                    text: words,
                    answered,
                    stamp,
                    menu,
                    pending,
                    files,
                    at,
                    ..
                } => self.owner_line(
                    lines,
                    words,
                    answered.as_deref(),
                    stamp.as_deref(),
                    (*menu, *pending),
                    (files, at),
                ),
                Line::Taf {
                    work,
                    delivered,
                    text: words,
                    counted,
                    refused,
                    stamp,
                    report,
                    streaming,
                    page_turn,
                    ..
                } => {
                    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
                    // Its menu: Report this answer, where it can be reported.
                    if let Some(r) = report {
                        self.reportable(&v, r);
                    }
                    if let Some(work) = work {
                        v.append(&crate::chat::work_summary(work));
                    }
                    // Where the run's result went: tafs cloud's line, above the taf's words.
                    if let Some(d) = delivered {
                        v.append(&run_line(d));
                    }
                    // Only the part being written now is paced and healed; a part finished before
                    // a tool call is drawn as written, so its own "[1]" stays.
                    // Every link in a taf's answer asks: it may come from any page it read.
                    let from = if *page_turn {
                        LinkFrom::TafPageTurn
                    } else {
                        LinkFrom::TafAnswer
                    };
                    let answer: gtk::Widget = if *streaming && pacing == Some(i) {
                        crate::chat::steady_answer_words(&self.w, words, &self.live_shown, from)
                            .upcast()
                    } else {
                        crate::chat::answer_body(&self.w, words, from).upcast()
                    };
                    answer.set_widget_name("taf-message");
                    v.append(&answer);
                    if let Some((s, failed)) = stamp {
                        v.append(&door_stamp(s, false, *failed));
                    }
                    // What the run did, counted from the record: tafs cloud's line, under them.
                    if let Some(c) = counted {
                        v.append(&run_line(c));
                    }
                    // A connection its work asked for that was refused: never folded.
                    if let Some(r) = refused {
                        v.append(&refused_lines(r));
                    }
                    v.upcast()
                }
                Line::Said {
                    voice,
                    by,
                    text: words,
                    mark,
                    ..
                } => crate::chat::said(*voice, by.as_deref(), words, mark),
                Line::Held(key) => match self.held.borrow().iter().find(|h| &h.record == key) {
                    Some(card) => {
                        let c = crate::needs_you::held_card(&self.w, card, None);
                        crate::widgets::own_card(&c, &format!("held.{key}"));
                        c.upcast()
                    }
                    None => {
                        let p = Rc::downgrade(self);
                        // Over: it goes from here, and "Do it now" goes on below.
                        let ended = Rc::new(move |_| {
                            let Some(p) = p.upgrade() else { return };
                            p.draw();
                            glib::spawn_future_local(async move { p.load().await });
                        });
                        match crate::needs_you::ran_out_in_chat(&self.w, key, ended) {
                            Some(c) => c.upcast(),
                            None => continue,
                        }
                    }
                },
                // What became of a call, from the Record, where its card was or when answered.
                Line::Outcome(o) => crate::coach::outcome(o).upcast(),
                // Someone wrote through a door: its card, answered here, eight lines of it.
                Line::Knock(k) => match &self.doors {
                    Some((model, _)) => {
                        let busy = model.state.borrow().busy;
                        let card = crate::knocks::knock_card(
                            model,
                            Some(&self.taf.name),
                            k,
                            busy,
                            false,
                            &self.column,
                        );
                        crate::widgets::own_card(&card, &format!("knock.{}", k.id));
                        card.upcast()
                    }
                    None => continue,
                },
                Line::Result(r) => self.result_card(r),
                Line::Loop {
                    id,
                    title,
                    text: words,
                    options,
                    answered,
                    taken,
                } => self.loop_card(id, title, words, options, answered.as_deref(), *taken),
                Line::Question {
                    id,
                    title,
                    text: words,
                    options,
                    answered,
                    taken,
                } => self.question_card(id, title, words, options, answered.as_deref(), *taken),
                Line::AskCoach { text: words, ask } => {
                    let p = panel(false);
                    let l = text(words, 15, 400, &["tafs-ink"]);
                    p.append(&l);
                    if let Some(ask) = ask {
                        // Coach on this taf, the card's words in its box (`askCoachAbout`).
                        let b = outline(ask);
                        b.set_widget_name("taf-chat.ask-coach");
                        let (taf, name, say) =
                            (self.taf.id.clone(), self.taf.name.clone(), words.clone());
                        b.connect_clicked(move |_| {
                            crate::coach_start::improve(&taf, &name, Some(&say))
                        });
                        p.append(&b);
                    }
                    p.upcast()
                }
            };
            // When it was sent, small, under it; none while it's still being written.
            let row = match line {
                Line::Owner { sent: Some(at), .. } => crate::chat::with_sent_time(row, at, true),
                Line::Taf { sent: Some(at), .. } => crate::chat::with_sent_time(row, at, false),
                Line::Said {
                    voice,
                    sent: Some(at),
                    ..
                } => crate::chat::with_sent_time(row, at, !voice),
                _ => row,
            };
            // What the pin can hold: the owner's message, by its id.
            if let Some((_, c)) = lines.pins.iter().find(|(at, _)| *at == i) {
                self.jump.row(&c.id, &row);
            }
            column.append(&row);
        }
        let busy = self.chat.borrow().sending;
        for u in &lines.unsent {
            let row = self.unsent(u, busy);
            self.jump.row(&format!("u|{}", u.id), &row);
            column.append(&row);
        }
        // What the taf is doing and the steps it took, under its words so far; the dots while
        // nothing streams.
        match &lines.live {
            Some((work, None)) => column.append(&crate::chat::live_work(work)),
            Some(_) => {}
            None => {
                if let Some(answering) = &lines.thinking {
                    column.append(&crate::chat::dots(answering));
                }
            }
        }
        // Written to the run while it goes, not read yet.
        for (i, (words, note)) in lines.steering.iter().enumerate() {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
            v.append(&owner(words, None, true));
            let n = text(note, 12, 400, &["tafs-dim"]);
            n.set_xalign(1.0);
            v.append(&n);
            self.jump.row(&format!("steer|{i}"), &v);
            column.append(&v);
        }
        // It failed part-way: what went through before, and Retry, which sends its message again.
        if let Some((words, retry)) = &lines.failed {
            let h = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            h.add_css_class("tafs-notice");
            h.add_css_class("tafs-failed-run");
            let l = text(words, 14, 400, &["tafs-ink"]);
            l.set_hexpand(true);
            h.append(&l);
            // Only where tafs cloud says that sending it again is safe.
            if let Some(retry) = retry {
                let b = gtk::Button::with_label(retry);
                b.add_css_class("flat");
                b.set_sensitive(!busy);
                let p = self.clone();
                b.connect_clicked(move |_| p.retry_run());
                h.append(&b);
            }
            column.append(&h);
        }
        // Stopped at its own cap, with no words: why.
        if let Some(capped) = &lines.capped {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
            b.add_css_class("tafs-notice");
            b.add_css_class("amber");
            b.append(&text(capped, 14, 400, &["tafs-ink"]));
            column.append(&b);
        }
        // How a silent run ended: tafs cloud's words as they are, last, in the dim colour (it isn't
        // a failure), with nothing to press.
        if let Some(ended) = &lines.ended {
            let l = text(ended, 14, 400, &["tafs-dim"]);
            l.set_selectable(true);
            l.set_widget_name("chat.ended");
            column.append(&l);
        }
        // tafs cloud holds it, and sends it once the taf is done (`QueuedBubble`).
        if let Some((words, waits)) = &lines.queued {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
            let b = owner(words, None, false);
            b.add_css_class("tafs-unsent");
            v.append(&b);
            let n = text(waits, 13, 400, &["tafs-dim"]);
            n.set_xalign(1.0);
            v.append(&n);
            self.jump.row("queued", &v);
            column.append(&v);
        }
    }

    /// The owner's words, with the door they came through above them; a message sent from here
    /// has its menu: Send again, Edit and send, Copy.
    fn owner_line(
        self: &Rc<Self>,
        lines: &ChatLines,
        words: &str,
        answered: Option<&str>,
        stamp: Option<&str>,
        (menu, pending): (bool, bool),
        (files, at): (
            &[tafs_core::coach::Attachment],
            &chrono::DateTime<chrono::Utc>,
        ),
    ) -> gtk::Widget {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
        if let Some(s) = stamp {
            v.append(&door_stamp(s, true, false));
        }
        let b = owner(words, answered, false);
        if pending {
            b.set_opacity(0.7);
        }
        if menu {
            let (again, edit, copy) = lines.menu.clone();
            let send_words = words.to_string();
            let edit_words = words.to_string();
            let copy_words = words.to_string();
            let (p, q) = (Rc::downgrade(self), Rc::downgrade(self));
            let widget = b.clone();
            crate::chat::menu_on(
                &b,
                vec![
                    (
                        again,
                        Rc::new(move || {
                            if let Some(p) = p.upgrade() {
                                p.send_words(&send_words, false);
                            }
                        }),
                    ),
                    (
                        edit,
                        Rc::new(move || {
                            if let Some(q) = q.upgrade() {
                                q.composer.set_draft(&edit_words);
                                q.composer.view.grab_focus();
                            }
                        }),
                    ),
                    (
                        copy,
                        Rc::new(move || widget.clipboard().set_text(&copy_words)),
                    ),
                ],
            );
        }
        // Files sent alone have no words: their chips stand for the message.
        if !words.is_empty() || files.is_empty() {
            v.append(&b);
        }
        if !files.is_empty() {
            v.append(&crate::chat::message_files(
                &self.w,
                files,
                at,
                &self.attach,
            ));
        }
        v.upcast()
    }

    /// The answer's menu (`reportable`): Report this answer, which opens its sheet.
    fn reportable(self: &Rc<Self>, on: &gtk::Box, r: &tafs_core::report::Reported) {
        let to = match &self.source {
            ChatSource::Cloud {
                token,
                languages,
                signed_out,
            } => crate::report_sheet::ReportTo::Cloud {
                token: token.clone(),
                languages: languages.clone(),
                signed_out: signed_out.clone(),
            },
            _ => crate::report_sheet::ReportTo::Nowhere,
        };
        let (w, taf, r, at) = (self.w.clone(), self.taf.id.clone(), r.clone(), on.clone());
        crate::chat::menu_on(
            on,
            vec![(
                self.w.line("report.menu").unwrap_or_default(),
                Rc::new(move || {
                    crate::report_sheet::open(
                        w.clone(),
                        at.upcast_ref(),
                        taf.clone(),
                        r.clone(),
                        to.clone(),
                    )
                }),
            )],
        );
    }

    /// `UnsentBubble`: the words dimmed, then why. A send refused for a halt says so, and where
    /// Resume would be, why this computer can't: resuming is signed, on the phone.
    fn unsent(self: &Rc<Self>, u: &UnsentLines, busy: bool) -> gtk::Widget {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let b = owner(&u.words, None, false);
        b.add_css_class(if u.waits { "tafs-waits" } else { "tafs-unsent" });
        v.append(&crate::attach::with_files(
            b.upcast(),
            &u.files,
            !u.words.is_empty(),
        ));
        crate::coach::unsent_menu(&v, &u.copy, &u.words, &u.delete, {
            let (p, id) = (Rc::downgrade(self), u.id);
            move || {
                if let Some(p) = p.upgrade() {
                    p.discard(id);
                }
            }
        });
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        h.set_halign(gtk::Align::End);
        let m = symbol(
            if u.halted {
                crate::widgets::icon_for("hand.raised.fill")
            } else {
                "dialog-error-symbolic"
            },
            13,
        );
        m.add_css_class("tafs-no");
        m.set_valign(gtk::Align::Start);
        m.set_accessible_role(gtk::AccessibleRole::Presentation);
        if !u.waits {
            h.append(&m);
        }
        let note = text(
            &u.note,
            13,
            400,
            &[if u.waits { "tafs-dim" } else { "tafs-no" }],
        );
        note.set_xalign(1.0);
        note.set_justify(gtk::Justification::Right);
        h.append(&note);
        v.append(&h);
        if let Some(n) = &u.resume_note {
            let l = text(n, 12, 400, &["tafs-dim"]);
            l.set_xalign(1.0);
            l.set_justify(gtk::Justification::Right);
            v.append(&l);
        }
        if let Some(cant) = &u.cant {
            let c = crate::approval::not_ready(cant);
            c.set_halign(gtk::Align::End);
            c.set_hexpand(false);
            for child in std::iter::successors(c.first_child(), |w| w.next_sibling()) {
                if let Ok(l) = child.clone().downcast::<gtk::Label>() {
                    l.set_xalign(1.0);
                    l.set_justify(gtk::Justification::Right);
                }
            }
            v.append(&c);
        }
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        row.set_halign(gtk::Align::End);
        let link = |words: &str, strong: bool| {
            let b = gtk::Button::with_label(words);
            b.add_css_class("tafs-unsent-act");
            if strong {
                b.add_css_class("strong");
            }
            b
        };
        let id = u.id;
        if let Some(edit) = &u.edit {
            let b = link(edit, false);
            let p = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    p.edit(id);
                }
            });
            row.append(&b);
        }
        if let Some(retry) = &u.retry {
            let b = link(retry, !u.halted);
            b.set_sensitive(!busy);
            let p = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    p.retry(id);
                }
            });
            row.append(&b);
        }
        if row.first_child().is_some() {
            v.append(&row);
        }
        v.upcast()
    }
}

/// One of tafs cloud's lines about a run, beside the taf's words (`RunLine`): 13, soft, as written.
fn run_line(words: &str) -> gtk::Label {
    let l = text(words, 13, 400, &["tafs-soft"]);
    l.set_selectable(true);
    l
}

/// A refused connection's lines (`RefusedLines`), each as tafs cloud wrote it: the step's in the
/// failure colour, then why and what to do next.
fn refused_lines(r: &tafs_core::coach::Refused) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_widget_name("taf-refused");
    for (i, line) in r.lines().iter().enumerate() {
        let l = if i == 0 {
            text(line, 13, 500, &["tafs-no"])
        } else {
            text(line, 13, 400, &["tafs-soft"])
        };
        l.set_selectable(true);
        v.append(&l);
    }
    v
}

/// `DoorStamp`: monospaced 10 medium, in the blue, or the failure colour when it wasn't sent back.
fn door_stamp(words: &str, from_owner: bool, failed: bool) -> gtk::Label {
    let l = text(
        words,
        10,
        500,
        &[if failed { "tafs-no" } else { "tafs-blue" }],
    );
    l.add_css_class("tafs-mono");
    crate::widgets::plain_if_ideographic(&l, words);
    l.set_lines(2);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_xalign(if from_owner { 1.0 } else { 0.0 });
    l.update_property(&[gtk::accessible::Property::Label(&words.to_lowercase())]);
    l
}

#[cfg(test)]
mod tests {
    /// Attack: a message waits, its chat is opened again and left, and the internet comes back. The page from before took the new
    /// one's place, each saw the other in it, and the message stayed until somebody looked. Seen by hand on 25 December.
    /// Attack: a mail was approved on the phone eleven minutes after its taf asked, and the open chat on the computer still offered
    /// Approve two and a half minutes later, with the taf's answer missing, while the list beside it had heard. Seen by hand.
    #[test]
    fn an_open_chat_hears_that_a_held_call_was_answered_elsewhere() {
        let same = |a: &[&str], b: &[&str]| super::same_calls(a.iter().copied(), b.iter().copied());
        // Answered, come, and one for another: each is read. The same ones aren't, in another order either.
        assert!(!same(&["r1"], &[]));
        assert!(!same(&[], &["r1"]));
        assert!(!same(&["r1"], &["r2"]));
        assert!(same(&["r1", "r2"], &["r2", "r1"]));
        assert!(same(&[], &[]));
        // Told by the same read of Home as the list is.
        let shell = include_str!("shell.rs");
        let read = &shell[shell.find("    pub fn home_read(").unwrap()..];
        let read = &read[..read.find("\n    }\n").unwrap()];
        assert!(read.contains("crate::taf_chat::home_read(&tafs);"));
        // The calls, then what the taf wrote since, and it's followed anew for what it writes yet.
        let chat = include_str!("taf_chat.rs");
        let heard = &chat[chat.find("\npub fn home_read(").unwrap()..];
        let heard = &heard[..heard.find("\n}\n").unwrap()];
        let at = |what: &str| heard.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("if same && !ran_since {") < at("page.reread_held().await;"));
        assert!(at("page.reread_held().await;") < at("page.load_now().await;"));
        assert!(at("page.load_now().await;") < at("page.polls.borrow_mut().seen_again();"));
    }

    /// Attack: after a run at its hour, Runs went on saying that very hour as the next one until the page was opened again. The line
    /// is said anew at each read of Home, before a Card that's as it was ends the look.
    #[test]
    fn runs_says_the_next_run_at_each_read_of_home() {
        let page = include_str!("taf.rs");
        assert!(page.contains("next_run.set(Some(&next));"));
        let again = &page[..page.find("CARDS_AGAIN.with(|c| *c.borrow_mut()").unwrap()];
        let at = |what: &str| again.rfind(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("(next_run.upgrade(), &t.runs_line)") < at("next.set_text(line);"));
        assert!(at("next.set_text(line);") < at("if *cards.borrow() == t.cards {"));
        // And its runs are read again there, where one began or one shown was under way: "Working on it" stayed after its end.
        assert!(at("runs(moved, t.runs_line") < at("if *cards.borrow() == t.cards {"));
        // Its work, over them, says the next run from a read of its own: read again as that line changes, on the same look.
        assert!(page.contains("if line.replace(next.clone()) != next || moved {"));
        assert!(page.contains("if on_screen && (moved || under_way.get()) {"));
        assert!(include_str!("runs_panel.rs").contains("under_way.set(page.under_way());"));
    }

    /// Attack: a list that came at its hour, or by Run now, with its chat open: the chat ended with Saturday's until it was opened
    /// again, since it owed nothing and no held call had moved. Seen by hand.
    #[test]
    fn an_open_chat_hears_that_its_taf_ran() {
        let chat = include_str!("taf_chat.rs");
        // Home tells when the newest run began, and it's taken from each read of Home, a held call moved or not.
        assert!(include_str!("main.rs").contains("last_run: t.last_run,"));
        let heard = &chat[chat.find("\npub fn home_read(").unwrap()..];
        let heard = &heard[..heard.find("\n}\n").unwrap()];
        let at = |what: &str| heard.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("page.last_run.replace(ran) != ran") < at("if same && !ran_since {"));
        // Come back to, from Activity or another window, it's read once whatever it owed.
        let follow = &chat[chat.find("    async fn follow_chat(").unwrap()..];
        let follow = &follow[..follow.find("\n    }\n").unwrap()];
        let at = |what: &str| follow.find(what).unwrap_or_else(|| panic!("{what}"));
        let owes_nothing = at("let Some(owner) = owner else {");
        assert!(at("let back = std::mem::take(&mut hidden);") < owes_nothing);
        // Behind another tab of the page its window is still seen, and it isn't.
        assert!(
            at("if !crate::chat::seen(self.root.upcast_ref()) || !self.root.is_mapped() {")
                < at("let back = std::mem::take(&mut hidden);")
        );
        assert!(owes_nothing < at("if back || quiet || (to_come && due) {"));
        // And with nobody coming or going, every five minutes or so, counted from its last read, whatever read it.
        assert!(at("let quiet = Instant::now() >= self.quiet_due.get();") < owes_nothing);
        assert!(owes_nothing < at("if due || quiet {"));
        let load = &chat[chat.find("    async fn load(").unwrap()..];
        let load = &load[..load.find("\n    }\n").unwrap()];
        let at = |what: &str| load.find(what).unwrap_or_else(|| panic!("{what}"));
        assert!(at("self.quiet_due.set(") < at("let read = gtk::gio::spawn_blocking("));
    }

    #[test]
    fn the_page_drawn_last_sees_to_what_waits_and_the_one_before_never_takes_its_place() {
        use super::{sees_to_it, HashMap, Rc};
        let (before, last) = (Rc::new("before"), Rc::new("last"));
        let mut kept = HashMap::new();
        sees_to_it(&mut kept, Some(&before), "taf", &before, true);
        assert!(Rc::ptr_eq(&kept["taf"], &before));
        // Opened again: the new page is the last one drawn.
        kept.remove("taf");
        sees_to_it(&mut kept, Some(&last), "taf", &last, true);
        // Told that the internet is back, the page from before looks too, whether it still sees a message or not.
        for waits in [true, false] {
            assert!(sees_to_it(&mut kept, Some(&last), "taf", &before, waits).is_none());
            assert!(Rc::ptr_eq(&kept["taf"], &last), "waits: {waits}");
        }
        // Gone: its page is let go.
        assert!(sees_to_it(&mut kept, Some(&last), "taf", &last, false).is_some());
        assert!(kept.is_empty());
    }

    /// The body of `fn name` in this file, to its closing brace at the start of a line.
    fn body(name: &str) -> &'static str {
        let src = include_str!("taf_chat.rs");
        let start = src.find(&format!("\nfn {name}(")).expect(name);
        let end = src[start..].find("\n}\n").expect("its end");
        &src[start..start + end]
    }

    /// Talk's face is the Calling still whatever the taf's state, with no rings and no bounce:
    /// the chat never reads the taf's state or a result's arrival for it.
    #[test]
    fn talk_s_face_is_the_calling_still_with_no_rings_or_bounce() {
        let src = include_str!("taf_chat.rs");
        let made = src
            .find("let talk_face = crate::mascot::Mascot::new(")
            .unwrap();
        let made = &src[made..made + 320];
        assert!(made.contains("tafs_core::mascot_motion::TALK_BUTTON_FACE,"));
        assert!(made.contains("talk_face.without_rings();"));
        let at = src.find("    fn talk_state(&self) {").unwrap();
        let state = &src[at..at + src[at..].find("\n    }\n").unwrap()];
        assert!(!state.contains("talk_face.set_state("));
        assert!(!state.contains("result_arrived"));
        assert!(!state.contains("self.taf.state"));
        let mascot = include_str!("mascot.rs");
        assert!(mascot.contains("for ring in f.rings.iter().filter(|_| !self.no_rings.get()) {"));
    }

    #[test]
    fn a_call_s_start_waits_at_most_its_15_s() {
        let start = body("start_call");
        assert!(start.contains("crate::ai_consent::send_within("));
        assert!(start.contains("Some(tafs_core::voice::START_WITHIN)"));
        assert!(!start.contains("crate::ai_consent::send(&w"));
        // Any answer or none clears `starting`, so Talk can be tapped again.
        let sent = start.find("send_within(").unwrap();
        assert!(start[sent..].contains("p.starting.set(false);"));
    }

    #[test]
    fn a_call_s_end_reads_the_chat_again_once_its_screen_is_gone() {
        let end = body("end_call");
        let gone = end.find("remove_overlay").expect("the screen goes");
        let jump = end
            .find("call_ended()")
            .expect("the chat lands at its latest");
        let read = end
            .find("load_now().await")
            .expect("the chat is read again");
        assert!(gone < jump && jump < read);
        // Only when a call was on screen: Esc with no call reads nothing.
        let on_screen = end.find("if let Some(screen) = screen").unwrap();
        assert!(on_screen < read);
        // Ended from the bar too: the bar goes, the call's state with it, and Talk comes back.
        assert!(end.contains("p.root.remove(&bar.root);"));
        assert!(end.contains("p.call_since.set(None);"));
        assert!(end.contains("p.talk_state();"));
    }

    /// The call made small: the screen is put aside, the bar goes over the chat, and the chat is
    /// read again at its newest; the bar opens the same screen again, never a new call.
    #[test]
    fn the_call_made_small_keeps_the_call_and_reads_the_chat() {
        let small = body("make_small");
        let aside = small
            .find("remove_overlay(&screen.root)")
            .expect("put aside");
        let over = small.find("p.root.prepend(&bar.root)").expect("the bar");
        let read = small.find("load_now().await").expect("read again");
        assert!(aside < over && over < read);
        assert!(!small.contains("start_call") && !small.contains("hangup"));
        let open = body("open_full");
        assert!(open.contains("p.root.remove(&bar.root);"));
        assert!(open.contains("p.call_layer.add_overlay(&screen.root);"));
        assert!(!open.contains("call_screen("));
    }

    /// Mute goes to the link (silence in the frames' place) and to the status; the live call
    /// keeps it as each message comes, and a link opened after the tap starts muted.
    #[test]
    fn mute_reaches_the_microphone_and_stays_through_the_call() {
        let mute = body("set_muted");
        assert!(mute.contains("link.set_muted(muted);"));
        assert!(mute.contains("p.call_now.borrow_mut().muted = muted;"));
        let open = body("open_call");
        assert!(open.contains("call.muted = p.call_now.borrow().muted;"));
        assert!(open.contains("link.set_muted(p.call_now.borrow().muted);"));
        // A turn that ends reads the chat under the bar again.
        assert!(open.contains("tafs_core::voice_socket::turn_ended(before.doing, call.doing)"));
    }

    /// Talk's room comes once the voice read is in, after the chat landed at its newest: the thread
    /// goes back to its foot then, after the layout that grew it, so the latest ends above Talk.
    #[test]
    fn the_chat_at_its_newest_takes_talk_s_room_in() {
        let src = include_str!("chat.rs");
        let changed = &src[src.find("scroller.vadjustment().connect_changed(").unwrap()..];
        let changed = &changed[..changed.find("});").unwrap()];
        assert!(changed.contains("j.keep_following();"));
        let follow = &src[src.find("fn keep_following(").unwrap()..];
        let follow = &follow[..follow.find("\n    }\n").unwrap()];
        assert!(follow.contains("glib::idle_add_local_once("));
        assert!(follow.contains("!j.following.get()"));
        assert!(follow.contains("j.pin.borrow().pinned().is_some()"));
        assert!(follow.contains("adj.set_value(end);"));
        assert!(follow.contains("view.queue_allocate();"));
    }

    /// The call bar's screenshots are at the mockup's time, 0:42 made small and 0:58 muted, set
    /// before the bar is drawn: a call from files has no start of its own.
    #[test]
    fn the_call_bar_s_screenshots_are_at_the_mockup_s_time() {
        let src = include_str!("taf_chat.rs");
        let start = &src[src.find("fn start_call(p: &Rc<Page>)").unwrap()..];
        let start = &start[..start.find("\n}\n").unwrap()];
        let shot = &start[start.find("if small {").unwrap()..];
        let since = shot
            .find("p.call_since.set(std::time::Instant::now().checked_sub(ago));")
            .unwrap();
        assert!(shot.contains("Duration::from_secs(if muted { 58 } else { 42 })"));
        assert!(since < shot.find("make_small(p);").unwrap());
        assert_eq!(tafs_core::voice_socket::call_time(42), "0:42");
        assert_eq!(tafs_core::voice_socket::call_time(58), "0:58");
    }

    /// A locked screen ends the call (`call_lock`), and so does the window put away or minimised:
    /// the watch, the window's with it, starts with the start, before tafs cloud is asked; a lock
    /// then takes it, the window is read again at the answer, and that opens nothing, no
    /// microphone. Once
    /// open, a lock ends the call as End call does (the hangup, then no audio: `voice_link`'s
    /// `no_audio_goes_out_once_end_call_has_asked`), and the watch goes with the call.
    #[test]
    fn a_locked_screen_ends_the_call() {
        let src = include_str!("taf_chat.rs");
        let body = |name: &str| {
            let f = &src[src.find(name).unwrap()..];
            f[..f.find("\n}\n").unwrap()].to_string()
        };
        let start = body("fn start_call(p: &Rc<Page>)");
        let watched = start
            .find("*p.lock_watch.borrow_mut() = Some(lock_watch(p));")
            .unwrap();
        assert!(start.find("p.starting.set(true);").unwrap() < watched);
        assert!(watched < start.find("crate::ai_consent::send_within(").unwrap());
        let answered = &start[start.find("p.starting.set(false);").unwrap()..];
        let taken = answered
            .find("let watch = p.lock_watch.borrow_mut().take();")
            .unwrap();
        let gate = answered
            .find("if !p.call_layer.is_mapped()\n            || watch.is_none()")
            .unwrap();
        let read_again = answered
            .find("|| crate::call_lock::out_of_view(p.root.upcast_ref())")
            .unwrap();
        assert!(taken < gate && gate < read_again);
        assert!(read_again < answered.find("open_call(&p, start, watch)").unwrap());
        let open = body("fn open_call(");
        let kept = open.find("*p.lock_watch.borrow_mut() = watch;").unwrap();
        assert!(
            kept < open
                .find("crate::voice_audio::Audio::microphone()")
                .unwrap()
        );
        let watch = body("fn lock_watch(p: &Rc<Page>)");
        assert!(watch.contains("let Some(p) = weak.upgrade() else { return };"));
        assert!(watch.ends_with("watch.window(p.root.upcast_ref());\n    watch"));
        let ends = watch.find("if p.call.borrow().is_some() {").unwrap();
        assert!(
            watch[ends..].starts_with("if p.call.borrow().is_some() {\n            end_call(&p);")
        );
        assert!(watch[ends..].contains("} else {\n            p.lock_watch.borrow_mut().take();"));
        let end = body("fn end_call(p: &Rc<Page>)");
        let gone = end.find("p.lock_watch.borrow_mut().take();").unwrap();
        assert!(gone < end.find("link.hangup();").unwrap());
    }

    /// Talk is hidden while a call is on, the screen's or the bar's.
    #[test]
    fn talk_is_hidden_while_a_call_is_on() {
        let src = include_str!("taf_chat.rs");
        let state = &src[src.find("fn talk_state(&self)").unwrap()..];
        let drawn = &state[..state.find("self.talk.set_visible(drawn);").unwrap()];
        assert!(drawn.contains("&& self.call.borrow().is_none()"));
    }
}
