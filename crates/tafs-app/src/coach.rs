//! Coach in Coach mode's panel (`SetupChatView` at a regular width, `coach_mode.rs`): Coach's conversation as tafs
//! cloud reads it with this computer's proof, drawn as the iPad draws it, with its message box.
//! The owner writes to Coach, unsigned, as the session (`TafsCloud.sendMessage`, `steer`, `stop`);
//! the sent message shows at once until tafs cloud's copy takes its place, and the thread is read
//! as it streams, and read again as a fallback while nothing streams (`followSetup`, backing off).
//! A confirm's choices and a questions card are answered here as data (`answerCard`); where an
//! approval's or a sign-in's buttons would be, it says this computer can't approve
//! (`ApprovalGate`), under tafs cloud's `wider` line. The lines are `tafs-core/src/coach_lines.rs`,
//! what's sent and how the conversation holds it `tafs-core/src/coach_send.rs`.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::chat::Streamed;
use adw::prelude::*;
use gtk::glib;
use tafs_core::chat_links::LinkFrom;
use tafs_core::coach::{self, Kind, SetupThread};
use tafs_core::coach_box::{BoxId, Boxes, CameBack, Place};
use tafs_core::coach_lines::{
    ApprovalLines, Card, CoachLines, ComposerLines, DraftShown, EndedLines, Line, Listed, Mark,
    Outcome, PlanLines, PlanStep, ResultLines, SignInLines, Tone, UnsentLines,
};
use tafs_core::coach_send::{
    self, CardSend, Conversation, Delivery, Polls, QuestionSelection, Refusal, Steered, Submit,
    Went,
};
use tafs_core::coach_tools::CoachTools;
use tafs_core::first_pages::Signer;
use tafs_core::session::KeptSession;
use tafs_core::setup_approval;
use tafs_core::sidebar::{Mode, Selection};
use tafs_core::signin::Answer;
use tafs_core::talks_first::Talked;
use tafs_core::words::WordBook;

use crate::chat::{owner, Composer, Sent};
use crate::widgets::{eyebrow, one_line, outline, panel, primary, symbol, text};

/// Where Coach's conversation is read from, and where what's written goes.
#[derive(Clone)]
pub enum CoachSource {
    /// A conversation as tafs cloud answers it, from a file: nothing is read again or sent. With
    /// `chats`, Coach's chats as tafs cloud lists them, and Previous conversations open over it.
    File {
        thread: std::path::PathBuf,
        chats: Option<std::path::PathBuf>,
        /// KIFF's answers to the drafts the approvals name, by id (`{"status", "answer"}`).
        drafts: Option<std::path::PathBuf>,
        /// tafs cloud's `GET /v1/setup` answer, for Coach's tools.
        setup: Option<std::path::PathBuf>,
        /// A stream's events (`event:` and `data:` lines): an answer as it streams, from a
        /// message just sent, after the thread.
        stream: Option<std::path::PathBuf>,
    },
    /// tafs cloud, as the session, with this device's proof when it has a key and KIFF names
    /// this computer. `signed_out` is called when tafs cloud says the session is over.
    Cloud {
        kept: Box<KeptSession>,
        languages: Vec<&'static str>,
        signed_out: Rc<dyn Fn()>,
    },
    /// The sample has no Coach: its title alone, as before.
    None,
}

thread_local! {
    /// A screenshot opens Coach's tools step over the conversation.
    pub static OPEN_TOOLS: Cell<bool> = const { Cell::new(false) };
    /// What the owner is typing to Coach, not sent yet (`setupDraft`), one box for each conversation:
    /// kept while the app runs, so leaving Coach and coming back keeps it. Signing out forgets them.
    static BOXES: RefCell<Boxes> = RefCell::default();
    /// What the chats that aren't on screen are sent from; none while signed out.
    static AWAY: RefCell<Option<Rc<Away>>> = const { RefCell::new(None) };
    static GOING_ON: Cell<bool> = const { Cell::new(false) };
    /// The files picked for each, by its box.
    static TRAYS: RefCell<HashMap<BoxId, Rc<crate::attach::Tray>>> = RefCell::default();
    /// The page on screen, the last one made: told when its box or its files change.
    static ON_SCREEN: RefCell<std::rc::Weak<Page>> = const { RefCell::new(std::rc::Weak::new()) };
    /// Words an opener brings, for the box of the conversation Coach opens on.
    static BROUGHT: RefCell<Option<String>> = const { RefCell::new(None) };
    /// tafs cloud's recipes as the account's read had them (`model.recipes`), for the empty chat.
    static RECIPES: RefCell<Option<Rc<tafs_core::recipes::Recipes>>> = const { RefCell::new(None) };
}

/// The recipes Coach's empty chat lists, from the account's read; none, none listed.
pub fn set_recipes(recipes: Option<tafs_core::recipes::Recipes>) {
    RECIPES.with(|r| *r.borrow_mut() = recipes.map(Rc::new));
}

/// Home read again: the page on screen knows the tafs there are now, so what it set up opens, and an empty chat opened before
/// the first read lists what that read brought. Nothing new, and nothing is drawn (`Drawn`).
pub fn home_read(listed: Rc<Vec<Listed>>) {
    let Some(page) = ON_SCREEN.with(|p| p.borrow().upgrade()) else {
        return;
    };
    if page.open() {
        *page.listed.borrow_mut() = listed.clone();
        page.draw();
        // A no given on another device is told to nobody in this chat: Home alone is read again for it.
        let versions = {
            let mut c = page.conv.borrow_mut();
            c.versions_moved();
            c.versions_to_read(&listed)
        };
        if !versions.is_empty() {
            glib::spawn_future_local(async move {
                page.read_versions(versions).await;
                page.draw();
            });
        }
    }
}

/// A version got its no here, on Coach's card or on its own page: Coach's card for it says so at once, with nothing read.
pub fn said_no(taf: &str, no: &tafs_core::versions::Declined) {
    let Some(page) = ON_SCREEN.with(|p| p.borrow().upgrade()) else {
        return;
    };
    if let Some(v) = page.conv.borrow_mut().versions.get_mut(taf) {
        v.declined(no);
    }
    if page.open() {
        page.draw();
    }
}

/// What a message that waits in a chat with Coach needs to go while that chat isn't on screen.
struct Away {
    w: Rc<WordBook>,
    token: String,
    languages: Vec<&'static str>,
    /// Coach's taf at tafs cloud.
    setup: String,
}

/// How often those chats are looked at while something waits in one, and the longest a send takes.
const AWAY_AGAIN: std::time::Duration = std::time::Duration::from_secs(5);
const AWAY_SEND: std::time::Duration = std::time::Duration::from_secs(60);

/// What waits in the chats that aren't on screen goes, until nothing does or the internet is gone again.
fn go_on_away() {
    if GOING_ON.with(|g| g.replace(true)) {
        return;
    }
    glib::spawn_future_local(async {
        while crate::internet::here() {
            let Some(away) = AWAY.with(|a| a.borrow().clone()) else {
                break;
            };
            let shown = ON_SCREEN
                .with(|p| p.borrow().upgrade())
                .filter(|p| p.open())
                .map(|p| p.at.get());
            let waiting = BOXES.with(|b| b.borrow().waiting_away(shown));
            if waiting.is_empty() {
                break;
            }
            for (id, target) in waiting {
                one_away(&away, id, target).await;
            }
            glib::timeout_future(AWAY_AGAIN).await;
        }
        GOING_ON.with(|g| g.set(false));
    });
}

/// The next message of box `id`, sent to its own chat. It stays kept as tried until tafs cloud has answered: opened meanwhile,
/// its chat shows it, and sends it again under the same id, which is acted on once.
async fn one_away(away: &Rc<Away>, id: BoxId, target: coach_send::ChatTarget) {
    let mut rows = BOXES.with(|b| b.borrow().unsent(id).to_vec());
    crate::attach::waiting_now(&mut rows);
    let next = tafs_core::waiting::next(true, &mut rows);
    let Some(mut message) = next else {
        return BOXES.with(|b| b.borrow_mut().keep_unsent(id, &rows));
    };
    message.waits = coach_send::Waits::Tried;
    rows.push(message.clone());
    rows.sort_by_key(|u| u.at);
    BOXES.with(|b| b.borrow_mut().keep_unsent(id, &rows));
    let body = coach_send::message_body(
        &message.text,
        &target,
        &message.attachments().unwrap_or_default(),
        message.client_id.as_deref(),
    );
    let a = away.clone();
    let (token, languages, path) = (
        a.token.clone(),
        a.languages.clone(),
        coach_send::messages_path(&a.setup),
    );
    let answer = gtk::gio::spawn_blocking(move || {
        crate::kiff::cloud_send_within(
            &token,
            &languages,
            "POST",
            &path,
            Some(&body),
            Some(AWAY_SEND),
        )
    })
    .await;
    // Not reached, it waits on under its id; at 401 the session is over, and the next read says so.
    let Ok(Ok(answer)) = answer else { return };
    if answer.status == 401 {
        return;
    }
    let mut rows = BOXES.with(|b| b.borrow().unsent(id).to_vec());
    let Some(at) = rows.iter().position(|u| u.id == message.id) else {
        return;
    };
    if (200..300).contains(&answer.status) {
        rows.remove(at);
        if let Some(sent) = message.client_id.as_deref() {
            crate::attach::waited(sent);
        }
        BOXES.with(|b| b.borrow_mut().keep_unsent(id, &rows));
        if let Went::Taken(Some(session)) = coach_send::went(answer.status, &answer.body) {
            change_box(id, |b| b.named(id, &session));
        }
        return;
    }
    let r = Refusal::read(answer.status, &answer.body);
    // Refused: only its person sends it again, and it says why.
    rows[at].waits = coach_send::Waits::No;
    rows[at].why = r.words(&away.w).unwrap_or_default();
    rows[at].halted = r.halted.clone();
    BOXES.with(|b| b.borrow_mut().keep_unsent(id, &rows));
}

/// The files picked for the conversation in box `at`.
fn tray_of(at: BoxId) -> Rc<crate::attach::Tray> {
    let at = BOXES.with(|b| b.borrow().now(at)).unwrap_or(at);
    TRAYS.with(|t| t.borrow_mut().entry(at).or_default().clone())
}

/// A change to box `of`, whichever page is on screen: where it joins another, its files go too, and the
/// page that shows it draws what it holds now.
fn change_box(of: BoxId, change: impl FnOnce(&mut Boxes)) {
    let (before, after) = BOXES.with(|b| {
        let mut b = b.borrow_mut();
        let before = b.now(of);
        change(&mut b);
        (before, b.now(of))
    });
    let (Some(before), Some(after)) = (before, after) else {
        return;
    };
    if before != after {
        let left = TRAYS.with(|t| t.borrow_mut().remove(&before));
        if let Some(left) = left {
            left.join(&tray_of(after));
        }
    }
    let page = ON_SCREEN.with(|p| p.borrow().upgrade());
    if let Some(p) = page {
        if BOXES.with(|b| b.borrow().now(p.at.get())) == Some(after) {
            p.show_box();
        }
    }
}

/// A chat deleted for good: what was written and picked for it goes too. An archived one keeps them,
/// since it can be put back.
fn drop_box(session: &str) {
    let gone = BOXES.with(|b| b.borrow_mut().deleted(session));
    if let Some(gone) = gone {
        TRAYS.with(|t| t.borrow_mut().remove(&gone));
    }
}

/// Whether `a` and `b` are the same conversation's box: never past a sign-out.
fn same_box(a: BoxId, b: BoxId) -> bool {
    BOXES.with(|x| {
        let x = x.borrow();
        x.now(a).is_some() && x.now(a) == x.now(b)
    })
}

/// The message `d` as it was sent, for its words if they come back.
fn came_back(d: &Delivery) -> CameBack {
    CameBack {
        text: d.text.clone(),
        files: d.files.clone(),
        id: d.client_id.clone(),
    }
}

/// Words a send didn't take, back in the box `from` they were written in, as the `message` they were
/// where it was tried.
fn give_back(from: BoxId, words: &str, message: Option<CameBack>) {
    change_box(from, |b| b.give_back(from, words, message));
}

/// Words put in Coach's box before it opens (`setupDraft = …; coachOpen = true`): the brief's
/// next move, or a mission's name from its log.
pub fn set_draft(words: &str) {
    BROUGHT.with(|b| *b.borrow_mut() = Some(words.to_string()));
}

/// In how many of Coach's chats a message waits for the internet, the one on screen too: each draw keeps its rows here.
pub fn waiting() -> usize {
    BOXES.with(|b| b.borrow().waiting_away(None).len())
}

/// Signed out: nothing written for the last account stays.
pub fn forget() {
    BOXES.with(|b| b.borrow_mut().forget());
    TRAYS.with(|t| t.borrow_mut().clear());
    crate::attach::forget_waiting();
    AWAY.with(|a| a.borrow_mut().take());
    BROUGHT.with(|b| b.borrow_mut().take());
}

/// A read or a send that didn't go: tafs cloud ended the session, or why, in words.
enum Fail {
    SignedOut,
    Why(String),
}

/// The page and what it holds while it's open.
struct Page {
    /// How much of the answer streaming now shows (`SteadyMarkdown`).
    live_shown: crate::chat::Shown,
    /// When the page opened: Coach's answers after it, with no stream, are revealed as they come.
    opened_at: chrono::DateTime<chrono::Utc>,
    /// Whether the last send streamed (`setupStreamWorks`): false once a stream couldn't open.
    stream_works: Cell<bool>,
    /// How far each answer being revealed shows, by its id (`revealed` once whole).
    reveals: RefCell<HashMap<String, crate::chat::Shown>>,
    w: Rc<WordBook>,
    source: CoachSource,
    /// The account's tafs a result can open, as Home was last read (`home_read`).
    listed: RefCell<Rc<Vec<Listed>>>,
    /// The Cards signed on the phone that tafs cloud was told of from here (`tell_signed`), each once.
    told: RefCell<std::collections::HashSet<String>>,
    /// How often the approval that waits was read with no mark of what it signs (`read_marks_again`).
    mark_reads: Cell<u32>,
    /// The chat is being read again while a card waits (`read_while_it_waits`).
    waits_read: Cell<bool>,
    /// The next of those reads and when it comes: a press in the chat has it soon again (`here_again`).
    next_read: RefCell<Option<(glib::SourceId, std::time::Instant)>>,
    /// Since when each request that isn't read stands on this page, and in which of its conversations (`unread_since`).
    unread: RefCell<std::collections::HashMap<String, (u64, std::time::Instant)>>,
    open: Rc<dyn Fn(Selection)>,
    conv: RefCell<Conversation>,
    /// This computer's id in KIFF, once read, for the proof.
    device: RefCell<Option<String>>,
    /// What's picked on each questions card, by its ref (`QuestionSelection`, the card's state).
    selections: RefCell<HashMap<String, QuestionSelection>>,
    /// Questions cards put away to talk them through (Chat about this), by ref.
    chatting: RefCell<HashSet<String>>,
    /// The own-answer field that had the keyboard, by card ref and question, so a redraw keeps it.
    typing: RefCell<Option<(String, String)>>,
    /// What's drawn now, so a read that changed nothing draws nothing.
    drawn: RefCell<Option<Drawn>>,
    reading: Cell<bool>,
    /// Read, and the account has no Coach yet: starting it is signed, on the phone.
    /// This page's own box, whichever page is on screen.
    at: Cell<BoxId>,
    /// The box is being drawn from what's kept: nothing is typed.
    showing: Cell<bool>,
    no_coach: Cell<bool>,
    /// With no Coach yet, tafs cloud's talks-first start, for a session that may send it
    /// (`talks_first::may_talk_first`): the box shows at once, and Send starts Coach.
    talks_first: RefCell<Option<tafs_core::talks_first::Start>>,
    /// Coach is being started from Send: nothing more is sent meanwhile.
    starting: Cell<bool>,
    polls: RefCell<Polls>,
    /// The thread goes to its latest at the next draw.
    follow: Cell<bool>,
    root: gtk::Box,
    tools: gtk::Box,
    column: gtk::Box,
    plan_slot: gtk::Box,
    scroller: gtk::ScrolledWindow,
    /// ↓ and the Needs you bar over the conversation.
    jump: Rc<crate::chat::Jump>,
    error: gtk::Label,
    composer: Composer,
    /// The window is wide enough for the panel beside the conversation.
    wide: Cell<bool>,
    /// Coach's tools as tafs cloud last read them (`coachTools`), and their row above the
    /// conversation (`CoachToolsRow`).
    coach_tools: RefCell<Option<CoachTools>>,
    /// Delete's words, tafs cloud's, from the last chats list read (`delete`): none, no Delete.
    delete_words: RefCell<Option<coach_send::DeleteWords>>,
    tools_row: gtk::Button,
    /// `coach.improve_no_files`, under the tray while Coach improves a taf and files wait.
    files_wait: gtk::Label,
    /// The files picked for the next message (`setupFiles`).
    attach: Rc<crate::attach::Attach>,
    /// "Taking shape" beside the conversation, and what it holds.
    side: gtk::Box,
    shape: gtk::Box,
    shape_drawn: RefCell<Option<tafs_core::setup_shape::ShapeLines>>,
    /// planque's grants, for the tools "Taking shape" connects and what each approval asks: read once
    /// Coach's conversation is there, and again for a grant Coach asks for after that.
    grants: RefCell<Vec<tafs_core::connections::Grant>>,
    grant_reads: RefCell<tafs_core::grant_reads::GrantReads>,
}

/// What a draw shows, to compare with the last.
#[derive(PartialEq)]
struct Drawn {
    lines: Result<CoachLines, String>,
    unsent: Vec<UnsentLines>,
    ended: Option<tafs_core::coach_lines::EndedLines>,
    answered: Vec<String>,
    notes: Vec<(String, String)>,
    chatting: Vec<String>,
    selections: Vec<(String, QuestionSelection)>,
    /// An empty chat's own: whether the person has one taf at most, and the recipes it lists.
    empty: Option<(bool, Option<Rc<tafs_core::recipes::Recipes>>)>,
}

/// The page, and what it reads.
pub fn page(
    w: Rc<WordBook>,
    source: CoachSource,
    listed: Rc<Vec<Listed>>,
    open: Rc<dyn Fn(Selection)>,
    chrome: Option<crate::coach_mode::Chrome>,
) -> gtk::Widget {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.add_css_class("tafs-coach-wash");
    root.set_vexpand(true);
    // The inline title, as the iPad's navigation bar has it.
    let title = text(
        &w.line("coach.title").unwrap_or_default(),
        17,
        600,
        &["tafs-ink"],
    );
    title.set_xalign(0.5);
    title.set_margin_top(14);
    title.set_margin_bottom(12);
    let bar = gtk::CenterBox::new();
    bar.add_css_class("tafs-coach-title");
    bar.set_center_widget(Some(&title));
    // New conversation, and the menu with Previous conversations, at its trailing edge.
    let tools = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    tools.set_margin_end(10);
    tools.set_valign(gtk::Align::Center);
    let new_chat = gtk::Button::new();
    new_chat.add_css_class("tafs-bar-icon");
    new_chat.add_css_class("tafs-coach-tint");
    new_chat.set_child(Some(&symbol("tafs-compose-symbolic", 18)));
    new_chat.set_tooltip_text(w.line("coach.new_conversation").ok().as_deref());
    new_chat.update_property(&[gtk::accessible::Property::Label(
        &w.line("coach.new_conversation").unwrap_or_default(),
    )]);
    new_chat.set_widget_name("coach.new");
    tools.append(&new_chat);
    let menu = gtk::MenuButton::new();
    menu.add_css_class("tafs-bar-icon");
    menu.add_css_class("tafs-coach-tint");
    // The iPad's ⋯, across.
    menu.set_icon_name("view-more-horizontal-symbolic");
    menu.update_property(&[gtk::accessible::Property::Label(
        &w.line("coach.conversations").unwrap_or_default(),
    )]);
    let previous = gtk::Button::with_label(&w.line("coach.chats.previous").unwrap_or_default());
    previous.add_css_class("flat");
    let popover = gtk::Popover::new();
    popover.set_child(Some(&previous));
    menu.set_popover(Some(&popover));
    tools.append(&menu);
    tools.set_visible(false);
    bar.set_end_widget(Some(&tools));
    // In Coach mode's panel: Back, and ⤢ at the leading edge (`CoachView`).
    if let Some(chrome) = &chrome {
        bar.set_start_widget(Some(&crate::coach_mode::chrome_buttons(&w, chrome)));
    }
    root.append(&bar);
    // A wide window (`shaping`): the conversation, and beside it what it has made so far.
    let chat = gtk::Box::new(gtk::Orientation::Vertical, 0);
    chat.set_hexpand(true);
    // Coach's tools still to give: one line, which opens the step.
    let tools_row = gtk::Button::new();
    tools_row.add_css_class("tafs-tools-row");
    tools_row.set_widget_name("coach-tools-row");
    tools_row.set_visible(false);
    chat.append(&tools_row);
    let plan_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    chat.append(&plan_slot);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    column.set_valign(gtk::Align::Start);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&column));
    scroller.add_css_class("tafs-coach-wash");
    let jump = crate::chat::Jump::new(&w, &scroller);
    chat.append(&jump.overlay);
    let error = text("", 13, 400, &["tafs-no"]);
    error.set_margin_start(16);
    error.set_margin_end(16);
    error.set_margin_bottom(4);
    error.set_visible(false);
    chat.append(&error);
    let composer = crate::chat::composer(crate::chat::Whose::Coach);
    composer.bar.set_visible(false);
    chat.append(&composer.bar);
    // Coach's files go to Coach's taf at tafs cloud, once it's read (`filesTarget`).
    let attach = crate::attach::Attach::new(w.clone(), None);
    attach.place(&composer);
    // While Coach improves a taf, the files in the tray wait for the next message.
    let files_wait = text(
        &w.line("coach.improve_no_files").unwrap_or_default(),
        13,
        400,
        &["tafs-dim"],
    );
    files_wait.set_widget_name("coach.improve-no-files");
    files_wait.set_margin_start(14);
    files_wait.set_margin_end(14);
    files_wait.set_margin_top(8);
    files_wait.set_visible(false);
    composer
        .bar
        .insert_child_after(&files_wait, Some(&attach.tray));
    let side = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    side.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    let shape = gtk::Box::new(gtk::Orientation::Vertical, 22);
    shape.set_margin_start(20);
    shape.set_margin_end(20);
    shape.set_margin_top(20);
    shape.set_margin_bottom(20);
    shape.set_valign(gtk::Align::Start);
    let shape_scroller = gtk::ScrolledWindow::new();
    shape_scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    shape_scroller.set_size_request(tafs_core::setup_shape::PANEL_WIDTH, -1);
    shape_scroller.set_child(Some(&shape));
    shape_scroller.add_css_class("tafs-coach-panel");
    shape_scroller.set_widget_name("coach.shape");
    shape_scroller.set_hexpand(false);
    side.append(&shape_scroller);
    side.set_hexpand(false);
    side.set_visible(false);
    let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body.set_vexpand(true);
    body.append(&chat);
    body.append(&side);
    root.append(&body);

    let page = Rc::new(Page {
        live_shown: crate::chat::Shown::default(),
        opened_at: chrono::Utc::now(),
        stream_works: Cell::new(true),
        reveals: RefCell::new(HashMap::new()),
        w,
        source,
        listed: RefCell::new(listed),
        told: RefCell::default(),
        mark_reads: Cell::new(0),
        waits_read: Cell::new(false),
        next_read: RefCell::default(),
        unread: RefCell::default(),
        open,
        conv: RefCell::new(Conversation::default()),
        device: RefCell::new(None),
        selections: RefCell::new(HashMap::new()),
        chatting: RefCell::new(HashSet::new()),
        typing: RefCell::new(None),
        drawn: RefCell::new(None),
        reading: Cell::new(false),
        no_coach: Cell::new(false),
        talks_first: RefCell::new(None),
        starting: Cell::new(false),
        at: Cell::default(),
        showing: Cell::new(false),
        polls: RefCell::new(coach_send::polls()),
        follow: Cell::new(true),
        root: root.clone(),
        tools,
        column,
        plan_slot,
        scroller,
        jump,
        error,
        composer,
        wide: Cell::new(false),
        coach_tools: RefCell::new(None),
        delete_words: RefCell::new(None),
        tools_row,
        attach,
        files_wait,
        side,
        shape,
        shape_drawn: RefCell::new(None),
        grants: RefCell::new(Vec::new()),
        grant_reads: RefCell::default(),
    });
    // Opened for a new taf, a job handed over or a setup to finish: that conversation.
    crate::coach_start::apply(&mut page.conv.borrow_mut());
    ON_SCREEN.with(|p| *p.borrow_mut() = Rc::downgrade(&page));
    page.open_box();
    wire_composer(&page);
    {
        let p = Rc::downgrade(&page);
        crate::internet::on_change(move || match p.upgrade() {
            Some(p) => {
                p.composer_state();
                p.read_what_wasnt();
                p.send_waiting();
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
    {
        let p = Rc::downgrade(&page);
        page.tools_row.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.open_tools();
            }
        });
    }
    // Before what's pressed takes it, and never in its place.
    {
        let p = Rc::downgrade(&page);
        let press = gtk::GestureClick::new();
        press.set_propagation_phase(gtk::PropagationPhase::Capture);
        press.connect_pressed(move |_, _, _, _| {
            if let Some(p) = p.upgrade() {
                p.here_again();
            }
        });
        page.root.add_controller(press);
    }
    // The page's width (`GeometryReader`): side by side from 780, else the conversation alone.
    // Only a change of side draws again. The callback holds the page while it's on screen, and
    // goes with it.
    {
        let p = page.clone();
        let id = page.root.add_tick_callback(move |widget, _| {
            let width = widget.width();
            if width > 0 {
                let wide = width >= tafs_core::setup_shape::SIDE_BY_SIDE;
                if p.wide.replace(wide) != wide {
                    *p.drawn.borrow_mut() = None;
                    p.draw();
                }
            }
            glib::ControlFlow::Continue
        });
        let id = RefCell::new(Some(id));
        page.root.connect_unmap(move |_| {
            if let Some(id) = id.borrow_mut().take() {
                id.remove();
            }
        });
    }
    {
        let p = Rc::downgrade(&page);
        new_chat.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.new_conversation();
            }
        });
        let p = Rc::downgrade(&page);
        previous.connect_clicked(move |_| {
            popover.popdown();
            if let Some(p) = p.upgrade() {
                p.previous();
            }
        });
    }

    match page.source.clone() {
        CoachSource::None => {}
        CoachSource::File {
            thread: path,
            chats,
            drafts,
            setup,
            stream,
        } => {
            if let Some(setup) = setup {
                *page.coach_tools.borrow_mut() = std::fs::read(&setup)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                    .and_then(|v| serde_json::to_vec(v.get("answer").unwrap_or(&v)).ok())
                    .and_then(|b| CoachTools::read(&b));
            }
            let read = std::fs::read(&path)
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                .and_then(|v| serde_json::to_vec(v.get("answer").unwrap_or(&v)).ok())
                .and_then(|b| SetupThread::read(&b));
            match read {
                Some(t) => {
                    {
                        let mut c = page.conv.borrow_mut();
                        c.setup = Some(String::new());
                        c.chat = t.session();
                        c.took(t, chrono::Utc::now());
                    }
                    if let Some(drafts) = drafts {
                        page.drafts_from(&drafts);
                    }
                    match stream {
                        Some(stream) if crate::chat::PIN_CHECK.with(|c| c.get()) => {
                            page.pin_check(&stream)
                        }
                        Some(stream) => page.stream_from(&stream),
                        None => {}
                    }
                    page.draw();
                    if OPEN_TOOLS.with(|t| t.replace(false)) {
                        let p = page.clone();
                        glib::idle_add_local_once(move || p.open_tools());
                    }
                    if let Some(chats) = chats {
                        let body = std::fs::read(&chats)
                            .ok()
                            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                            .and_then(|v| serde_json::to_vec(v.get("answer").unwrap_or(&v)).ok());
                        page.conv.borrow_mut().chats =
                            body.as_deref().and_then(coach::chats).unwrap_or_default();
                        *page.delete_words.borrow_mut() =
                            body.as_deref().and_then(coach_send::delete_words);
                        let p = page.clone();
                        glib::idle_add_local_once(move || p.previous());
                    }
                }
                // `GET /v1/setup` with no Coach yet: its start, and the talks-first box where tafs
                // cloud serves that start (a file sends nothing).
                None if std::fs::read(&path)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                    .and_then(|v| serde_json::to_vec(v.get("answer").unwrap_or(&v)).ok())
                    .is_some_and(|b| {
                        *page.talks_first.borrow_mut() = tafs_core::talks_first::Start::read(&b);
                        coach::setup_id(&b) == Ok(None)
                    }) =>
                {
                    page.no_coach.set(true);
                    page.draw();
                }
                None => {
                    eprintln!(
                        "{} isn't Coach's conversation as tafs cloud answers it",
                        path.display()
                    );
                    std::process::exit(2);
                }
            }
        }
        CoachSource::Cloud { .. } => {
            let p = page.clone();
            glib::spawn_future_local(async move {
                p.load_setup().await;
                p.follow_setup().await;
            });
        }
    }
    root.upcast()
}

fn wire_composer(page: &Rc<Page>) {
    let c = &page.composer;
    let buffer = c.view.buffer();
    {
        let p = Rc::downgrade(page);
        buffer.connect_changed(move |b| {
            let words = b.text(&b.start_iter(), &b.end_iter(), false).to_string();
            if let Some(p) = p.upgrade() {
                if !p.showing.get() {
                    BOXES.with(|x| x.borrow_mut().write(p.at.get(), &words));
                }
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
    // ⌘↩ sends and ⌘. stops, as on the iPad's keyboard: Ctrl here.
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
        if let CoachSource::Cloud { signed_out, .. } = &self.source {
            signed_out();
        }
    }

    /// Still on screen: the reads go on only while the page is in the window.
    fn open(&self) -> bool {
        self.root.root().is_some()
    }

    fn draft(&self) -> String {
        self.composer.draft()
    }

    fn set_draft(&self, words: &str) {
        self.composer.set_draft(words);
    }

    /// The conversation on screen changed by the person's choice: its own box and files, with the
    /// words an opener brought for it.
    fn open_box(self: &Rc<Self>) {
        let place = {
            let c = self.conv.borrow();
            match (&c.improving, &c.chat) {
                (Some(i), _) => Place::Improve(i.id.clone()),
                (None, _) if c.fresh => Place::New,
                (None, Some(session)) => Place::Chat(session.clone()),
                (None, None) => Place::Latest,
            }
        };
        let brought = BROUGHT.with(|b| b.borrow_mut().take());
        let at = BOXES.with(|b| {
            let mut b = b.borrow_mut();
            let at = b.open(place);
            if let Some(words) = brought {
                b.write(at, &words);
            }
            at
        });
        self.at.set(at);
        self.show_box();
        // What still waits in the chat that was on screen before goes from there.
        if crate::internet::here() {
            go_on_away();
        }
    }

    /// This page's box and files as they're kept.
    fn show_box(self: &Rc<Self>) {
        let at = self.at.get();
        let (words, unsent) = BOXES.with(|b| {
            let b = b.borrow();
            (b.words(at).to_string(), b.unsent(at).to_vec())
        });
        self.conv.borrow_mut().unsent_back(&unsent);
        if self.draft() != words {
            self.showing.set(true);
            self.set_draft(&words);
            self.showing.set(false);
        }
        // Its files are drawn by the page on screen alone.
        let on_screen = ON_SCREEN.with(|p| p.borrow().ptr_eq(&Rc::downgrade(self)));
        let tray = tray_of(at);
        if on_screen && !self.attach.shows(&tray) {
            self.attach.show(tray);
        }
    }

    /// This page still shows the conversation of `generation`: what decides what's drawn, never whether
    /// a message was taken.
    fn here(&self, generation: u64) -> bool {
        self.open() && self.conv.borrow().generation == generation
    }

    /// This page's conversation as tafs cloud knows it now: its session noted beside its own box.
    fn name_box(&self) {
        let session = self.conv.borrow().chat.clone();
        if let Some(session) = session {
            let at = self.at.get();
            change_box(at, |b| b.named(at, &session));
        }
    }

    /// `loadSetup`: Coach's taf, then its thread.
    async fn load_setup(self: &Rc<Self>) {
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        let words = (*self.w).clone();
        let read = gtk::gio::spawn_blocking(move || read_setup(&words, &kept, &languages))
            .await
            .unwrap_or_else(|_| Err(Fail::Why(String::new())));
        match read {
            Ok((Some(id), tools, _)) => {
                if let CoachSource::Cloud {
                    kept, languages, ..
                } = &self.source
                {
                    self.attach.set_target(Some(crate::attach::Target {
                        token: kept.token.clone(),
                        languages: languages.clone(),
                        taf: id.clone(),
                    }));
                }
                if let CoachSource::Cloud {
                    kept, languages, ..
                } = &self.source
                {
                    let away = Away {
                        w: self.w.clone(),
                        token: kept.token.clone(),
                        languages: languages.clone(),
                        setup: id.clone(),
                    };
                    let first = AWAY.with(|a| a.borrow_mut().replace(Rc::new(away)));
                    if first.is_none() {
                        crate::internet::on_change(|| {
                            go_on_away();
                            AWAY.with(|a| a.borrow().is_some())
                        });
                    }
                }
                self.conv.borrow_mut().setup = Some(id);
                *self.coach_tools.borrow_mut() = tools;
                self.load_thread().await;
            }
            // No Coach yet: its start, which is signed, on the phone; or, where tafs cloud serves
            // its talks-first start, the box at once (design/coach-talks-first-mockup, frame 2).
            Ok((None, _, start)) => {
                let may = match &self.source {
                    CoachSource::Cloud { kept, .. } => tafs_core::talks_first::may_talk_first(kept),
                    _ => false,
                };
                *self.talks_first.borrow_mut() = start.filter(|_| may);
                self.no_coach.set(true);
                *self.drawn.borrow_mut() = None;
                self.draw();
            }
            Err(Fail::SignedOut) => self.signed_out(),
            Err(Fail::Why(why)) => {
                self.conv.borrow_mut().error = Some(self.not_loaded(&why));
                self.draw();
            }
        }
    }

    /// The internet is back: what couldn't be read while it was gone is read by itself, and nobody has to open Coach again.
    fn read_what_wasnt(self: &Rc<Self>) {
        let unread = self.conv.borrow().error.is_some();
        if !(crate::internet::here() && unread) {
            return;
        }
        let p = self.clone();
        glib::spawn_future_local(async move {
            let unread = || match p.open() {
                true => p.conv.borrow().error.clone(),
                false => None,
            };
            let read = || async {
                let set_up = p.conv.borrow().setup.is_some();
                if set_up {
                    p.load_thread().await;
                } else {
                    p.load_setup().await;
                }
                p.send_waiting();
            };
            crate::internet::read_again(unread, read).await
        });
    }

    fn not_loaded(&self, why: &str) -> String {
        self.w
            .get("coach.conversation_not_loaded", &[("why", why)])
            .unwrap_or_else(|_| why.to_string())
    }

    /// `loadSetupThread`: Coach's newest chat when none is chosen, this device's proof, then the
    /// conversation with it. A new conversation has nothing to read until its first message, so it's
    /// drawn as it is: Coach opened on one (a new taf, a job, a taf improved) has its box at once.
    async fn load_thread(self: &Rc<Self>) {
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        if self.conv.borrow().fresh {
            return self.draw();
        }
        let (setup, chat, generation) = {
            let c = self.conv.borrow();
            let Some(setup) = c.setup.clone() else { return };
            (setup, c.chat.clone(), c.generation)
        };
        if self.reading.replace(true) {
            return;
        }
        let words = (*self.w).clone();
        let device = self.device.borrow().clone();
        // An approval's Card step is KIFF's draft confirm: offered while this session approves it
        // with the security key.
        let key_approves = crate::key_approval::can_approve(
            Some(&kept),
            &tafs_core::signed::Act::ConfirmDraft {
                draft: "-".into(),
                version: "-".into(),
                trial: false,
                kinds: None,
                coach: None,
            },
        );
        let read = gtk::gio::spawn_blocking(move || {
            read_thread(&words, &kept, &languages, &setup, chat, device)
        })
        .await
        .unwrap_or_else(|_| Err(Fail::Why(String::new())));
        self.reading.set(false);
        if !self.open() {
            return;
        }
        match read {
            Err(Fail::SignedOut) => return self.signed_out(),
            Ok(r) => {
                if r.device.is_some() {
                    *self.device.borrow_mut() = r.device;
                }
                let mut c = self.conv.borrow_mut();
                if c.generation != generation || c.fresh {
                    return;
                }
                c.key_approves = key_approves;
                if let Some(chats) = r.chats {
                    c.chats = chats;
                }
                if c.chat.is_none() {
                    c.chat = r.chat;
                }
                c.took(r.thread, chrono::Utc::now());
                drop(c);
                self.read_marks_again();
            }
            Err(Fail::Why(why)) => {
                let mut c = self.conv.borrow_mut();
                if c.generation != generation {
                    return;
                }
                c.error = Some(self.not_loaded(&why));
            }
        }
        self.draw();
        // What an approval needs to be shown: KIFF's draft, read again until it's confirmed.
        let wanted = self.conv.borrow().drafts_to_read();
        if !wanted.is_empty() {
            self.read_drafts(wanted).await;
            self.draw();
            self.tell_signed();
        }
        // What a re-ask of Setup's reads shows: Setup's read Card by kind, from KIFF's preview.
        self.read_setup_reads().await;
        // A card for a taf that this computer doesn't know yet has no name and no button: the list is read again for it, and the page
        // hears of it as of every read of Home (`home_read`).
        let unknown = {
            let listed = self.listed.borrow().clone();
            self.conv.borrow_mut().list_to_read(&listed)
        };
        if unknown {
            crate::shell::home_moved();
        }
        // What a dial card shows: its taf's dial, read again once the card's version is newer.
        let knobs = self.conv.borrow().knobs_to_read();
        if !knobs.is_empty() {
            self.read_knobs(knobs).await;
            self.draw();
        }
        // Whether the version that a card names waits still, or its person said no to it.
        let versions = {
            let listed = self.listed.borrow().clone();
            self.conv.borrow().versions_to_read(&listed)
        };
        if !versions.is_empty() {
            self.read_versions(versions).await;
            self.draw();
        }
    }

    /// The versions of each taf that a card names, as the session; what can't be read leaves what was read before.
    async fn read_versions(self: &Rc<Self>, ids: Vec<String>) {
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        for id in ids {
            let stood = self.conv.borrow().as_it_stands();
            let (token, languages, path) = (
                kept.token.clone(),
                languages.clone(),
                tafs_core::versions::versions_path(&id),
            );
            let read = gtk::gio::spawn_blocking(move || {
                crate::kiff::cloud(&token, &languages, &path)
                    .ok()
                    .filter(|a| (200..300).contains(&a.status))
                    .and_then(|a| tafs_core::versions::read_versions(&a.body))
            })
            .await
            .ok()
            .flatten();
            if !self.open() {
                return;
            }
            self.conv.borrow_mut().took_versions(&id, read, stood);
        }
    }

    /// `loadKnob` for each dial card's taf, as the session; one that can't be read says so, with Try again.
    async fn read_knobs(self: &Rc<Self>, ids: Vec<String>) {
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        for id in ids {
            let (token, languages, path) = (
                kept.token.clone(),
                languages.clone(),
                tafs_core::knob::path(&id, None),
            );
            let w = (*self.w).clone();
            let read = gtk::gio::spawn_blocking(move || {
                let plain = |status| tafs_core::signin::plain_words(&w, status).unwrap_or_default();
                match crate::kiff::cloud(&token, &languages, &path) {
                    Ok(a) if (200..300).contains(&a.status) => {
                        tafs_core::knob::read(&a.body).ok_or_else(|| plain(502))
                    }
                    Ok(a) => Err(plain(a.status)),
                    Err(_) => Err(plain(0)),
                }
            })
            .await
            .unwrap_or_else(|_| {
                Err(tafs_core::signin::plain_words(&self.w, 502).unwrap_or_default())
            });
            if !self.open() {
                return;
            }
            let mut c = self.conv.borrow_mut();
            match read {
                Ok(k) => c.took_knob(&id, k),
                Err(why) => c.knob_unread(&id, why),
            }
        }
    }

    /// A screenshot's stream, from its file: each line read as the stream's are, taken as
    /// `follow_stream` takes them, with no thread read between.
    fn stream_from(&self, path: &std::path::Path) {
        let Ok(lines) = std::fs::read_to_string(path) else {
            eprintln!("{} isn't a stream's events", path.display());
            std::process::exit(2);
        };
        let mut c = self.conv.borrow_mut();
        c.streaming(chrono::Utc::now());
        let (mut reader, mut f) = (
            tafs_core::stream::Reader::default(),
            coach_send::Following::default(),
        );
        for line in lines.lines() {
            if let Some(e) = reader.line(line) {
                let mut moved = false;
                if let Ok(coach_send::Then::Load(l)) =
                    c.stream_event(&self.w, &e, None, &mut f, &mut moved)
                {
                    c.after_load(l);
                }
            }
        }
    }

    /// `--pin-check`: a message sent to Coach here, its stream's events played as they come, and
    /// the run's end as tafs cloud's reload brings it, with the pin checked as the iPad's
    /// `ChatPinUITests`. Nothing is sent.
    fn pin_check(self: &Rc<Self>, path: &std::path::Path) {
        const WORDS: &str = "Which refunds went out this morning?";
        let events = crate::chat::events_from(path);
        let sent: Rc<RefCell<Option<Delivery>>> = Rc::default();
        let f: Rc<RefCell<coach_send::Following>> = Rc::default();
        let send = {
            let (p, sent) = (self.clone(), sent.clone());
            Box::new(move || {
                let now = chrono::Utc::now();
                let d = p.conv.borrow_mut().deliver(WORDS, now);
                p.jump.sent(WORDS);
                p.conv.borrow_mut().streaming(now);
                *sent.borrow_mut() = d;
                p.follow.set(true);
                p.draw();
            })
        };
        let event = {
            let (p, sent, f) = (self.clone(), sent.clone(), f.clone());
            Box::new(move |e: &tafs_core::stream::Event| {
                let local = sent.borrow().as_ref().map(|d| d.local.clone());
                let mut moved = false;
                let then = p.conv.borrow_mut().stream_event(
                    &p.w,
                    e,
                    local.as_deref(),
                    &mut f.borrow_mut(),
                    &mut moved,
                );
                if let Ok(coach_send::Then::Load(l)) = then {
                    p.conv.borrow_mut().after_load(l);
                }
                p.draw();
            })
        };
        let finish = {
            let (p, f) = (self.clone(), f.clone());
            Box::new(move || {
                let now = chrono::Utc::now();
                let mut c = p.conv.borrow_mut();
                c.stream_over(&f.borrow(), WORDS);
                let live = c.live.clone().unwrap_or_default();
                let session = live.session.clone().unwrap_or_else(|| "live".into());
                // tafs cloud's copy of the message, in its chat (another id than the one shown
                // while it worked), and Coach's answer recorded.
                for m in c.thread.messages.iter_mut() {
                    if m.session == tafs_core::coach::PENDING {
                        m.session = session.clone();
                    }
                }
                let mut answer = c
                    .thread
                    .messages
                    .last()
                    .cloned()
                    .unwrap_or_else(|| unreachable!("the message just sent"));
                answer.from = tafs_core::coach::From::Taf;
                answer.text = live.text.clone();
                answer.session = session;
                answer.at = now;
                answer.server_id = Some("pin-check-answer".into());
                answer.attachments = vec![];
                c.thread.messages.push(answer);
                c.awaiting = None;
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

    /// A screenshot's drafts, from its file: each KIFF's answer, as a read would take it.
    fn drafts_from(&self, path: &std::path::Path) {
        let Some(map) = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v.as_object().cloned())
        else {
            eprintln!("{} isn't KIFF's drafts by id", path.display());
            std::process::exit(2);
        };
        for (id, a) in map {
            let answer = Answer {
                status: a.get("status").and_then(|s| s.as_u64()).unwrap_or(200) as u16,
                body: serde_json::to_vec(a.get("answer").unwrap_or(&a)).unwrap_or_default(),
            };
            let read = if (200..300).contains(&answer.status) {
                tafs_core::drafts::AgentDraft::read(&answer.body)
                    .ok_or_else(|| tafs_core::signin::plain_words(&self.w, 200).unwrap_or_default())
            } else {
                Err(refusal(&self.w, &answer))
            };
            self.conv.borrow_mut().took_draft(&id, read);
        }
    }

    /// `readCardDraft`, for each: KIFF's draft as the session, or KIFF's reason kept for the card.
    /// A screenshot's drafts come from its file, and nothing is read.
    async fn read_drafts(self: &Rc<Self>, ids: Vec<String>) {
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        for id in ids {
            let words = (*self.w).clone();
            let (token, languages) = (kept.token.clone(), languages.clone());
            let read_id = id.clone();
            let key = self.conv.borrow().key_approves;
            let read = gtk::gio::spawn_blocking(move || {
                let call = if key {
                    tafs_core::drafts::draft_read_with_coach(&read_id)
                } else {
                    tafs_core::drafts::draft_read(&read_id)
                };
                let call = call.ok_or(Fail::Why(String::new()))?;
                read_draft_at(&words, &token, &languages, &call)
            })
            .await
            .unwrap_or_else(|_| Err(Fail::Why(String::new())));
            if !self.open() {
                return;
            }
            match read {
                Ok(d) => self.conv.borrow_mut().took_draft(&id, Ok(d)),
                Err(Fail::SignedOut) => return self.signed_out(),
                Err(Fail::Why(why)) => self.conv.borrow_mut().took_draft(&id, Err(why)),
            }
        }
    }

    /// KIFF's preview of Setup's read Card for each re-ask an approval card waits on
    /// (`drafts::setup_reads_preview`), unsigned, as the session: its kinds are drawn on the card,
    /// with "It only reads" pointed to the phone. One that isn't read draws no kinds: KIFF's
    /// reason, or the app's plain words, is said on the card with Try again, as a draft read's.
    async fn read_setup_reads(self: &Rc<Self>) {
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        let wanted = self.conv.borrow().setup_reads_to_read();
        if wanted.is_empty() {
            return;
        }
        let generation = self.conv.borrow().generation;
        for (grant, ask) in wanted {
            let Some(call) = tafs_core::drafts::setup_reads_preview(&grant, &ask.tools) else {
                continue;
            };
            let (token, languages) = (kept.token.clone(), languages.clone());
            let read = gtk::gio::spawn_blocking(move || {
                crate::kiff::kiff_get(&token, &languages, call.path())
            })
            .await;
            if !self.open() || self.conv.borrow().generation != generation {
                return;
            }
            let why = match read {
                Ok(Ok(a)) if a.status == 401 => return self.signed_out(),
                Ok(Ok(a)) if (200..300).contains(&a.status) => {
                    match tafs_core::drafts::setup_reads_card(&a.body, &grant) {
                        Some(card) => {
                            self.conv
                                .borrow_mut()
                                .took_setup_reads(&grant, &ask.digest, card);
                            continue;
                        }
                        None => tafs_core::signin::plain_words(&self.w, 200).unwrap_or_default(),
                    }
                }
                Ok(Ok(a)) => refusal(&self.w, &a),
                Ok(Err(e)) => e.words(&self.w).unwrap_or_default(),
                Err(_) => String::new(),
            };
            self.conv
                .borrow_mut()
                .setup_reads_not_read(&grant, &ask.digest, why);
        }
        self.draw();
    }

    /// The person says a tool KIFF doesn't know only reads, or takes it back (`pickKind`): KIFF's
    /// draft is then read with the picks written in (`readKindPreview`), and the Card is drawn
    /// from it. Until it's read, the Card step's confirm reads the Card again instead.
    fn say_reads(self: &Rc<Self>, draft: &str, action: &str) {
        let Some(d) = self.conv.borrow().drafts.get(draft).cloned() else {
            return;
        };
        if !self.conv.borrow_mut().say_reads(&d, action) {
            return;
        }
        self.draw();
        let key = tafs_core::tool_kinds::pick_key(&d);
        let Some(picks) = self.conv.borrow().kind_picks.get(&key).cloned() else {
            return;
        };
        let seq = self.conv.borrow().kind_pick_seq;
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        let p = self.clone();
        glib::spawn_future_local(async move {
            let words = (*p.w).clone();
            let (token, read_for, id) = (kept.token.clone(), picks.clone(), d.id.clone());
            let read = gtk::gio::spawn_blocking(move || {
                read_picked_draft(&words, &token, &languages, &id, &read_for)
            })
            .await
            .unwrap_or_else(|_| Err(Fail::Why(String::new())));
            if !p.open() {
                return;
            }
            // Refused: the picks go, with KIFF's reason (or the app's plain words), as on the iPhone and the Mac.
            let read = match read {
                Err(Fail::SignedOut) => return p.signed_out(),
                Ok(d) => Ok(d),
                Err(Fail::Why(why)) if !why.trim().is_empty() => Err(why),
                Err(Fail::Why(_)) => {
                    Err(tafs_core::signin::plain_words(&p.w, 200).unwrap_or_default())
                }
            };
            let changed = p.w.line("version.out_of_date_card").unwrap_or_default();
            p.conv
                .borrow_mut()
                .took_preview(&key, picks, seq, read, &changed);
            p.draw();
        });
    }

    /// `followSetup`: while the page is open and nothing streams, the thread read again as
    /// `follow` says: 3 s after the owner wrote, then further apart while nothing changes (6, 10,
    /// 15, 30 s, each ±20%; never every second), for five minutes, begun again at a card that comes or is answered and at
    /// Coach's own work (`moved_by`), and for half an hour while a card waits. Nothing is read while the
    /// window isn't seen, and it's read at once when it is again. The timer is local; a read
    /// never overlaps another; leaving the page ends it.
    async fn follow_setup(self: &Rc<Self>) {
        let mut hidden = false;
        loop {
            glib::timeout_future(tafs_core::follow::TICK).await;
            if !self.open() {
                return;
            }
            if !crate::chat::seen(self.root.upcast_ref()) {
                hidden = true;
                continue;
            }
            if std::mem::take(&mut hidden) {
                self.polls.borrow_mut().seen_again();
            }
            // A stream shows Coach's words as it writes them, and reads the thread at its end.
            if self.reading.get() || self.conv.borrow().live.is_some() {
                continue;
            }
            let (moved, lasts) = {
                let c = self.conv.borrow();
                (c.moved_by(), c.followed_for())
            };
            let due = {
                let mut polls = self.polls.borrow_mut();
                polls.lasts(lasts);
                polls.tick(tafs_core::follow::TICK, moved, glib::random_double())
            };
            if due {
                let before = self.conv.borrow().thread.clone();
                self.load_thread().await;
                let thread = self.conv.borrow().thread.clone();
                // It moved with nothing sent from here: an approval given on the phone, a taf made.
                if thread != before {
                    crate::shell::home_moved();
                }
                self.polls.borrow_mut().read(&thread, glib::random_double());
            }
        }
    }

    /// A send to tafs cloud as the session, off the main thread. A screenshot's sends nothing.
    async fn post(&self, path: String, body: Vec<u8>) -> Option<Sent> {
        let CoachSource::Cloud {
            kept, languages, ..
        } = &self.source
        else {
            return None;
        };
        Some(crate::chat::post(&self.w, &kept.token, languages, path, body).await)
    }

    /// A delete at tafs cloud as the session, off the main thread. None for a screenshot.
    async fn delete(&self, path: String) -> Option<Sent> {
        let CoachSource::Cloud {
            kept, languages, ..
        } = &self.source
        else {
            return None;
        };
        Some(crate::chat::delete(&self.w, &kept.token, languages, path).await)
    }

    /// A chats list read, its Delete words kept as it's taken: the chats, or none.
    async fn read_chats(&self, path: String) -> Option<Vec<coach::Chat>> {
        let body = self.get(path).await?;
        let chats = coach::chats(&body)?;
        *self.delete_words.borrow_mut() = coach_send::delete_words(&body);
        Some(chats)
    }

    /// Delete on a chat's row, in tafs cloud's words, when the last list read sent them; `gone`
    /// runs once it's deleted, before the list is filled again.
    fn delete_button(
        self: &Rc<Self>,
        dialog: &adw::Dialog,
        session: &str,
        note: Rc<RefCell<Option<String>>>,
        fill: Option<Fill>,
        gone: Rc<dyn Fn(&str)>,
    ) -> Option<gtk::Button> {
        let words = self.delete_words.borrow().clone()?;
        let b = gtk::Button::with_label(&words.confirm_button);
        b.add_css_class("tafs-unsent-act");
        b.set_valign(gtk::Align::Center);
        b.set_tooltip_text(Some(&words.item));
        b.update_property(&[gtk::accessible::Property::Label(&words.item)]);
        b.set_widget_name("coach-chat-delete");
        let (p, dialog, session) = (Rc::downgrade(self), dialog.downgrade(), session.to_string());
        b.connect_clicked(move |_| {
            let (Some(p), Some(dialog)) = (p.upgrade(), dialog.upgrade()) else {
                return;
            };
            p.ask_delete(
                &dialog,
                &session,
                words.clone(),
                note.clone(),
                fill.clone(),
                gone.clone(),
            );
        });
        Some(b)
    }

    /// Delete's question, in tafs cloud's words, then the delete (`deleteSetupChat`): gone, it
    /// leaves the lists, the one shown gives way to a new conversation, and the files opened from
    /// a chat go from this computer, as on Windows and the iPhone; not deleted, why is said in the
    /// list: the 409's own words, else tafs cloud's line from the list.
    fn ask_delete(
        self: &Rc<Self>,
        dialog: &adw::Dialog,
        session: &str,
        words: coach_send::DeleteWords,
        note: Rc<RefCell<Option<String>>>,
        fill: Option<Fill>,
        gone: Rc<dyn Fn(&str)>,
    ) {
        let ask = adw::AlertDialog::new(Some(&words.confirm_title), Some(&words.confirm_body));
        ask.add_response("cancel", &self.w.line("common.cancel").unwrap_or_default());
        ask.add_response("delete", &words.confirm_button);
        ask.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        ask.set_default_response(Some("cancel"));
        ask.set_close_response("cancel");
        let (p, session) = (self.clone(), session.to_string());
        ask.connect_response(None, move |_, response| {
            if response != "delete" {
                return;
            }
            let (p, session, words, note, fill, gone) = (
                p.clone(),
                session.clone(),
                words.clone(),
                note.clone(),
                fill.clone(),
                gone.clone(),
            );
            glib::spawn_future_local(async move {
                *note.borrow_mut() = None;
                let Some(setup) = p.conv.borrow().setup.clone() else {
                    return;
                };
                let (status, body) = match p.delete(coach_send::delete_path(&setup, &session)).await
                {
                    None => return,
                    Some(Ok(a)) if a.status == 401 => return p.signed_out(),
                    Some(Ok(a)) => (Some(a.status), a.body),
                    Some(Err(_)) => (None, Vec::new()),
                };
                match coach_send::delete_outcome(status, &body, &words) {
                    coach_send::Deleted::Gone => {
                        crate::attach::clear_opened();
                        gone(&session);
                        drop_box(&session);
                        if p.conv.borrow_mut().deleted(&session) {
                            p.redraw_from_nothing();
                        }
                    }
                    coach_send::Deleted::Stays(why) => *note.borrow_mut() = Some(why),
                }
                if let Some(f) = fill {
                    refill(&f);
                }
            });
        });
        ask.present(Some(dialog));
    }

    /// Coach's answer's menu (`reportable(_:in: nil)`): Report this answer, by Coach's taf.
    fn reportable(self: &Rc<Self>, on: &gtk::Box, r: &tafs_core::report::Reported) {
        let to = match &self.source {
            CoachSource::Cloud {
                kept,
                languages,
                signed_out,
            } => crate::report_sheet::ReportTo::Cloud {
                token: kept.token.clone(),
                languages: languages.clone(),
                signed_out: signed_out.clone(),
            },
            _ => crate::report_sheet::ReportTo::Nowhere,
        };
        let Some(taf) = self.conv.borrow().setup.clone() else {
            return;
        };
        let (w, r, at) = (self.w.clone(), r.clone(), on.clone());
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

    /// The AI-data consent's screen, for a turn tafs cloud refused for want of it.
    fn consent(&self, refusal: &[u8]) {
        let (
            CoachSource::Cloud {
                kept, languages, ..
            },
            Some(window),
        ) = (&self.source, self.root.root())
        else {
            return;
        };
        crate::ai_consent::required(
            self.w.clone(),
            crate::ai_consent::Source::Cloud {
                token: kept.token.clone(),
                languages: languages.clone(),
            },
            refusal,
            window.upcast(),
        );
    }

    /// One of an improvement's first messages (`improveExamples`): sent as it is, the box left as
    /// it was (`submitSetup(example)`).
    /// The box shows with no Coach yet: tafs cloud served its talks-first start, to a session that
    /// may send it.
    fn talks_first_box(&self) -> bool {
        self.no_coach.get()
            && self.conv.borrow().setup.is_none()
            && self.talks_first.borrow().is_some()
    }

    /// Send in the talks-first box: Coach started with nothing asked, then the
    /// words sent to it. If Coach doesn't start, the words go back in the box with why; if tafs
    /// cloud's start changed meanwhile, nothing was signed, and Coach is read and drawn again
    /// (`talks_first::start`).
    fn start_talking(self: &Rc<Self>) {
        let words = self.draft();
        if words.trim().is_empty() || self.starting.get() {
            return;
        }
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        self.starting.set(true);
        let from = self.at.get();
        self.set_draft("");
        self.conv.borrow_mut().error = None;
        self.composer_state();
        let w = (*self.w).clone();
        // A panic in the blocking call is told as ours, never as an empty reason.
        let lost = w
            .get(
                "coach.couldnt_start",
                &[("why", &w.line("error.ours").unwrap_or_default())],
            )
            .unwrap_or_default();
        let p = self.clone();
        glib::spawn_future_local(async move {
            let talked = gtk::gio::spawn_blocking(move || {
                let mut calls = TalkCalls {
                    w: &w,
                    token: &kept.token,
                    languages: &languages,
                };
                tafs_core::talks_first::start(&w, &kept, &mut calls)
            })
            .await
            .unwrap_or(Talked::Failed(lost));
            p.starting.set(false);
            let put_back = || give_back(from, &words, None);
            match talked {
                Talked::Started => {
                    // Coach read as any Coach is, then the words go to it as a first message.
                    p.talks_first.borrow_mut().take();
                    p.no_coach.set(false);
                    p.load_setup().await;
                    // Another conversation opened while Coach started: it isn't that one's message.
                    if p.conv.borrow().setup.is_some() && p.open() && same_box(from, p.at.get()) {
                        p.send_now(&words);
                    } else {
                        put_back();
                    }
                }
                Talked::Changed => {
                    put_back();
                    p.talks_first.borrow_mut().take();
                    p.load_setup().await;
                    p.conv.borrow_mut().error = p.w.line("version.out_of_date_card").ok();
                    p.draw();
                }
                Talked::SignedOut => p.signed_out(),
                Talked::Failed(why) => {
                    put_back();
                    p.conv.borrow_mut().error = Some(why);
                    p.draw();
                }
            }
        });
    }

    /// Words sent with no box of their own (a first message once Coach started, an example): those that can't go now
    /// are put in the box, never dropped.
    fn send_now(self: &Rc<Self>, words: &str) {
        if matches!(self.source, CoachSource::File { .. }) {
            return;
        }
        if self.conv.borrow().sending {
            return give_back(self.at.get(), words, None);
        }
        let submit = self.conv.borrow_mut().submit(words, chrono::Utc::now());
        if let Submit::Send(d) = submit {
            self.jump.sent(&d.text);
            self.follow.set(true);
            self.draw();
            let (p, from) = (self.clone(), self.at.get());
            let (words, message) = (words.to_string(), came_back(&d));
            glib::spawn_future_local(async move {
                if !p.deliver(d, from).await {
                    give_back(from, &words, Some(message));
                }
            });
        } else {
            give_back(self.at.get(), words, None);
        }
    }

    /// Words and files that came back, untouched since, go under the id they had: tafs cloud may have
    /// them already, and acts on them once.
    fn as_it_came_back(&self, from: BoxId, words: &str, files: &[tafs_core::coach::Attachment]) {
        let id = BOXES.with(|b| b.borrow().again(from, words, files));
        self.conv.borrow_mut().same_message(id);
    }

    /// Send (`send`, `submitSetup`): the words leave the box; a message goes now, or, while Coach
    /// works, to its run. Words that weren't taken go back in the box.
    fn send(self: &Rc<Self>) {
        if matches!(self.source, CoachSource::File { .. }) {
            return;
        }
        let words = self.draft();
        // Too long for tafs cloud: it stays in the box, with why above it, a first message too.
        if tafs_core::coach_send::too_long(&words) {
            self.conv.borrow_mut().error = self
                .w
                .count(
                    "chat.too_long",
                    tafs_core::coach_send::CHAT_LIMIT as i64,
                    &[],
                )
                .ok();
            self.draw();
            return;
        }
        if self.talks_first_box() {
            self.start_talking();
            return;
        }
        if self.waits() {
            if (!self.attach.held().is_empty() || !words.trim().is_empty())
                && self.attach.can_wait()
            {
                let files = self.attach.take_all();
                let now = chrono::Utc::now();
                let id = {
                    let mut c = self.conv.borrow_mut();
                    let row = c.wait(&words, files.clone(), now);
                    c.unsent
                        .iter()
                        .find(|u| u.id == row)
                        .and_then(|u| u.client_id.clone())
                };
                if let Some(id) = id {
                    self.attach.wait_with(&id, files);
                }
                self.set_draft("");
                self.follow.set(true);
                self.draw();
            }
            return;
        }
        // Where the words and files are from: back there if the message doesn't go.
        let (from, held) = (self.at.get(), self.attach.held());
        // A message with files goes as a message of its own (`deliverSetup(text, files:)`);
        // while Coach improves a taf, they wait for the next message.
        let improving = self.conv.borrow().improving.is_some();
        let taken = if improving {
            Vec::new()
        } else {
            self.attach.take()
        };
        if !taken.is_empty() {
            let refs: Vec<_> = taken
                .iter()
                .filter_map(|f| f.attachment().cloned())
                .collect();
            self.as_it_came_back(from, &words, &refs);
            let delivery = self
                .conv
                .borrow_mut()
                .deliver_with(&words, refs, chrono::Utc::now());
            self.conv.borrow_mut().same_message(None);
            let Some(d) = delivery else {
                self.attach.put_back(taken);
                return;
            };
            self.jump.sent(&d.text);
            self.set_draft("");
            self.follow.set(true);
            self.draw();
            let p = self.clone();
            let message = came_back(&d);
            glib::spawn_future_local(async move {
                if !p.deliver(d, from).await {
                    give_back(from, &words, Some(message));
                    held.put_back(taken);
                }
            });
            return;
        }
        self.as_it_came_back(from, &words, &[]);
        let submit = self.conv.borrow_mut().submit(&words, chrono::Utc::now());
        self.conv.borrow_mut().same_message(None);
        match submit {
            Submit::Stay => {}
            Submit::Send(d) => {
                self.jump.sent(&d.text);
                self.set_draft("");
                self.follow.set(true);
                self.draw();
                let (p, message) = (self.clone(), came_back(&d));
                glib::spawn_future_local(async move {
                    if !p.deliver(d, from).await {
                        give_back(from, &words, Some(message));
                    }
                });
            }
            Submit::Steer {
                run,
                text,
                client_id,
            } => {
                self.jump.sent(&text);
                self.set_draft("");
                let p = self.clone();
                glib::spawn_future_local(async move {
                    if !p.steer(&run, &text, &client_id).await {
                        let message = CameBack {
                            text,
                            files: Vec::new(),
                            id: client_id,
                        };
                        give_back(from, &words, Some(message));
                    }
                });
            }
        }
    }

    /// Whether what's written now waits for the internet. An improvement's first message doesn't: it has no id of its own.
    fn waits(&self) -> bool {
        let c = self.conv.borrow();
        matches!(self.source, CoachSource::Cloud { .. })
            && c.setup.is_some()
            && c.improving.is_none()
            && tafs_core::waiting::waits(crate::internet::here(), &c.unsent)
    }

    /// The files of what waits, as they are now; each change of them draws the chat again.
    fn look_at_waiting(self: &Rc<Self>) {
        let mut c = self.conv.borrow_mut();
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

    /// What waited goes, once the internet is back and Coach is free. Looked at each time the chat is drawn.
    fn send_waiting(self: &Rc<Self>) {
        if !matches!(self.source, CoachSource::Cloud { .. }) {
            return;
        }
        self.look_at_waiting();
        let next = self.conv.borrow_mut().next_waiting(crate::internet::here());
        let Some(message) = next else { return };
        let gone = message.client_id.as_deref().map(crate::attach::waited);
        let files = message.attachments().unwrap_or_default();
        let from = self.at.get();
        let submit = if files.is_empty() {
            self.conv
                .borrow_mut()
                .submit(&message.text, chrono::Utc::now())
        } else {
            self.conv
                .borrow_mut()
                .deliver_with(&message.text, files, chrono::Utc::now())
                .map_or(Submit::Stay, Submit::Send)
        };
        self.conv.borrow_mut().same_message(None);
        self.follow.set(true);
        self.draw();
        let p = self.clone();
        glib::spawn_future_local(async move {
            let (taken, tried) = match submit {
                Submit::Send(d) => {
                    let tried = came_back(&d);
                    (p.deliver(d, from).await, Some(tried))
                }
                _ => (false, None),
            };
            // Not taken: its words are its person's again, in the box, and nothing tries them by itself.
            if !taken {
                give_back(from, &message.text, tried);
                tray_of(from).put_back(gone.unwrap_or_default());
                if same_box(from, p.at.get()) {
                    p.show_box();
                }
            }
        });
    }

    /// `deliverSetupOnce`'s send, from box `from`: true once the message is taken (sent, or kept on
    /// screen as not sent). Whether its conversation is still on screen decides only what's drawn.
    async fn deliver(self: &Rc<Self>, d: Delivery, from: BoxId) -> bool {
        let Some(setup) = self.conv.borrow().setup.clone() else {
            return false;
        };
        // Where it goes is read from the conversation here: never from one opened since.
        if self.conv.borrow().generation != d.generation {
            return false;
        }
        // An improvement's first message goes through tafs cloud, which adds the taf's context
        // (`improve`), with no files; Coach is at work from the send.
        let improving = self.conv.borrow().improving.clone();
        if improving.is_some() && !d.files.is_empty() {
            self.conv.borrow_mut().not_tried(&d, None);
            self.draw();
            return false;
        }
        change_box(from, |b| b.sending(from));
        let (path, body) = match improving.as_ref().map(|i| &i.id) {
            Some(taf) => {
                self.conv.borrow_mut().awaiting = Some(chrono::Utc::now());
                self.draw();
                (
                    coach_send::improve_path(taf),
                    coach_send::improve_body(&d.text),
                )
            }
            None => (
                coach_send::messages_path(&setup),
                coach_send::message_body(&d.text, &d.target, &d.files, Some(&d.client_id)),
            ),
        };
        // Streamed, so Coach's words show as it writes them; sent plainly when the stream can't
        // open (`openStream`). A refusal (the flood guard, the consent) is read as the plain
        // send's would be.
        let answer = if improving.is_some() {
            self.post(path, body).await
        } else {
            match self.open_stream(&setup, body.clone()).await {
                Streamed::Opened(events) => {
                    self.stream_works.set(true);
                    // Taken. Followed even from another conversation, for the chat it went into.
                    if self.here(d.generation) {
                        self.conv.borrow_mut().streaming(chrono::Utc::now());
                        self.draw();
                    }
                    let p = self.clone();
                    let (text, local, generation) = (d.text.clone(), d.local.clone(), d.generation);
                    glib::spawn_future_local(async move {
                        p.follow_stream(events, text, generation, Some(local), from)
                            .await;
                    });
                    return true;
                }
                Streamed::Refused(a) => Some(Ok(a)),
                Streamed::Plain => {
                    // No stream: the answer, once read, is revealed as it arrives.
                    self.stream_works.set(false);
                    self.post(path, body).await
                }
            }
        };
        if improving.is_some()
            && !matches!(&answer, Some(Ok(a)) if (200..300).contains(&a.status))
            && self.conv.borrow().generation == d.generation
        {
            self.conv.borrow_mut().awaiting = None;
        }
        let went = match &answer {
            Some(Ok(a)) => coach_send::went(a.status, &a.body),
            _ => Went::NotTaken,
        };
        change_box(from, |b| match &went {
            Went::Taken(Some(session)) => b.named(from, session),
            _ => b.not_sent(from),
        });
        let Some(answer) = answer else {
            return false;
        };
        if !self.here(d.generation) {
            return went != Went::NotTaken;
        }
        let now = chrono::Utc::now();
        let taken = match answer {
            Ok(a) if a.status == 401 => {
                self.signed_out();
                return false;
            }
            Ok(a) if (200..300).contains(&a.status) => match coach_send::sent(&a.body) {
                Some(sent) if improving.is_some() => {
                    self.conv.borrow_mut().improved(&d, &sent, now);
                    self.draw();
                    self.load_thread().await;
                    return true;
                }
                Some(sent) => {
                    self.conv.borrow_mut().delivered(&d, &sent, now);
                    self.draw();
                    self.load_thread().await;
                    return true;
                }
                None => {
                    let why = tafs_core::signin::plain_words(&self.w, 200).unwrap_or_default();
                    self.conv
                        .borrow_mut()
                        .not_sent(&d, &why, None, Some(200), now);
                    true
                }
            },
            Ok(a) => {
                let r = Refusal::read(a.status, &a.body);
                if r.wants_consent() {
                    // Its screen says why; the words go back in the box, with no Not sent row.
                    self.conv.borrow_mut().not_tried(&d, None);
                    self.consent(&a.body);
                    false
                } else if let Some(words) = r.waits_for_credits(&self.w).ok().flatten() {
                    self.conv.borrow_mut().not_tried(&d, Some(words));
                    false
                } else {
                    let why = r.words(&self.w).unwrap_or_default();
                    self.conv.borrow_mut().not_sent(
                        &d,
                        &why,
                        r.halted.clone(),
                        Some(r.status),
                        now,
                    );
                    true
                }
            }
            Err(why) => {
                self.conv.borrow_mut().not_sent(&d, &why, None, None, now);
                if !crate::internet::here() && improving.is_none() {
                    self.conv.borrow_mut().cut_off();
                }
                true
            }
        };
        self.draw();
        taken
    }

    /// `openStream` for Coach's taf; plain where nothing is sent.
    async fn open_stream(&self, setup: &str, body: Vec<u8>) -> Streamed {
        match &self.source {
            CoachSource::Cloud {
                kept, languages, ..
            } => crate::chat::open_stream(&kept.token, languages, setup, body).await,
            _ => Streamed::Plain,
        }
    }

    /// `followSetupStream`: Coach's answer drawn as it streams. At each tool call or card the
    /// words written so far are the thread's, so it's read and the live words start again. A
    /// stream that drops leaves the thread to show the rest, as it does without one; a new or
    /// another conversation, or leaving the page, ends following it.
    async fn follow_stream(
        self: &Rc<Self>,
        events: async_channel::Receiver<tafs_core::stream::Event>,
        text: String,
        mut generation: u64,
        sent: Option<String>,
        from: BoxId,
    ) {
        let mut f = coach_send::Following::default();
        let here = |p: &Rc<Self>, generation: u64| p.conv.borrow().generation == generation;
        let mut named = false;
        while let Ok(e) = events.recv().await {
            // The chat it went into comes first, and is its box's, on screen or not.
            if let tafs_core::stream::Event::Session { session, .. } = &e {
                named = true;
                change_box(from, |b| b.named(from, session));
            }
            // Left before the chat has its name: followed until it comes, or the stream ends without
            // one, so what was typed after Send can always be opened again.
            if !named && !(self.open() && here(self, generation)) {
                continue;
            }
            if !self.open() {
                self.conv.borrow_mut().live_gone();
                return;
            }
            if !here(self, generation) {
                return;
            }
            let mut moved = false;
            let then = self.conv.borrow_mut().stream_event(
                &self.w,
                &e,
                sent.as_deref(),
                &mut f,
                &mut moved,
            );
            if moved {
                generation = self.conv.borrow().generation;
            }
            // Words come many a second: drawn once the ones already here are taken.
            if matches!(then, Ok(coach_send::Then::Draw)) && !events.is_empty() {
                continue;
            }
            self.draw();
            if let Ok(coach_send::Then::Load(loaded)) = then {
                self.read_thread_now().await;
                if !here(self, generation) {
                    return;
                }
                self.conv.borrow_mut().after_load(loaded);
                self.draw();
            }
        }
        if !named {
            change_box(from, |b| b.not_sent(from));
        }
        if !self.open() {
            self.conv.borrow_mut().live_gone();
            return;
        }
        if !here(self, generation) {
            return;
        }
        // The run is over: the recorded answer first, then the live one goes, with no gap. Home
        // is read again for the sidebar (`refresh`).
        self.conv.borrow_mut().stream_over(&f, &text);
        self.read_thread_now().await;
        crate::shell::home_moved();
        if !here(self, generation) {
            return;
        }
        self.conv.borrow_mut().live_gone();
        self.draw();
    }

    /// What this computer's phone said yes to on a card, while that's all that's known of it (`ask_phone::yes_on`).
    fn phones_yes(&self, id: &str) -> Option<tafs_core::coach_lines::GrantAsk> {
        let c = self.conv.borrow();
        let mut shown = c.thread.components.iter().rev();
        let card = shown.find(|s| s.component.id == id)?;
        // Once the chat has the answer, that one counts: the yes may not have gone through.
        if card.answer.is_some() {
            return None;
        }
        crate::ask_phone::yes_on(card.component.grant.as_deref()?)
    }

    /// The same for a Card, a whole job's one card among them (`ask_phone::yes_on_card`): its draft, and the version asked.
    fn cards_yes(&self, id: &str) -> Option<(String, String)> {
        let c = self.conv.borrow();
        let mut shown = c.thread.components.iter().rev();
        let card = shown.find(|s| s.component.id == id)?;
        if card.answer.is_some() {
            return None;
        }
        let draft = card.component.draft.clone()?;
        let version = crate::ask_phone::yes_on_card(&draft)?;
        Some((draft, version))
    }

    fn yes_stands(&self, id: &str) -> bool {
        self.phones_yes(id).is_some() || self.cards_yes(id).is_some()
    }

    /// The thread read now, after a read already going ends: what the stream recorded is in it.
    async fn read_thread_now(self: &Rc<Self>) {
        while self.reading.get() {
            glib::timeout_future(std::time::Duration::from_millis(50)).await;
        }
        self.load_thread().await;
    }

    /// Retry on a run that stopped part way (`retrySetupRun`): the message that started it, sent
    /// again.
    fn retry_run(self: &Rc<Self>) {
        let retry = self.conv.borrow_mut().retry_run();
        if let Some(text) = retry {
            self.send_now(&text);
        }
    }

    /// Written to Coach's run while it works (`steer`): true once taken, held or kept as not sent.
    /// `id`: the message's `client_message_id`.
    async fn steer(self: &Rc<Self>, run: &str, words: &str, id: &str) -> bool {
        let (Some(setup), generation) = ({
            let c = self.conv.borrow();
            (c.setup.clone(), c.generation)
        }) else {
            return false;
        };
        let Some(answer) = self
            .post(
                coach_send::steer_path(&setup),
                coach_send::steer_body(run, words, Some(id)),
            )
            .await
        else {
            return false;
        };
        if !self.here(generation) {
            return matches!(&answer, Ok(a) if (200..300).contains(&a.status));
        }
        let now = chrono::Utc::now();
        let taken = match answer {
            Ok(a) if a.status == 401 => {
                self.signed_out();
                return false;
            }
            Ok(a) if (200..300).contains(&a.status) => match coach_send::steered(&a.body) {
                Some(s) => {
                    self.conv.borrow_mut().steered(run, words, &s, now);
                    self.draw();
                    if matches!(s, Steered::Kept { sent: Some(_), .. }) {
                        self.load_thread().await;
                    }
                    return true;
                }
                None => {
                    let why = tafs_core::signin::plain_words(&self.w, 200).unwrap_or_default();
                    self.conv
                        .borrow_mut()
                        .steer_not_sent(words, id, &why, None, Some(200), now);
                    true
                }
            },
            Ok(a) => {
                let r = Refusal::read(a.status, &a.body);
                if r.arrived_before() {
                    self.load_thread().await;
                    return true;
                }
                if r.code.as_deref() == Some("held_full") {
                    // More than tafs cloud holds: nothing is cut, the words stay, with its why.
                    self.conv.borrow_mut().error = Some(
                        r.error
                            .clone()
                            .unwrap_or_else(|| r.words(&self.w).unwrap_or_default()),
                    );
                    false
                } else if let Some(words) = r.waits_for_credits(&self.w).ok().flatten() {
                    self.conv.borrow_mut().error = Some(words);
                    false
                } else if r.wants_consent() {
                    self.consent(&a.body);
                    false
                } else {
                    let why = r.words(&self.w).unwrap_or_default();
                    self.conv.borrow_mut().steer_not_sent(
                        words,
                        id,
                        &why,
                        r.halted.clone(),
                        Some(r.status),
                        now,
                    );
                    true
                }
            }
            Err(why) => {
                self.conv
                    .borrow_mut()
                    .steer_not_sent(words, id, &why, None, None, now);
                true
            }
        };
        self.draw();
        taken
    }

    /// Stop (`stopSetup`): Coach's current run is cancelled, then the thread read again.
    fn stop(self: &Rc<Self>) {
        if matches!(self.source, CoachSource::File { .. }) {
            return;
        }
        let (Some(session), Some(setup)) = ({
            let mut c = self.conv.borrow_mut();
            (c.stop(), c.setup.clone())
        }) else {
            return;
        };
        self.draw();
        let p = self.clone();
        glib::spawn_future_local(async move {
            let Some(answer) = p
                .post(
                    coach_send::stop_path(&setup),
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
                let mut c = p.conv.borrow_mut();
                match failed {
                    None => c.ended = Some(coach_send::Ended::Stopped),
                    Some(why) => {
                        c.error = Some(
                            p.w.get("work.did_not_stop", &[("why", &why)])
                                .unwrap_or(why),
                        )
                    }
                }
            }
            p.draw();
            p.load_thread().await;
        });
    }

    /// A card answered as data (`answer`): marked here at once, then the run it let go on is
    /// followed; one refused says why under the card, in tafs cloud's words (`Refusal::under_card`),
    /// and the thread is read again.
    fn answer(self: &Rc<Self>, id: &str, kind: Kind, words: &str) {
        self.answer_drawn(id, kind, words, None, false);
    }

    /// A no: the chat is read between the press and the send (`answer_drawn`'s `refuses`).
    fn refuse(self: &Rc<Self>, id: &str, kind: Kind, words: &str) {
        self.answer_drawn(id, kind, words, None, true);
    }

    /// A card answered with what was drawn for it (`answer`): a confirm's Agree over a notice's
    /// KIFF rows carries their digest, and goes with this computer's planque read proof signed for
    /// it then (`Planque-Device-Signature`, never the thread read's), from which tafs cloud builds
    /// the rows again. The card is marked as answering before the proof is signed, so a second
    /// click sends nothing. Without a proof, tafs cloud answers 409 `rows_none` and the thread is
    /// read again.
    ///
    /// `refuses`: a no. It's built for its card and its chat as pressed, then the chat is read, and it goes only where it isn't
    /// late. With another chat opened meanwhile it still goes to its own card, never to one there under the same id.
    fn answer_drawn(
        self: &Rc<Self>,
        id: &str,
        kind: Kind,
        words: &str,
        rows_digest: Option<&str>,
        refuses: bool,
    ) {
        if matches!(self.source, CoachSource::File { .. }) {
            return;
        }
        let (Some(send), generation) = ({
            let mut c = self.conv.borrow_mut();
            (c.answer_drawn(id, kind, words, rows_digest), c.generation)
        }) else {
            return;
        };
        self.draw();
        let p = self.clone();
        glib::spawn_future_local(async move {
            if refuses {
                let read = {
                    let p = p.clone();
                    glib::spawn_future_local(async move { p.read_thread_now().await })
                };
                let _ = glib::future_with_timeout(REFUSAL_READS_FOR, read).await;
                let late = {
                    let c = p.conv.borrow();
                    c.generation == generation && c.refusal_is_late(&send)
                } || p.conv.borrow().generation == generation && p.yes_stands(&send.id);
                if late {
                    p.conv.borrow_mut().answer_not_taken(&send, None);
                    return p.draw();
                }
            }
            let CardSend {
                setup,
                id,
                body,
                rows_digest,
                ..
            } = send.clone();
            let path = coach_send::answer_path(&setup, &id);
            let answer = match (rows_digest, &p.source) {
                (
                    Some(_),
                    CoachSource::Cloud {
                        kept, languages, ..
                    },
                ) => {
                    let device = p.device.borrow().clone();
                    let (k, l, w) = (kept.clone(), languages.clone(), (*p.w).clone());
                    gtk::gio::spawn_blocking(move || {
                        let device = device.or_else(|| this_device(&k, &l));
                        let proof = device.as_deref().and_then(|d| proof(&k, d));
                        crate::kiff::cloud_send_proof(&k.token, &l, &path, &body, proof.as_deref())
                            .map_err(|e| e.words(&w).unwrap_or_default())
                    })
                    .await
                    .unwrap_or_else(|_| Err(String::new()))
                }
                _ => match p.post(path, body).await {
                    Some(a) => a,
                    None => return,
                },
            };

            if p.conv.borrow().generation != generation {
                return;
            }
            let note = p.w.line("coach.answer_did_not_reach_setup").ok();
            let mut unsaid = None;
            match answer {
                Ok(a) if a.status == 401 => return p.signed_out(),
                Ok(a) if (200..300).contains(&a.status) => {
                    match coach_send::card_answered(&a.body) {
                        Some(r) => {
                            p.conv.borrow_mut().answer_taken(&r, chrono::Utc::now());
                        }
                        None => p.conv.borrow_mut().answer_not_taken(&send, note),
                    }
                }
                Ok(a) => {
                    let r = Refusal::read(a.status, &a.body);
                    if r.wants_consent() {
                        // Its screen says why; the card stays as it was, its answers as chosen.
                        p.conv.borrow_mut().answer_not_taken(&send, None);
                        p.consent(&a.body);
                    } else {
                        let says = r.under_card(note.clone());
                        if says.is_none() {
                            unsaid = note;
                        }
                        p.conv.borrow_mut().answer_not_taken(&send, says);
                    }
                }
                Err(_) => p.conv.borrow_mut().answer_not_taken(&send, note),
            }
            p.draw();
            p.load_thread().await;
            if unsaid.is_some() && p.conv.borrow().generation == generation {
                p.conv.borrow_mut().refused_and_open(&send, unsaid);
                p.draw();
            }
        });
    }

    /// The approval that waits came with no mark of what it signs: the chat is read again by itself, since nothing else would
    /// until somebody closed Coach and opened it.
    fn read_marks_again(self: &Rc<Self>) {
        if !tafs_core::setup_shape::unmarked(&self.conv.borrow()) {
            self.mark_reads.set(0);
            return self.read_while_it_waits();
        }
        let Some(wait) = tafs_core::setup_shape::marks_again(self.mark_reads.get()) else {
            return self.read_while_it_waits();
        };
        self.mark_reads.set(self.mark_reads.get() + 1);
        let p = Rc::downgrade(self);
        glib::timeout_add_local_once(wait, move || {
            if let Some(p) = p.upgrade().filter(|p| p.open()) {
                if tafs_core::setup_shape::unmarked(&p.conv.borrow()) {
                    glib::spawn_future_local(async move { p.load_thread().await });
                }
            }
        });
    }

    /// Since when `request` stands unread in the conversation that's open: another one opened, or this one again, begins anew.
    fn unread_since(&self, request: &str) -> std::time::Instant {
        let here = self.conv.borrow().generation;
        let mut unread = self.unread.borrow_mut();
        let since = unread
            .entry(request.to_string())
            .or_insert_with(|| (here, std::time::Instant::now()));
        if since.0 != here {
            *since = (here, std::time::Instant::now());
        }
        since.1
    }

    /// A card that waits may be answered on another device, and nothing here would hear of it until somebody closed Coach and
    /// opened it. The chat is read again now and then, while the person has this window in front of them.
    fn read_while_it_waits(self: &Rc<Self>) {
        if tafs_core::setup_shape::waiting(&self.conv.borrow()).is_none()
            || self.waits_read.replace(true)
        {
            return;
        }
        self.read_after(0);
    }

    /// The next of those reads, after `tries` of them. A window somebody comes back to begins again with the shortest wait.
    fn read_after(self: &Rc<Self>, tries: u32) {
        let p = Rc::downgrade(self);
        let wait = tafs_core::setup_shape::waits_again(tries);
        let next = glib::timeout_add_local_once(wait, move || {
            let Some(p) = p.upgrade() else {
                return;
            };
            p.next_read.take();
            if !p.open() || tafs_core::setup_shape::waiting(&p.conv.borrow()).is_none() {
                return p.waits_read.set(false);
            }
            let window = p.composer.view.root().and_downcast::<gtk::Window>();
            if !window.is_some_and(|w| w.is_active()) {
                return p.read_after(0);
            }
            p.read_after(tries + 1);
            if !p.reading.get() {
                glib::spawn_future_local(async move { p.load_thread().await });
            }
        });
        self.next_read
            .replace(Some((next, std::time::Instant::now() + wait)));
    }

    /// Somebody pressed in the chat: a next read that a card's long wait put far off comes soon, and the waits begin again.
    /// A press only ever brings it nearer, and reads nothing by itself.
    fn here_again(self: &Rc<Self>) {
        let left = match &*self.next_read.borrow() {
            Some((_, at)) => at.saturating_duration_since(std::time::Instant::now()),
            None => return,
        };
        if tafs_core::setup_shape::sooner(left) {
            if let Some((next, _)) = self.next_read.take() {
                next.remove();
            }
            self.read_after(0);
        }
    }

    /// A Card the phone signed while Coach was closed: tafs cloud is told as the thread is read, so its taf starts with
    /// nothing more to press. Nothing is signed.
    fn tell_signed(self: &Rc<Self>) {
        let unsaid =
            tafs_core::coach_lines::signed_unsaid(&self.w, &self.conv.borrow(), chrono::Utc::now());
        for (id, card) in unsaid {
            if self.told.borrow_mut().insert(card) {
                return self.approve_card(&id, self.composer.view.upcast_ref(), Tap::Signed);
            }
        }
    }

    /// Whether approval `id`'s draft is one KIFF reads with no Card to issue (`no_tools`).
    fn no_card(&self, id: &str) -> bool {
        let c = self.conv.borrow();
        c.thread
            .components
            .iter()
            .rev()
            .find(|s| s.component.id == id)
            .and_then(|s| c.drafts.get(s.component.draft.as_ref()?))
            .is_some_and(|d| !d.holds_tools())
    }

    /// Whether this computer's own key signs the Card of approval `id`. One yes for a whole job, its apps with it, takes the
    /// phone's key.
    fn signs_here(&self, id: &str) -> bool {
        let c = self.conv.borrow();
        let draft = c
            .thread
            .components
            .iter()
            .rev()
            .find(|s| s.component.id == id)
            .and_then(|s| c.drafts.get(s.component.draft.as_ref()?));
        c.key_approves && draft.is_none_or(|d| d.connections.is_empty())
    }

    /// Approve on a Card: for the first taf they approve, its own Card on its page (and the page on
    /// the yes, unread), then `approve_card`. What it signs is still read there, and only
    /// while it's the Card drawn here.
    fn first_card(self: &Rc<Self>, id: &str, shown: Option<&DraftShown>, parent: &gtk::Widget) {
        let (
            CoachSource::Cloud {
                kept, languages, ..
            },
            Some(own),
        ) = (
            self.source.clone(),
            // Whether it's their first is tafs cloud's word, read as the page opens; this
            // app's own list counts only where tafs cloud gave none (`first_yes::card`). A
            // draft KIFF reads with no Card to issue gets no page (`first_pages::card`).
            shown
                .filter(|_| first_pages_shows(self.no_card(id)))
                .and_then(|d| own_card(&self.w, d)),
        )
        else {
            // Not their first taf, or nothing of its Card to show: a phone's yes has its own page
            // still, when it's unread; a key's comes with the key's sheet.
            let CoachSource::Cloud {
                kept, languages, ..
            } = self.source.clone()
            else {
                return;
            };
            if self.signs_here(id) {
                return self.approve_card(id, parent, Tap::Drawn(shown.cloned()));
            }
            let (p, id, over) = (self.clone(), id.to_string(), parent.clone());
            let drawn = shown.cloned();
            return crate::first_yes::before(
                &self.w,
                parent,
                &kept.token,
                &languages,
                Signer::Phone,
                || {},
                move || p.approve_card(&id, &over, Tap::Drawn(drawn)),
            );
        };
        let signer = if self.signs_here(id) {
            Signer::Key
        } else {
            Signer::Phone
        };
        // Coach may draw its cards again while the page is open: the window stays.
        let parent = parent
            .root()
            .map(|r| r.upcast())
            .unwrap_or_else(|| parent.clone());
        let (change, p, id, over) = (self.clone(), self.clone(), id.to_string(), parent.clone());
        let drawn = shown.cloned();
        crate::first_yes::card(
            &self.w,
            &parent,
            &kept.token,
            &languages,
            signer,
            own,
            {
                let approved = self.listed.borrow().iter().filter(|t| t.approved).count();
                tafs_core::first_pages::card_goes(approved, false).is_some()
            },
            move || {
                change.composer.view.grab_focus();
            },
            move || p.approve_card(&id, &over, Tap::Drawn(drawn)),
        );
    }

    /// Approve on an approval card's Card step (`setup_approval`), as the iPad's
    /// `approve(_:shown:shownDraft:)` for `cards`:
    /// 1. tafs cloud is asked, with this computer's planque read proof;
    /// 2. an ask is signed only when it's the Card's, for the draft and version drawn, with exactly
    ///    the message this computer builds (`signs_here`);
    /// 3. KIFF's draft confirm on the security key (`key_approval::approve`, `Act::ConfirmDraft`);
    /// 4. once the key answered, what came of it is reported, signed by the device key.
    ///
    /// The connection's step is never signed here; a closed PIN sheet sends and reports nothing.
    ///
    /// With no key here, the phone signs the same confirm (`ask_phone::ask_card`), and then tafs
    /// cloud is told of the same tap again (`Tap::Signed`): it reads the Card in KIFF and gives Coach the
    /// answer, so this computer never says a Card is approved, and never has one signed twice.
    fn approve_card(self: &Rc<Self>, id: &str, parent: &gtk::Widget, tap: Tap) {
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return;
        };
        let (taf, generation, shown, version, picked) = {
            let c = self.conv.borrow();
            if c.approving.is_some() || !(c.key_approves || crate::ask_phone::offers(Some(&kept))) {
                return;
            }
            let Some(taf) = c.setup.clone() else { return };
            let Some(shown) = c
                .thread
                .components
                .iter()
                .rev()
                .find(|s| s.component.id == id)
                .cloned()
            else {
                return;
            };
            // The draft as read, signed only through `Act::confirm_draft` (never when KIFF's words for it are missing).
            let read = shown
                .component
                .draft
                .as_ref()
                .and_then(|d| c.drafts.get(d))
                .filter(|d| !d.words_missing())
                .cloned();
            // The person's kinds on it, held to KIFF's preview read for exactly those picks.
            let picked = read.as_ref().map(|d| c.kinds_to_confirm(d));
            (taf, c.generation, shown, read, picked)
        };
        let on_phone = !self.signs_here(id);
        // The Card may have changed since it was drawn, while they read its page: a yes is for what they read. Any other
        // is asked of nobody and signed by nothing, and the thread is read again.
        // Coach's tools as they stood on that card, and only there.
        let mut coach = None;
        let signed = match tap {
            Tap::Signed => true,
            Tap::Drawn(drawn) => {
                let now = tafs_core::coach_lines::card_step(
                    &self.w,
                    &self.conv.borrow(),
                    id,
                    chrono::Utc::now(),
                );
                if let Some(DraftShown::Card { coach: c, .. }) = &drawn {
                    coach = c.clone();
                }
                if now != Some(drawn) {
                    self.approved_card(id, self.w.line("version.out_of_date_card").ok());
                    let p = self.clone();
                    glib::spawn_future_local(async move { p.load_thread().await });
                    return;
                }
                false
            }
        };
        // planque's grant the card names; none for a taf with no app.
        let grant = shown
            .component
            .grant
            .clone()
            .filter(|g| !g.trim().is_empty());
        let (Some(draft), Some(read)) = (shown.component.draft.clone(), version) else {
            return;
        };
        let signed = signed || read.signed();
        // A taf with no app is asked for only as every app's table says, on the draft as read now.
        if !signed
            && grant.is_none()
            && !setup_approval::no_app_approvable(&shown.component, Some(&read))
        {
            return;
        }
        // Picks with no preview read for them yet are never signed unshown: the Card as it will
        // read isn't on the screen, so nothing is asked.
        let picked = match picked {
            Some(Ok(p)) => p,
            _ => {
                return self.approved_card(id, self.w.line("version.out_of_date_card").ok());
            }
        };
        // The phone signs the Card as drafted, so the person's own kinds would be lost.
        if on_phone && picked.is_some() {
            let line = self.w.line("approval.device_can_not_approve_approve").ok();
            return self.approved_card(id, line);
        }
        // tafs cloud signs nothing over a job's one yes with a key like this computer's: it only sends the person to their
        // phone, so the phone is asked at once, for the draft as read.
        if on_phone && !signed && self.conv.borrow().key_approves {
            if let Some(act) = tafs_core::signed::Act::confirm_draft(&read, false) {
                self.ask_phone_for(id, parent, act, &languages);
            }
            return;
        }
        let version = read.version.clone();
        let tenant = kept.tenant.clone().unwrap_or_default();
        // The PIN sheet opens over this window: Approve itself is gone once the card is drawn
        // approving, and a sheet on a widget that's no longer shown opens as a window of its own.
        let parent: gtk::Widget = parent
            .root()
            .map(|r| r.upcast())
            .unwrap_or_else(|| parent.clone());
        {
            let mut c = self.conv.borrow_mut();
            c.approving = Some(id.to_string());
            c.notes.remove(id);
        }
        self.draw();
        let (p, id, parent) = (self.clone(), id.to_string(), parent.clone());
        glib::spawn_future_local(async move {
            let body = match &grant {
                Some(grant) => {
                    setup_approval::ask_body(grant, &draft, &version, Some(&shown.session))
                }
                None => setup_approval::ask_body_no_app(&draft, &version, Some(&shown.session)),
            };
            let device = p.device.borrow().clone();
            let (k, l, t, c) = (kept.clone(), languages.clone(), taf.clone(), id.clone());
            let asked = gtk::gio::spawn_blocking(move || {
                let proof = device.as_deref().and_then(|d| proof(&k, d));
                crate::kiff::setup_approval_ask(&k.token, &l, &t, &c, &body, proof.as_deref())
            })
            .await
            .unwrap_or(Err(tafs_core::signin::KiffError::Offline));
            if !p.open() || p.conv.borrow().generation != generation {
                return p.approved_card(&id, None);
            }
            let decision = match asked {
                Ok(a) if a.status == 401 => return p.signed_out(),
                Ok(a) if a.status == 409 => {
                    p.approved_card(&id, None);
                    return p.load_thread().await;
                }
                Ok(a) if (200..300).contains(&a.status) => setup_approval::Decision::read(&a.body),
                Ok(a) => return p.approved_card(&id, Some(refusal(&p.w, &a))),
                Err(e) => return p.approved_card(&id, e.words(&p.w).ok()),
            };
            match decision {
                setup_approval::Decision::Answered { .. } => {
                    p.approved_card(&id, None);
                    p.load_thread().await;
                }
                setup_approval::Decision::ReadAgain { note } => {
                    // What the card showed is out of date: the draft is read again, nothing signed.
                    let note = note.or_else(|| p.w.line("version.out_of_date_card").ok());
                    p.conv.borrow_mut().drafts.remove(&draft);
                    p.approved_card(&id, note);
                    p.load_thread().await;
                }
                // Signed already, and tafs cloud asks for it still: read again, never signed twice.
                setup_approval::Decision::Sign { .. } if signed => {
                    let line = p.w.line("version.out_of_date_card").ok();
                    p.conv.borrow_mut().drafts.remove(&draft);
                    p.approved_card(&id, line);
                    p.load_thread().await;
                }
                setup_approval::Decision::Sign { ask, session }
                    if setup_approval::signs_here(&ask, &draft, &version, &tenant) =>
                {
                    let Some(act) = tafs_core::signed::Act::confirm_draft(&read, false)
                        .map(|a| a.with_kinds(picked.clone()).with_coach(coach.as_ref()))
                    else {
                        return p.approved_card(&id, p.w.line("approval.card_words_missing").ok());
                    };
                    if on_phone {
                        return p.ask_phone_for(&id, &parent, act, &languages);
                    }
                    let session = session.unwrap_or(shown.session.clone());
                    let ask_id = ask.id.clone();
                    let (p2, id2, kept2, languages2) =
                        (p.clone(), id.clone(), kept.clone(), languages.clone());
                    let done: crate::key_approval::Approved = Rc::new(move |outcome| {
                        // Closed without a try: nothing was sent, so nothing is reported.
                        let Some(came) = outcome else {
                            return p2.approved_card(&id2, None);
                        };
                        let (p3, id3, kept3, languages3, taf3, ask3, session3) = (
                            p2.clone(),
                            id2.clone(),
                            kept2.clone(),
                            languages2.clone(),
                            taf.clone(),
                            ask_id.clone(),
                            session.clone(),
                        );
                        glib::spawn_future_local(async move {
                            p3.report_card(
                                &kept3,
                                &languages3,
                                &taf3,
                                &id3,
                                &ask3,
                                &session3,
                                came,
                            )
                            .await;
                        });
                    });
                    let languages: Vec<&'static str> = languages.clone();
                    crate::key_approval::approve(
                        p.w.clone(),
                        &parent,
                        (*kept).clone(),
                        languages,
                        &act,
                        Some(&ask.reason)
                            .filter(|r| !r.is_empty())
                            .map(String::as_str),
                        vec![],
                        done,
                    );
                }
                // Not the Card's step (the connection's is the phone's), or not what this card
                // shows: nothing signed.
                setup_approval::Decision::Sign { .. } => {
                    let line = p.w.line("approval.device_can_not_approve_approve").ok();
                    p.approved_card(&id, line);
                }
                setup_approval::Decision::Unknown => {
                    let line = p.w.line("coach.unknown_answer").ok();
                    p.approved_card(&id, line);
                }
            }
        });
    }

    /// The phone is asked to sign `act`, KIFF's confirm of approval `id`'s draft; signed there, tafs cloud is told.
    fn ask_phone_for(
        self: &Rc<Self>,
        id: &str,
        parent: &gtk::Widget,
        act: tafs_core::signed::Act,
        languages: &[&'static str],
    ) {
        let tafs_core::signed::Act::ConfirmDraft { draft, version, .. } = &act else {
            return;
        };
        let card = crate::ask_phone::CardAsk {
            draft: draft.clone(),
            version: version.clone(),
            // The card's own place is drawn already, with its Decline: what's asked here is drawn there.
            decline: None,
            tap: Rc::new(|| {}),
        };
        self.approved_card(id, None);
        let (told, id, over) = (Rc::downgrade(self), id.to_string(), parent.clone());
        crate::ask_phone::ask_card(
            &self.w,
            card,
            act,
            languages.iter().map(|l| l.to_string()).collect(),
            Rc::new(move || {
                if let Some(p) = told.upgrade().filter(|p| p.open()) {
                    p.approve_card(&id, &over, Tap::Signed);
                }
            }),
        );
    }

    /// What came of the Card step's confirm, once the security key answered: reported to tafs
    /// cloud, signed by the device key over exactly the bytes sent, with a fresh read proof. Then
    /// the thread is read again.
    #[allow(clippy::too_many_arguments)]
    async fn report_card(
        self: &Rc<Self>,
        kept: &KeptSession,
        languages: &[&'static str],
        taf: &str,
        id: &str,
        ask: &str,
        session: &str,
        came: Result<(), String>,
    ) {
        let body = setup_approval::report_body(&came, Some(session));
        let device = self.device.borrow().clone();
        let (k, l, t, c, a) = (
            kept.clone(),
            languages.to_vec(),
            taf.to_string(),
            id.to_string(),
            ask.to_string(),
        );
        let sent = gtk::gio::spawn_blocking(move || {
            let key = k.key().ok_or(tafs_core::signin::KiffError::Unreadable)?;
            let tenant = k.tenant.clone().unwrap_or_default();
            let path = setup_approval::report_path(&t, &c, &a);
            let signature = setup_approval::report_signature(
                &key,
                &tenant,
                &path,
                &body,
                &crate::key_approval::signed_at(),
            );
            let proof = device.as_deref().and_then(|d| proof(&k, d));
            crate::kiff::setup_approval_report(
                &k.token,
                &l,
                &t,
                &c,
                &a,
                &body,
                Some(&signature),
                proof.as_deref(),
            )
        })
        .await
        .unwrap_or(Err(tafs_core::signin::KiffError::Offline));
        let note = match (&came, sent) {
            (_, Ok(a)) if a.status == 401 => return self.signed_out(),
            (Ok(()), Ok(a)) if (200..300).contains(&a.status) => None,
            (Err(why), Ok(a)) if (200..300).contains(&a.status) => {
                match setup_approval::Decision::read(&a.body) {
                    setup_approval::Decision::Answered { note: Some(n) } => Some(n),
                    _ => Some(why.clone()),
                }
            }
            (_, Ok(a)) => Some(refusal(&self.w, &a)),
            (_, Err(e)) => e.words(&self.w).ok(),
        };
        self.approved_card(id, note);
        self.load_thread().await;
    }

    /// A Card step's Approve is over: its note, if any, under the card.
    fn approved_card(self: &Rc<Self>, id: &str, note: Option<String>) {
        {
            let mut c = self.conv.borrow_mut();
            if c.approving.as_deref() == Some(id) {
                c.approving = None;
            }
            match note.filter(|n| !n.trim().is_empty()) {
                Some(n) => {
                    c.notes.insert(id.to_string(), n);
                }
                None => {
                    c.notes.remove(id);
                }
            }
        }
        self.draw();
    }

    /// Retry on a message that didn't go (`retrySetup`): sent once more; not taken, it goes back.
    fn retry(self: &Rc<Self>, id: u64) {
        if matches!(self.source, CoachSource::File { .. }) {
            return;
        }
        let Some((at, message)) = self.conv.borrow_mut().retry(id) else {
            self.draw();
            return;
        };
        let submit = self
            .conv
            .borrow_mut()
            .submit(&message.text, chrono::Utc::now());
        if !matches!(submit, Submit::Stay) {
            self.jump.sent(&message.text);
        }
        self.draw();
        let (p, from, generation) = (self.clone(), self.at.get(), self.conv.borrow().generation);
        glib::spawn_future_local(async move {
            let taken = match submit {
                Submit::Stay => false,
                Submit::Send(d) => p.deliver(d, from).await,
                Submit::Steer {
                    run,
                    text,
                    client_id,
                } => p.steer(&run, &text, &client_id).await,
            };
            if !taken && p.here(generation) {
                p.conv.borrow_mut().retry_back(at, message);
                p.draw();
            }
        });
    }

    /// Delete (`discardUnsent`): out of the thread, not sent.
    fn discard(self: &Rc<Self>, id: u64) {
        self.conv.borrow_mut().discard(id);
        self.draw();
    }

    /// Edit (`editUnsent`): out of the thread, its words back in the box.
    fn edit(self: &Rc<Self>, id: u64) {
        let (words, files) = {
            let mut c = self.conv.borrow_mut();
            let row = c.unsent.iter().find(|u| u.id == id).cloned();
            (c.edit(id, &self.w), row.map(crate::attach::back_from))
        };
        self.attach.put_back(files.unwrap_or_default());
        if let Some(words) = words {
            self.set_draft(&crate::attach::before(&words, &self.draft()));
            self.composer.view.grab_focus();
        }
        self.draw();
    }

    /// The box's placeholder and button: Stop while Coach works and nothing is written.
    fn composer_state(&self) {
        self.composer.internet(
            &self.w,
            tafs_core::waiting::count(&self.conv.borrow().unsent),
        );
        let c = self.conv.borrow();
        let thinking = c.thinking();
        let Ok(ComposerLines {
            placeholder,
            send,
            stop,
        }) = tafs_core::coach_lines::composer(&self.w, thinking)
        else {
            return;
        };
        // With no Coach yet, the talks-first box shows at once; its tray waits for Coach.
        let talks_first =
            c.setup.is_none() && self.no_coach.get() && self.talks_first.borrow().is_some();
        self.composer
            .bar
            .set_visible(c.setup.is_some() || talks_first);
        self.tools.set_visible(c.setup.is_some());
        // An improvement's first message carries no files (`improvementHoldsFiles`): the words go
        // alone, the files wait for the next message, and the paperclip isn't offered meanwhile.
        let improving = c.improving.is_some();
        let files_wait = improving && !self.attach.held().is_empty();
        self.files_wait.set_visible(files_wait);
        // No files before Coach is there: they'd have no taf to go to.
        self.attach
            .button
            .set_visible(!improving && c.setup.is_some());
        let (ready, held) = if files_wait {
            (false, None)
        } else if self.waits() {
            (
                !self.attach.held().is_empty() && self.attach.can_wait(),
                None,
            )
        } else {
            self.attach.send_state(&send, thinking)
        };
        self.composer.show_with(
            &placeholder,
            &send,
            &stop,
            thinking,
            Some((ready, held.as_deref())),
        );
    }

    /// Whether this session asks its phone (KIFF's `approved_by`) for what it can't approve: Coach's
    /// tools step too, while they're another device's to give.
    fn may_ask(&self) -> bool {
        matches!(&self.source, CoachSource::Cloud { kept, .. } if tafs_core::asks::may_ask(kept))
    }

    /// `CoachToolsRow`: tafs cloud's line, and a chevron, above the conversation while Coach's
    /// tools are still to give; nothing once they're given, or before tafs cloud has said.
    fn draw_tools_row(&self) {
        let shown = self.conv.borrow().setup.is_some();
        let tools = self.coach_tools.borrow();
        // Given on another device: the app's own line, which opens nothing.
        let elsewhere =
            tafs_core::coach_tools::elsewhere_line(&self.w, tools.as_ref(), self.may_ask())
                .ok()
                .flatten();
        let words = elsewhere
            .clone()
            .or_else(|| {
                tafs_core::coach_tools::row(&self.w, tools.as_ref())
                    .ok()
                    .flatten()
            })
            .filter(|_| shown);
        let Some(words) = words else {
            self.tools_row.set_visible(false);
            return;
        };
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        // The line given elsewhere is said whole, and dim: nothing here to press.
        let l = if elsewhere.is_some() {
            let l = text(&words, 14, 600, &["tafs-dim"]);
            l.set_xalign(0.0);
            l
        } else {
            one_line(&words, 14, 600, &["tafs-amber-text"])
        };
        l.set_hexpand(true);
        h.append(&l);
        if elsewhere.is_none() {
            let chevron = symbol("go-next-symbolic", 13);
            chevron.add_css_class("tafs-dim");
            chevron.set_accessible_role(gtk::AccessibleRole::Presentation);
            h.append(&chevron);
        }
        self.tools_row.set_child(Some(&h));
        self.tools_row.set_sensitive(elsewhere.is_none());
        self.tools_row.set_visible(true);
    }

    /// `CoachToolsSheet`: the step in tafs cloud's words, each tool under a few groups and folded,
    /// Coach's Cards in KIFF's words, then the one confirmation that gives them: signed on the
    /// iPad, behind `ApprovalGate`, so here the gate's line stands in its place and nothing is
    /// sent. Not now closes it.
    fn open_tools(self: &Rc<Self>) {
        // Given on another device: nothing opens here, unless this session asks its phone for
        // the batch.
        let asks = self.may_ask();
        let Some(tools) = self
            .coach_tools
            .borrow()
            .clone()
            .filter(|t| !t.elsewhere() || (asks && t.phone_batch.is_some()))
        else {
            return;
        };
        let Ok(l) = tafs_core::coach_tools::sheet(&self.w, &tools) else {
            return;
        };
        let said = |s: &tafs_core::coach_tools::Said| {
            text(
                &s.words,
                s.size,
                s.weight,
                &[if s.soft { "tafs-soft" } else { "tafs-ink" }],
            )
        };
        let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
        column.set_margin_start(20);
        column.set_margin_end(20);
        column.set_margin_top(20);
        column.set_margin_bottom(20);
        for s in &l.lines {
            column.append(&said(s));
        }
        if let Some(details) = &l.details {
            let fold = gtk::Box::new(gtk::Orientation::Vertical, 2);
            for s in &l.folded {
                fold.append(&said(s));
            }
            fold.set_visible(false);
            let label = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            label.append(&text(details, 14, 600, &["tafs-amber-text"]));
            let chevron = symbol("go-down-symbolic", 12);
            chevron.add_css_class("tafs-amber-text");
            label.append(&chevron);
            let b = gtk::Button::new();
            b.add_css_class("tafs-plain");
            b.set_child(Some(&label));
            b.set_halign(gtk::Align::Start);
            b.set_widget_name("coach-tools-details");
            {
                let fold = fold.clone();
                b.connect_clicked(move |_| {
                    let open = !fold.is_visible();
                    fold.set_visible(open);
                    chevron.set_icon_name(Some(if open {
                        "go-up-symbolic"
                    } else {
                        "go-down-symbolic"
                    }));
                });
            }
            column.append(&b);
            column.append(&fold);
        }
        if let Some(ask) = &l.ask {
            let a = said(ask);
            a.set_margin_top(6);
            column.append(&a);
        }
        // Closes the step once the phone approved it, and reads Coach's setup again.
        let close: Rc<RefCell<Option<glib::WeakRef<adw::Dialog>>>> = Rc::default();
        if let (true, Some(batch)) = (tools.elsewhere(), tools.phone_batch.clone()) {
            // Another device's to give: asked of the phone, the batch as tafs cloud served it.
            let give = tools
                .step
                .as_ref()
                .map(|s| s.give.clone())
                .filter(|g| !g.trim().is_empty())
                .unwrap_or_else(|| self.w.line("coach.tools.give").unwrap_or_default());
            let languages = match &self.source {
                CoachSource::Cloud { languages, .. } => {
                    languages.iter().map(|l| l.to_string()).collect()
                }
                _ => Vec::new(),
            };
            let done: Rc<dyn Fn()> = {
                let (close, p) = (close.clone(), Rc::downgrade(self));
                Rc::new(move || {
                    if let Some(d) = close.borrow().as_ref().and_then(|d| d.upgrade()) {
                        d.close();
                    }
                    if let Some(p) = p.upgrade() {
                        glib::spawn_future_local(async move { p.load_setup().await });
                    }
                })
            };
            column.append(&crate::ask_phone::tools_box(
                &self.w, batch, give, done, languages,
            ));
        } else if l.gives {
            // The one confirmation, the person's: why this computer can't, in its place.
            let give = primary(
                &tools
                    .step
                    .as_ref()
                    .map(|s| s.give.clone())
                    .filter(|g| !g.trim().is_empty())
                    .unwrap_or_else(|| self.w.line("coach.tools.give").unwrap_or_default()),
            );
            give.set_widget_name("coach-tools-give");
            column.append(&crate::approval::gate(&self.w, Mode::Kiff, &give));
        }
        let not_now = outline(&l.not_now);
        not_now.set_widget_name("coach-tools-not-now");
        column.append(&not_now);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroller.set_vexpand(true);
        scroller.set_child(Some(&column));
        let header = adw::HeaderBar::new();
        let toolbar = adw::ToolbarView::new();
        toolbar.add_top_bar(&header);
        toolbar.set_content(Some(&scroller));
        crate::widgets::ground(&toolbar);
        let dialog = adw::Dialog::new();
        dialog.set_title(&l.title);
        dialog.set_content_width(520);
        dialog.set_content_height(640);
        dialog.set_child(Some(&toolbar));
        *close.borrow_mut() = Some(dialog.downgrade());
        {
            let d = dialog.downgrade();
            not_now.connect_clicked(move |_| {
                if let Some(d) = d.upgrade() {
                    d.close();
                }
            });
        }
        dialog.present(Some(&self.root));
    }

    /// Reads planque's grants once Coach's conversation is there, wide window or narrow, and again
    /// when the approval waiting names one they don't hold: Coach asked for it since, and its card
    /// would say nothing of what it asks.
    fn keep_grants_read(self: &Rc<Self>) {
        if self.conv.borrow().setup.is_none() {
            return;
        }
        let unread = self.grant_unread();
        if self.grant_reads.borrow_mut().wanted(unread.as_deref()) {
            self.read_grants();
        }
    }

    /// The grant the waiting approval names that planque's grants, as read, don't hold.
    fn grant_unread(&self) -> Option<String> {
        tafs_core::setup_shape::grant_unread(&self.conv.borrow()).map(str::to_string)
    }

    /// planque's grants, read with this computer's device key, for "Taking shape"'s tools
    /// (`SetupShape`'s `grants`) and the approval cards' requests (`AppModel.grants`). A read that
    /// fails leaves both as they were.
    fn read_grants(self: &Rc<Self>) {
        let Some(source) = crate::onboarding::chrome_source() else {
            return;
        };
        let p = self.clone();
        let turn = self.grant_reads.borrow_mut().begin();
        // The card that waits as the read begins: one that comes since is over a request this read may not have.
        let waited = self.conv.borrow().waits_for();
        glib::spawn_future_local(async move {
            // A read that failed is an empty list, as none is ever empty while an approval names one.
            let grants = gtk::gio::spawn_blocking(move || crate::chrome::grants(&source))
                .await
                .unwrap_or_default();
            let kept = !grants.is_empty() && p.grant_reads.borrow_mut().land(turn);
            // Said at once on a card that lacks its request, an approval's or a sign-in's. Any other card draws the same.
            if grants.is_empty() && p.grant_reads.borrow().failed(turn) {
                p.conv.borrow_mut().grants_failed = true;
                p.draw();
            }
            if kept {
                p.conv.borrow_mut().grants_failed = false;
                p.conv.borrow_mut().took_grants(grants.clone(), waited);
                *p.grants.borrow_mut() = grants;
                p.draw_shape();
                p.draw();
            }
            p.read_grants_again(turn);
            if kept {
                p.read_setup_reads().await;
            }
        });
    }

    /// The approval waiting still has no words after read `turn`: read again after a wait, while Coach
    /// is on screen.
    fn read_grants_again(self: &Rc<Self>, turn: u64) {
        let Some(unread) = self.grant_unread() else {
            return self.grant_reads.borrow_mut().found(turn);
        };
        let wait = self.grant_reads.borrow_mut().wait_for(turn, &unread);
        let Some(wait) = wait else { return };
        let p = Rc::downgrade(self);
        glib::timeout_add_local_once(wait, move || {
            let Some(p) = p.upgrade().filter(|p| p.open()) else {
                return;
            };
            p.grant_reads.borrow_mut().waited(&unread);
            p.keep_grants_read();
        });
    }

    /// `shaping`: a wide window with Coach's conversation shows what it has made so far beside
    /// it (`SetupShapePanel`), drawn again only when it changed. Whether it shows.
    fn draw_shape(&self) -> bool {
        let shaping = self.wide.get() && self.conv.borrow().setup.is_some();
        self.side.set_visible(shaping);
        if !shaping {
            return false;
        }
        let Ok(lines) = tafs_core::setup_shape::SetupShape::with_grants(
            &self.w,
            &self.conv.borrow(),
            &self.grants.borrow(),
        )
        .and_then(|s| tafs_core::setup_shape::lines(&self.w, &s)) else {
            return true;
        };
        if self.shape_drawn.borrow().as_ref() == Some(&lines) {
            return true;
        }
        while let Some(c) = self.shape.first_child() {
            self.shape.remove(&c);
        }
        shape_panel(&self.shape, &lines);
        *self.shape_drawn.borrow_mut() = Some(lines);
        true
    }

    /// Draws what the conversation holds now, unless it's what's drawn already.
    fn draw(self: &Rc<Self>) {
        {
            let p = Rc::downgrade(self);
            glib::idle_add_local_once(move || {
                if let Some(p) = p.upgrade() {
                    p.send_waiting();
                }
            });
        }
        self.name_box();
        self.composer_state();
        let c = self.conv.borrow();
        // What didn't go waits with the conversation's box, so another one opened in between, or Coach left, loses none.
        // Only the page on screen says what that is: one that was left, drawing late, has an older copy.
        if ON_SCREEN.with(|p| p.borrow().ptr_eq(&Rc::downgrade(self))) {
            BOXES.with(|b| b.borrow_mut().keep_unsent(self.at.get(), &c.unsent));
        }
        match &c.error {
            Some(why) => {
                // With Coach itself unread there's no box and no chat to show what waits: said here, so nobody thinks it's gone.
                let waits = tafs_core::waiting::line(crate::internet::here(), waiting())
                    .filter(|_| c.setup.is_none() && waiting() > 0)
                    .and_then(|key| self.w.line(key).ok());
                self.error.set_label(&match waits {
                    Some(line) => format!("{why}\n{line}"),
                    None => why.clone(),
                });
                self.error.set_visible(true);
            }
            None => self.error.set_visible(false),
        }
        let w = &self.w;
        let lines = tafs_core::coach_lines::conversation_lines(
            w,
            &c,
            &self.listed.borrow(),
            Mode::Kiff,
            chrono::Utc::now(),
        )
        .map_err(|e| e.to_string());
        let unsent = tafs_core::coach_lines::unsent(w, &c.thread, &c.unsent).unwrap_or_default();
        let ended = if c.thinking() {
            None
        } else {
            tafs_core::coach_lines::ended(w, &c).ok().flatten()
        };
        let mut answered: Vec<String> = c.answered.iter().cloned().collect();
        answered.sort();
        let mut notes: Vec<(String, String)> = c
            .notes
            .iter()
            .map(|(a, b)| (a.clone(), b.clone()))
            .collect();
        notes.sort();
        let mut chatting: Vec<String> = self.chatting.borrow().iter().cloned().collect();
        chatting.sort();
        let mut selections: Vec<(String, QuestionSelection)> = self
            .selections
            .borrow()
            .iter()
            .map(|(r, s)| (r.clone(), s.clone()))
            .collect();
        selections.sort_by(|a, b| a.0.cmp(&b.0));
        let empty = lines.as_ref().is_ok_and(|l| l.starts.is_some());
        let now = Drawn {
            lines,
            unsent,
            ended,
            answered,
            notes,
            chatting,
            selections,
            empty: empty.then(|| {
                let recipes = RECIPES.with(|r| r.borrow().clone());
                (self.listed.borrow().len() <= 1, recipes)
            }),
        };
        // The card waiting for the owner (`setupWaiting`), for its bar.
        let waiting = tafs_core::setup_shape::waiting(&c).and_then(|s| {
            tafs_core::coach_lines::needs_you_bar(w, &s.component)
                .ok()
                .map(|words| (s.card_ref(), words))
        });
        let ready = !c.thread.items().is_empty();
        drop(c);
        self.draw_tools_row();
        let shaping = self.draw_shape();
        // "Taking shape" and the approval cards both show what they hold.
        self.keep_grants_read();
        if self.drawn.borrow().as_ref() == Some(&now) {
            return;
        }
        let keep = self.scroller.vadjustment().value();
        let before = self
            .drawn
            .borrow()
            .as_ref()
            .and_then(|d| d.lines.as_ref().ok().map(|l| l.order.len()));
        self.jump.hold();
        self.jump.begin();
        let held = crate::widgets::let_go(&self.column);
        while let Some(child) = self.column.first_child() {
            self.column.remove(&child);
        }
        while let Some(child) = self.plan_slot.first_child() {
            self.plan_slot.remove(&child);
        }
        // A request that's read is forgotten: should it be unread again, it has a minute of its own.
        let unread = now.lines.as_ref().map(|l| l.unread()).unwrap_or_default();
        self.unread
            .borrow_mut()
            .retain(|r, _| unread.contains(&r.as_str()));
        match &now.lines {
            Ok(lines) => {
                // Beside the conversation, the plan is in the panel.
                if let Some(plan) = lines.plan.as_ref().filter(|_| !shaping) {
                    let p = plan_panel(plan);
                    p.set_margin_start(12);
                    p.set_margin_end(12);
                    p.set_margin_top(8);
                    self.plan_slot.append(&p);
                }
                draw_thread(self, lines, &now);
            }
            Err(e) => {
                self.error.set_label(e);
                self.error.set_visible(true);
            }
        }
        // What's drawn keeps its place from now on (`rememberDrawn`).
        if let Ok(lines) = &now.lines {
            self.conv.borrow_mut().drawn = lines.order.clone();
        }
        let grew = matches!(
            (before, now.lines.as_ref().ok().map(|l| l.order.len())),
            (Some(b), Some(n)) if n > b
        );
        // The keyboard stays where it was, on what stands there now.
        if let Some(held) = held {
            crate::widgets::back_to(&self.column, &held);
        }
        // What the pin can hold, in the thread's order (`pinNext`, `pinned`).
        let candidates = match &now.lines {
            Ok(l) => crate::chat::pin_candidates(
                &l.pins,
                now.unsent.iter().map(|u| (u.id, u.words.clone())),
                &l.steering,
                l.queued.as_ref(),
            ),
            Err(_) => Vec::new(),
        };
        *self.drawn.borrow_mut() = Some(now);
        // The bar for the card that waits, while it's out of view (`NeedsYouBar`).
        let card = waiting.as_ref().and_then(|(r, words)| {
            named(self.column.upcast_ref(), &format!("card.{r}")).map(|c| (words.as_str(), c))
        });
        self.jump.waiting(card);
        // Something new below while the owner reads back: ↓'s dot.
        if grew {
            self.jump.arrived();
        }
        // The thread follows what arrives while its latest is in view (a message sent brings it
        // there), and lands first on the card waiting, or at the latest.
        if self.follow.replace(false) {
            self.jump.following.set(true);
        }
        let jump = self.jump.clone();
        let column = self.column.clone();
        // Ahead of the window's next frame: a busy computer's frames don't hold the pin back.
        glib::idle_add_local_full(glib::Priority::HIGH_IDLE, move || {
            jump.drawn(&column, &candidates, keep, ready, false);
            glib::ControlFlow::Break
        });
    }
}

/// The widget named `name` under `root`, if it's drawn.
pub(crate) fn named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    let mut stack = vec![root.clone()];
    while let Some(w) = stack.pop() {
        if w.widget_name() == name {
            return Some(w);
        }
        stack.extend(std::iter::successors(w.first_child(), |c| c.next_sibling()));
    }
    None
}

/// `setupRead`'s Coach: its id at tafs cloud, or none before it's started.
fn read_setup(
    w: &WordBook,
    kept: &KeptSession,
    languages: &[&'static str],
) -> Result<SetupRead, Fail> {
    let a = crate::kiff::cloud(&kept.token, languages, coach::SETUP_PATH)
        .map_err(|e| Fail::Why(e.words(w).unwrap_or_default()))?;
    if a.status == 401 {
        return Err(Fail::SignedOut);
    }
    if !(200..300).contains(&a.status) {
        return Err(Fail::Why(refusal(w, &a)));
    }
    let id = coach::setup_id(&a.body)
        .map_err(|_| Fail::Why(tafs_core::signin::plain_words(w, 200).unwrap_or_default()))?;
    // Coach's tools as KIFF has them, from the same read (`setupRead().tools`), and, with no
    // Coach yet, a talks-first start.
    let start = id
        .is_none()
        .then(|| tafs_core::talks_first::Start::read(&a.body))
        .flatten();
    Ok((id, CoachTools::read(&a.body), start))
}

/// `GET /v1/setup` read: Coach's id, its tools, and with no Coach yet a talks-first start.
type SetupRead = (
    Option<String>,
    Option<CoachTools>,
    Option<tafs_core::talks_first::Start>,
);

/// The app's calls for starting Coach talking first: tafs cloud and KIFF as the session, the
/// draft with the device key's header, and every approval's clock.
struct TalkCalls<'a> {
    w: &'a WordBook,
    token: &'a str,
    languages: &'a [&'static str],
}

impl tafs_core::talks_first::Calls for TalkCalls<'_> {
    fn read_setup(&mut self) -> Result<Answer, String> {
        crate::kiff::cloud(self.token, self.languages, coach::SETUP_PATH)
            .map_err(|e| e.words(self.w).unwrap_or_default())
    }

    fn submit(&mut self, signed: &tafs_core::talks_first::Signed) -> Result<Answer, String> {
        crate::kiff::send_talks_first(self.token, self.languages, signed)
            .map_err(|e| e.words(self.w).unwrap_or_default())
    }

    fn claim(&mut self, body: &[u8]) -> Result<Answer, String> {
        crate::kiff::cloud_send(
            self.token,
            self.languages,
            "POST",
            coach::SETUP_PATH,
            Some(body),
        )
        .map_err(|e| e.words(self.w).unwrap_or_default())
    }

    fn signed_at(&mut self) -> String {
        crate::key_approval::signed_at()
    }
}

/// What a thread read brought: the chats when they were read, the one chosen, and the thread.
struct ThreadRead {
    chats: Option<Vec<coach::Chat>>,
    chat: Option<String>,
    thread: SetupThread,
    device: Option<String>,
}

/// `loadSetupThread`'s reads: with no chat chosen yet, Coach's chats and the newest; this
/// device's proof; then the conversation with it. Without a key or this computer's id in KIFF,
/// it reads without the proof, as the iPad does; tafs cloud then marks no card.
fn read_thread(
    w: &WordBook,
    kept: &KeptSession,
    languages: &[&'static str],
    setup: &str,
    chat: Option<String>,
    device: Option<String>,
) -> Result<ThreadRead, Fail> {
    let token = &kept.token;
    let mut chats = None;
    let mut chosen = chat.clone();
    if chat.is_none() {
        // Coach opens on its newest conversation alone; without the list, the thread reads as before.
        if let Some(read) = crate::kiff::cloud(token, languages, &coach::chats_path(setup))
            .ok()
            .filter(|a| (200..300).contains(&a.status))
            .and_then(|a| coach::chats(&a.body))
        {
            chosen = coach::newest(&read).map(|c| c.session.clone());
            chats = Some(read);
        }
    }
    let device = device.or_else(|| this_device(kept, languages));
    let proof = device.as_deref().and_then(|d| proof(kept, d));
    // This computer signs no step beyond the ones every app does: it says what its cards draw, and no more.
    let path = coach::conversation_path(setup, chosen.as_deref(), proof.is_some(), coach::DRAWS);
    let headers: Vec<(&str, &str)> = proof
        .as_deref()
        .map(|p| vec![(tafs_core::planque::HEADER, p)])
        .unwrap_or_default();
    let a = crate::kiff::cloud_with(token, languages, &path, &headers)
        .map_err(|e| Fail::Why(e.words(w).unwrap_or_default()))?;
    if a.status == 401 {
        return Err(Fail::SignedOut);
    }
    if !(200..300).contains(&a.status) {
        return Err(Fail::Why(refusal(w, &a)));
    }
    let thread = SetupThread::read(&a.body)
        .ok_or_else(|| Fail::Why(tafs_core::signin::plain_words(w, 200).unwrap_or_default()))?;
    Ok(ThreadRead {
        chats,
        chat: chosen,
        thread,
        device,
    })
}

/// `draftPicked`: KIFF's draft read with the person's kinds written in.
fn read_picked_draft(
    w: &WordBook,
    token: &str,
    languages: &[&'static str],
    id: &str,
    picks: &std::collections::BTreeMap<String, tafs_core::tool_kinds::ToolKind>,
) -> Result<tafs_core::drafts::AgentDraft, Fail> {
    let call = tafs_core::drafts::draft_picked_read(id, picks).ok_or(Fail::Why(String::new()))?;
    read_draft_at(w, token, languages, &call)
}

fn read_draft_at(
    w: &WordBook,
    token: &str,
    languages: &[&'static str],
    call: &tafs_core::signed::Unsigned,
) -> Result<tafs_core::drafts::AgentDraft, Fail> {
    let a = crate::kiff::kiff_get(token, languages, call.path())
        .map_err(|e| Fail::Why(e.words(w).unwrap_or_default()))?;
    if a.status == 401 {
        return Err(Fail::SignedOut);
    }
    if !(200..300).contains(&a.status) {
        return Err(Fail::Why(refusal(w, &a)));
    }
    tafs_core::drafts::AgentDraft::read(&a.body)
        .ok_or_else(|| Fail::Why(tafs_core::signin::plain_words(w, 200).unwrap_or_default()))
}

/// tafs cloud's words for a refusal, or the app's plain words for what went wrong.
pub(crate) fn refusal(w: &WordBook, a: &Answer) -> String {
    tafs_core::signin::refusal(a, Some(w))
        .words(w)
        .unwrap_or_default()
}

/// This computer's id in KIFF (`thisDeviceID`), for a session with a key and a tenant.
pub(crate) fn this_device(kept: &KeptSession, languages: &[&'static str]) -> Option<String> {
    kept.tenant.as_deref().filter(|t| !t.is_empty())?;
    kept.key()?;
    let a = crate::kiff::devices(&kept.token, languages).ok()?;
    if !(200..300).contains(&a.status) {
        return None;
    }
    tafs_core::devices::this_device_id(&a.body)
}

/// This device's signed read of its grants (`grantsReadProof`): only for a session with a key and
/// a tenant, once KIFF names this computer. None otherwise.
pub(crate) fn proof(kept: &KeptSession, device: &str) -> Option<String> {
    let tenant = kept.tenant.as_deref().filter(|t| !t.is_empty())?;
    let key = kept.key()?;
    Some(tafs_core::planque::grants_read_proof(
        &key,
        device,
        tenant,
        tafs_core::planque::PLANQUE,
    ))
}

fn tone_class(t: Tone) -> &'static str {
    match t {
        Tone::Ink => "tafs-ink",
        Tone::Soft => "tafs-soft",
        Tone::Dim | Tone::Line => "tafs-dim",
        Tone::Ok => "tafs-ok",
        Tone::No => "tafs-no",
        Tone::Amber => "tafs-amber-text",
    }
}

/// A panel with its edge in a state's colour (`Panel(stroke:)`).
fn card_panel(stroke: Tone) -> gtk::Box {
    let p = panel(false);
    match stroke {
        Tone::Amber => p.add_css_class("edge-amber"),
        Tone::Ok => p.add_css_class("edge-ok"),
        Tone::No => p.add_css_class("edge-no"),
        Tone::Ink => p.add_css_class("edge-ink"),
        _ => {}
    }
    p
}

/// `Eyebrow(text:color:)`.
fn eyebrow_in(s: &str, tone: Tone) -> gtk::Label {
    let l = eyebrow(s, tone == Tone::Amber);
    match tone {
        Tone::Ok => l.add_css_class("ok"),
        Tone::No => l.add_css_class("tafs-no"),
        _ => {}
    }
    l
}

/// The empty chat of a conversation on a taf: what it's about as a choice (`startSwitch`: a new
/// taf starts a new conversation; this taf is chosen), "Improve {taf}" and its line, and three
/// first messages, each sent as it is.
fn improving(page: &Rc<Page>, i: &tafs_core::coach_lines::ImproveLines) -> gtk::Widget {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 12);
    v.set_margin_top(16);
    v.set_margin_bottom(16);
    let switch = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    switch.add_css_class("tafs-start-switch");
    switch.set_halign(gtk::Align::Start);
    switch.update_property(&[gtk::accessible::Property::Label(&i.about)]);
    let new_taf = gtk::Button::with_label(&i.new_taf);
    new_taf.add_css_class("tafs-start-choice");
    new_taf.set_widget_name("coach.start.new-taf");
    {
        let p = Rc::downgrade(page);
        new_taf.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.new_conversation();
            }
        });
    }
    switch.append(&new_taf);
    let this = gtk::Button::with_label(&i.improve);
    this.add_css_class("tafs-start-choice");
    this.add_css_class("selected");
    switch.append(&this);
    v.append(&switch);
    let title = text(&i.improve, 26, 700, &["tafs-ink"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    v.append(&title);
    v.append(&text(&i.line, 15, 400, &["tafs-soft"]));
    let busy = page.conv.borrow().sending;
    for example in &i.examples {
        let b = gtk::Button::new();
        b.add_css_class("tafs-example");
        let l = text(example, 15, 400, &["tafs-ink"]);
        b.set_child(Some(&l));
        b.set_sensitive(!busy);
        let (p, words) = (Rc::downgrade(page), example.clone());
        b.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.send_now(&words);
            }
        });
        v.append(&b);
    }
    v.upcast()
}

/// The recipes on Coach's empty chat (`recipeRow`): each category's title, then each recipe's name
/// (`lead`) and line, as a raised row; a tap puts its words in the message box.
fn recipe_rows(page: &Rc<Page>, recipes: &tafs_core::recipes::Recipes, v: &gtk::Box) {
    let hint = page
        .w
        .line("coach.puts_words_message_box")
        .unwrap_or_default();
    for (category, list) in recipes.by_category() {
        let head = text(
            &tafs_core::words::upper(&category.title),
            12,
            600,
            &["tafs-dim"],
        );
        head.set_margin_top(6);
        head.set_accessible_role(gtk::AccessibleRole::Heading);
        v.append(&head);
        for recipe in list {
            let b = gtk::Button::new();
            b.add_css_class("tafs-recipe-row");
            let inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
            inner.append(&text(recipe.lead(), 15, 600, &["tafs-ink"]));
            if !recipe.line.is_empty() {
                inner.append(&text(&recipe.line, 13, 400, &["tafs-soft"]));
            }
            b.set_child(Some(&inner));
            b.update_property(&[gtk::accessible::Property::Description(&hint)]);
            let (p, say) = (Rc::downgrade(page), recipe.say.clone());
            b.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    p.set_draft(&say);
                }
            });
            v.append(&b);
        }
    }
}

/// `startSwitch` with New taf chosen, over a taf's page this person manages: "Improve {taf}"
/// turns this new conversation into one on that taf (`improveTaf`).
fn on_screen_switch(page: &Rc<Page>, id: &str, name: &str) -> gtk::Widget {
    let w = &page.w;
    let switch = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    switch.add_css_class("tafs-start-switch");
    switch.set_halign(gtk::Align::Start);
    switch.update_property(&[gtk::accessible::Property::Label(
        &w.line("coach.what_conversation_about").unwrap_or_default(),
    )]);
    let new_taf = gtk::Button::with_label(&w.line("home.new_taf").unwrap_or_default());
    new_taf.add_css_class("tafs-start-choice");
    new_taf.add_css_class("selected");
    switch.append(&new_taf);
    let words = w
        .get("coach.improve_taf", &[("taf", name)])
        .unwrap_or_default();
    let improve = gtk::Button::with_label(&words);
    // A long name is cut, and said whole under the pointer: it never widens Coach past the window.
    if let Some(label) = improve.child().and_downcast::<gtk::Label>() {
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    }
    improve.set_tooltip_text(Some(&words));
    improve.add_css_class("tafs-start-choice");
    improve.set_widget_name("coach.start.improve");
    {
        let (p, id, name) = (Rc::downgrade(page), id.to_string(), name.to_string());
        improve.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.conv.borrow_mut().improve(&id, &name);
                p.open_box();
                p.draw();
            }
        });
    }
    switch.append(&improve);
    switch.upcast()
}

fn draw_thread(page: &Rc<Page>, lines: &CoachLines, drawn: &Drawn) {
    let column = &page.column;
    if page.no_coach.get() {
        column.append(&intro(&page.w, page.talks_first.borrow().is_some()));
        return;
    }
    if let Some((title, line)) = &lines.starts {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 12);
        v.set_margin_top(16);
        // `startSwitch` over a taf's page: New taf chosen, and the taf on screen offered.
        if let Some((id, name)) = crate::coach_start::taf_on_screen() {
            v.append(&on_screen_switch(page, &id, &name));
        }
        // Board 7, Coach with no taf or one yet: room for more.
        if page.listed.borrow().len() <= 1 {
            v.append(&crate::illustrations::coach_first().leading());
        }
        v.append(&text(title, 26, 700, &["tafs-ink"]));
        v.append(&text(line, 15, 400, &["tafs-soft"]));
        // tafs cloud's recipes, by category (kiff/tafs#476): a tap puts the words in the box,
        // to edit and send; it never sends. Not on a conversation that improves a taf.
        if lines.improve.is_none() {
            if let Some(recipes) = RECIPES.with(|r| r.borrow().clone()) {
                recipe_rows(page, &recipes, &v);
            }
        }
        column.append(&v);
    }
    if let Some(i) = &lines.improve {
        column.append(&improving(page, i));
    }
    // Coach's answer streaming now: its work block, before the first item it recorded.
    let live_at = lines.live.as_ref().and_then(|(_, at)| *at);
    // Text first, then its card (`textBeforeCards`): while an answer is still revealed, the cards
    // after it wait, until the owner writes again.
    let mut holding = false;
    for (i, line) in lines.lines.iter().enumerate() {
        if let (Some((work, _)), true) = (&lines.live, live_at == Some(i)) {
            column.append(&crate::chat::live_work(work));
        }
        match line {
            Line::Owner { .. } => holding = false,
            Line::Card { .. } if holding => continue,
            Line::Coach {
                text: words,
                id,
                at,
                ..
            } if !page.stream_works.get() && *at > page.opened_at => {
                let whole = words.chars().count();
                // With animations off it shows whole at once, and holds nothing.
                let animates =
                    gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations());
                holding = animates
                    && page
                        .reveals
                        .borrow()
                        .get(id)
                        .is_none_or(|s| s.get().is_none_or(|n| n < whole));
            }
            _ => {}
        }
        let row: gtk::Widget = match line {
            Line::Day(said) => crate::chat::day(said),
            Line::Kickoff(note) => crate::chat::kickoff(note),
            Line::Owner {
                text: words,
                answered,
                files,
                at,
                ..
            } => {
                let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
                // Files sent alone have no words: their chips stand for the message.
                if !words.is_empty() || files.is_empty() {
                    v.append(&owner(words, answered.as_deref(), false));
                }
                if !files.is_empty() {
                    v.append(&crate::chat::message_files(
                        &page.w,
                        files,
                        at,
                        &page.attach,
                    ));
                }
                v.upcast()
            }
            Line::Coach {
                work,
                text: words,
                report,
                id,
                at,
                page_turn,
                ..
            } => {
                // A link in it asks when it came from a page Coach read; else it opens at once.
                let from = if *page_turn {
                    LinkFrom::PageTurn
                } else {
                    LinkFrom::Answer
                };
                // An answer that came with no stream after the page opened: revealed letter by
                // letter, once (`RevealingBubble`); every other as it is.
                let revealing = !page.stream_works.get() && *at > page.opened_at;
                let v = if revealing {
                    let shown = page
                        .reveals
                        .borrow_mut()
                        .entry(id.clone())
                        .or_default()
                        .clone();
                    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
                    if let Some(work) = work {
                        v.append(&crate::chat::work_summary(work));
                    }
                    // Whole, the cards it held are drawn.
                    let p = Rc::downgrade(page);
                    v.append(&crate::chat::revealed_answer_words(
                        &page.w,
                        words,
                        &shown,
                        Rc::new(move || {
                            if let Some(p) = p.upgrade() {
                                p.draw();
                            }
                        }),
                        from,
                    ));
                    v
                } else {
                    crate::chat::answer(&page.w, work.as_ref(), words, from)
                };
                // Its menu: Report this answer, where it can be reported.
                if let Some(r) = report {
                    page.reportable(&v, r);
                }
                v.upcast()
            }
            Line::Card { card_ref, card } => {
                let c = card_view(page, card_ref, card);
                crate::widgets::own_card(&c, &format!("card.{card_ref}"));
                c
            }
            Line::Drive {
                eyebrow: e,
                task,
                steps,
                none,
                ended,
            } => {
                let p = panel(false);
                p.append(&eyebrow_in(e, Tone::Amber));
                p.append(&text(task, 17, 600, &["tafs-ink"]));
                if let Some(n) = none {
                    p.append(&text(n, 14, 400, &["tafs-soft"]));
                }
                for step in steps {
                    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                    let dot = gtk::Box::new(gtk::Orientation::Vertical, 0);
                    dot.add_css_class("tafs-step-dot");
                    dot.set_size_request(5, 5);
                    dot.set_valign(gtk::Align::Start);
                    dot.set_margin_top(8);
                    row.append(&dot);
                    let l = text(step, 14, 400, &["tafs-ink"]);
                    l.set_hexpand(true);
                    row.append(&l);
                    p.append(&row);
                }
                p.append(&text(ended, 13, 400, &["tafs-soft"]));
                p.upcast()
            }
        };
        // When it was sent, small, under it.
        let row = match line {
            Line::Owner { sent, .. } => crate::chat::with_sent_time(row, sent, true),
            Line::Coach { sent, .. } => crate::chat::with_sent_time(row, sent, false),
            _ => row,
        };
        // What the pin can hold: the owner's message, by its id.
        if let Some((_, c)) = lines.pins.iter().find(|(at, _)| *at == i) {
            page.jump.row(&c.id, &row);
        }
        column.append(&row);
    }
    if let Some((title, said)) = &lines.away {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
        b.add_css_class("tafs-away");
        b.append(&text(title, 14, 600, &["tafs-ink"]));
        for s in said {
            b.append(&text(s, 13, 400, &["tafs-soft"]));
        }
        column.append(&b);
    }
    for said in &lines.coach_lines {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let arrow = text("↳", 11, 400, &["tafs-dim"]);
        arrow.set_valign(gtk::Align::Start);
        arrow.set_accessible_role(gtk::AccessibleRole::Presentation);
        h.append(&arrow);
        let l = text(said, 13, 400, &["tafs-soft"]);
        l.set_hexpand(true);
        h.append(&l);
        column.append(&h);
    }
    let busy = page.conv.borrow().sending;
    for u in &drawn.unsent {
        let row = unsent(page, u, busy);
        page.jump.row(&format!("u|{}", u.id), &row);
        column.append(&row);
    }
    // What Coach is doing and the steps it took, in one block under the owner's message, with
    // its answer streaming below it; the dots while nothing streams.
    match &lines.live {
        Some((work, None)) => column.append(&crate::chat::live_work(work)),
        Some(_) => {}
        None => {
            if let Some(answering) = &lines.thinking {
                column.append(&crate::chat::dots(answering));
            }
        }
    }
    match &lines.live_text {
        Some(words) => {
            let live = gtk::Box::new(gtk::Orientation::Vertical, 6);
            // Still being written, it can't be told from a page turn's yet: its links ask.
            live.append(&crate::chat::steady_answer_words(
                &page.w,
                words,
                &page.live_shown,
                LinkFrom::StillWriting,
            ));
            live.set_widget_name("live");
            column.append(&live);
        }
        // Nothing streams: the next answer starts from its first words.
        None => page.live_shown.set(None),
    }
    // How the last run ended: the owner stopped it, or it stopped part way, to try again.
    match &drawn.ended {
        Some(EndedLines::Stopped(stopped)) => {
            let h = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let m = symbol("media-playback-stop-symbolic", 13);
            m.add_css_class("tafs-dim");
            m.set_accessible_role(gtk::AccessibleRole::Presentation);
            h.append(&m);
            h.append(&text(stopped, 13, 400, &["tafs-dim"]));
            column.append(&h);
        }
        Some(EndedLines::Failed { line, retry }) => {
            let h = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            h.add_css_class("tafs-failed-run");
            let l = text(line, 14, 400, &["tafs-ink"]);
            l.set_hexpand(true);
            h.append(&l);
            // Only where tafs cloud says that sending it again is safe.
            if let Some(retry) = retry {
                let b = gtk::Button::with_label(retry);
                b.add_css_class("flat");
                b.set_sensitive(!busy);
                let pg = page.clone();
                b.connect_clicked(move |_| {
                    let pg = pg.clone();
                    pg.retry_run();
                });
                h.append(&b);
            }
            column.append(&h);
        }
        None => {}
    }
    for (i, (words, note)) in lines.steering.iter().enumerate() {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
        v.append(&owner(words, None, true));
        let n = text(note, 12, 400, &["tafs-dim"]);
        n.set_xalign(1.0);
        v.append(&n);
        page.jump.row(&format!("steer|{i}"), &v);
        column.append(&v);
    }
    // tafs cloud holds it, and sends it once Coach is done (`QueuedBubble`).
    if let Some((words, waits)) = &lines.queued {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let b = owner(words, None, false);
        b.add_css_class("tafs-unsent");
        v.append(&b);
        let n = text(waits, 13, 400, &["tafs-dim"]);
        n.set_xalign(1.0);
        v.append(&n);
        page.jump.row("queued", &v);
        column.append(&v);
    }
}

/// Coach before it's started (`introBefore`): board 9, "Coach mode", and, where Start would be,
/// why this computer can't: starting Coach is signed, so it's done on the phone. With tafs
/// cloud's talks-first start (`talks_first`), no wall: the box is there from the start
/// (design/coach-talks-first-mockup, frame 2), and its first Send starts Coach.
fn intro(w: &WordBook, talks_first: bool) -> gtk::Widget {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 14);
    v.set_margin_top(24);
    v.append(&crate::illustrations::coach_starting());
    v.append(&text(
        &w.line("coach.coach_mode").unwrap_or_default(),
        30,
        700,
        &["tafs-coach-text"],
    ));
    if talks_first {
        return v.upcast();
    }
    if let Ok(tafs_core::approval::Gate::NotReady(n)) =
        tafs_core::approval::gate(w, Mode::Kiff, tafs_core::approval::THIS_COMPUTER)
    {
        v.append(&crate::approval::not_ready(&n));
    }
    v.upcast()
}

/// The sample's Coach (`introBefore` over the sample, which has no Coach to start): board 9,
/// "Coach mode", what Coach does ("Name an app for your taf, …"), and Start, which only signed
/// in with KIFF can press (`.disabled(model.mode != .kiff)`).
pub fn sample_intro(w: &WordBook) -> gtk::Widget {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 14);
    v.set_margin_top(24);
    v.set_margin_start(24);
    v.set_margin_end(24);
    v.set_margin_bottom(24);
    v.append(&crate::illustrations::coach_starting());
    v.append(&text(
        &w.line("coach.coach_mode").unwrap_or_default(),
        30,
        700,
        &["tafs-coach-text"],
    ));
    let passcode = w.line("approval.your_passcode").unwrap_or_default();
    v.append(&text(
        &w.get(
            "coach.name_tool_taf_should_work",
            &[("biometry", &passcode)],
        )
        .unwrap_or_default(),
        16,
        400,
        &["tafs-soft"],
    ));
    let start = crate::widgets::primary(&w.line("coach.start").unwrap_or_default());
    start.set_sensitive(false);
    v.append(&start);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_child(Some(&v));
    crate::widgets::ground(&scroller);
    scroller.upcast()
}

/// An unsent message's menu (`contextMenu`), on a right click or a long press: Copy, the message
/// as it was written, and Delete, out of the thread.
pub(crate) fn unsent_menu(
    at: &gtk::Box,
    copy: &str,
    text: &str,
    delete: &str,
    discard: impl Fn() + 'static,
) {
    let (widget, words) = (at.clone(), text.to_owned());
    crate::chat::menu_on(
        at,
        vec![
            (
                copy.to_owned(),
                Rc::new(move || widget.clipboard().set_text(&words)) as Rc<dyn Fn()>,
            ),
            (delete.to_owned(), Rc::new(discard)),
        ],
    );
}

/// `UnsentBubble`: the words dimmed, "Not sent · why", then Edit and Retry; for a send refused
/// because the account is halted, Resume (its Halt screen) and Retry.
fn unsent(page: &Rc<Page>, u: &UnsentLines, busy: bool) -> gtk::Widget {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let b = owner(&u.words, None, false);
    b.add_css_class(if u.waits { "tafs-waits" } else { "tafs-unsent" });
    v.append(&crate::attach::with_files(
        b.upcast(),
        &u.files,
        !u.words.is_empty(),
    ));
    unsent_menu(&v, &u.copy, &u.text, &u.delete, {
        let (p, id) = (Rc::downgrade(page), u.id);
        move || {
            if let Some(p) = p.upgrade() {
                p.discard(id);
            }
        }
    });
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    h.set_halign(gtk::Align::End);
    let m = symbol(
        if u.resume.is_some() {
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
    if let Some(resume) = &u.resume {
        let b = link(resume, true);
        let open = page.open.clone();
        b.connect_clicked(move |_| open(Selection::HaltAll));
        row.append(&b);
    }
    if let Some(edit) = &u.edit {
        let b = link(edit, false);
        let p = Rc::downgrade(page);
        b.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.edit(id);
            }
        });
        row.append(&b);
    }
    let retry = link(&u.retry, u.resume.is_none());
    retry.set_visible(!u.waits);
    retry.set_sensitive(!busy);
    let p = Rc::downgrade(page);
    retry.connect_clicked(move |_| {
        if let Some(p) = p.upgrade() {
            p.retry(id);
        }
    });
    row.append(&retry);
    v.append(&row);
    v.upcast()
}

/// `StepMark`: done, failed, at work or to do.
fn plan_mark(step: &PlanStep) -> gtk::Widget {
    let mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mark.add_css_class("tafs-plan-mark");
    mark.set_halign(gtk::Align::Center);
    mark.set_valign(gtk::Align::Center);
    match step.status.as_str() {
        "done" | "failed" => {
            mark.add_css_class(&step.status);
            let i = symbol(
                if step.status == "done" {
                    "tafs-checkmark-symbolic"
                } else {
                    "window-close-symbolic"
                },
                9,
            );
            i.set_hexpand(true);
            mark.append(&i);
        }
        "active" => mark.add_css_class("active"),
        _ => mark.add_css_class("pending"),
    }
    mark.set_accessible_role(gtk::AccessibleRole::Img);
    mark.update_property(&[gtk::accessible::Property::Label(&step.mark_words)]);
    mark.upcast()
}

/// `SetupPlan`: pinned above the thread, folded to the step in progress until opened.
fn plan_panel(plan: &PlanLines) -> gtk::Box {
    let p = panel(false);
    let b = gtk::Button::new();
    b.add_css_class("tafs-plain");
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let now_mark = if plan.now.status.is_empty() {
        None
    } else {
        Some(plan_mark(&plan.now))
    };
    if let Some(m) = &now_mark {
        h.append(m);
    }
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_hexpand(true);
    v.append(&eyebrow(&plan.progress, false));
    let now = crate::widgets::one_line(&plan.now.label, 14, 600, &["tafs-ink"]);
    v.append(&now);
    h.append(&v);
    let chevron = symbol("go-down-symbolic", 12);
    chevron.add_css_class("tafs-dim");
    h.append(&chevron);
    b.set_child(Some(&h));
    b.update_property(&[gtk::accessible::Property::Description(&plan.shows)]);
    p.append(&b);
    let steps = gtk::Box::new(gtk::Orientation::Vertical, 8);
    for s in &plan.steps {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        row.append(&plan_mark(s));
        let l = text(
            &s.label,
            14,
            if s.status == "active" { 600 } else { 400 },
            &[if s.status == "pending" || s.status == "skipped" {
                "tafs-dim"
            } else {
                "tafs-ink"
            }],
        );
        if s.status == "skipped" {
            let attrs = l.attributes().unwrap_or_default();
            attrs.insert(gtk::pango::AttrInt::new_strikethrough(true));
            l.set_attributes(Some(&attrs));
        }
        row.append(&l);
        steps.append(&row);
    }
    steps.set_visible(false);
    p.append(&steps);
    let (shows, folds) = (plan.shows.clone(), plan.folds.clone());
    b.connect_clicked(move |b| {
        let open = !steps.is_visible();
        steps.set_visible(open);
        now.set_visible(!open);
        if let Some(m) = &now_mark {
            m.set_visible(!open);
        }
        chevron.set_icon_name(Some(if open {
            "go-up-symbolic"
        } else {
            "go-down-symbolic"
        }));
        b.update_property(&[gtk::accessible::Property::Description(if open {
            &folds
        } else {
            &shows
        })]);
    });
    p
}

/// `OutcomeLine`: an answered card in one line, its mark in its colour.
pub(crate) fn outcome(o: &Outcome) -> gtk::Box {
    outcome_with(o, &[])
}

/// `OutlineLine` with its `detail`: what was approved, the signed Card's lines under the line.
fn outcome_with(o: &Outcome, detail: &[String]) -> gtk::Box {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    h.add_css_class("tafs-outcome");
    let (icon, class) = match o.mark {
        // `checkmark.circle.fill`, `minus.circle.fill`, `arrow.down.circle.fill`.
        Mark::Check => ("tafs-check-circle-fill-symbolic", tone_class(o.tone)),
        Mark::Minus => ("tafs-minus-circle-fill-symbolic", tone_class(o.tone)),
        Mark::Below => ("tafs-down-circle-fill-symbolic", tone_class(o.tone)),
        // `xmark.circle.fill`, `clock.fill`, `questionmark.circle.fill`: a taf's chat's calls.
        Mark::Cross => ("tafs-xmark-circle-fill-symbolic", tone_class(o.tone)),
        Mark::Clock => ("tafs-clock-fill-symbolic", tone_class(o.tone)),
        Mark::Question => ("tafs-questionmark-circle-fill-symbolic", tone_class(o.tone)),
    };
    let m = symbol(icon, 14);
    m.add_css_class(class);
    m.set_valign(gtk::Align::Start);
    m.set_margin_top(1);
    h.append(&m);
    let l = text(&o.text, 14, 400, &["tafs-soft"]);
    if detail.is_empty() {
        l.set_hexpand(true);
        h.append(&l);
    } else {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
        v.set_hexpand(true);
        v.append(&l);
        for line in detail {
            let d = text(line, 12, 400, &["tafs-dim", "tafs-mono"]);
            v.append(&d);
        }
        h.append(&v);
    }
    if o.more {
        let c = symbol("go-down-symbolic", 11);
        c.add_css_class("tafs-dim");
        h.append(&c);
    }
    h
}

/// How wide the widest choice may be and still stand in a row: what Coach's side panel has for one.
const CHOICE_ROW: i32 = 300;

/// A question's choices, each with its lines: in a row that wraps, a line each, since a wrapping label can't tell the row its height.
/// With one that's wider than the side panel (a web address has no space to break at), they stand under each other and wrap: in the
/// row it made the whole chat wider than the window, and every line of it was cut off.
fn choice_rows(all: Vec<(gtk::Button, Vec<gtk::Label>)>) -> gtk::Widget {
    let wide = all.iter().any(|(_, lines)| {
        lines
            .iter()
            .any(|l| l.measure(gtk::Orientation::Horizontal, -1).1 > CHOICE_ROW)
    });
    if !wide {
        let row = crate::widgets::wrap_row(8);
        for (b, _) in &all {
            crate::widgets::in_row(&row, b);
        }
        return row.upcast();
    }
    let stack = gtk::Box::new(gtk::Orientation::Vertical, 8);
    for (b, lines) in &all {
        for l in lines {
            l.set_wrap(true);
        }
        stack.append(b);
    }
    stack.upcast()
}

fn card_view(page: &Rc<Page>, card_ref: &str, card: &Card) -> gtk::Widget {
    let open = &page.open;
    match card {
        Card::Notice {
            title,
            text: words,
            tone,
            card_title,
            rows,
        } => {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
            v.add_css_class("tafs-notice");
            match tone {
                Tone::No => v.add_css_class("no"),
                Tone::Amber => v.add_css_class("amber"),
                Tone::Ok => v.add_css_class("ok"),
                _ => {}
            }
            if let Some(t) = title {
                v.append(&text(t, 14, 600, &[tone_class(*tone)]));
            }
            v.append(&text(words, 14, 400, &["tafs-ink"]));
            // Served with KIFF's rows, the text is only the lead-in: KIFF's title, then each rule's
            // heading with KIFF's lines for its Cards, then the Cards under no rule. Every word is
            // KIFF's or the rule's, as on Android, the iPhone and the Mac.
            if let Some(t) = card_title {
                let head = text(t, 14, 600, &["tafs-ink"]);
                head.set_margin_top(6);
                head.set_widget_name("coach-notice-card-title");
                v.append(&head);
            }
            for group in rows {
                if let Some(t) = &group.title {
                    let rule = text(t, 14, 600, &["tafs-ink"]);
                    rule.set_margin_top(6);
                    rule.set_widget_name("coach-notice-rule-title");
                    v.append(&rule);
                }
                for line in group.rows.iter().flatten() {
                    let row = text(line, 14, 400, &["tafs-soft"]);
                    row.set_widget_name("coach-notice-row");
                    v.append(&row);
                }
            }
            v.upcast()
        }
        Card::Outcome(o) => outcome(o).upcast(),
        Card::Confirm {
            id,
            text: words,
            options,
            unseen,
            rows_digest,
        } => {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 8);
            v.append(&text(words, 15, 400, &["tafs-ink"]));
            // Rules not drawn above it: no Agree, why, and Try again, which reads the thread
            // again so Agree shows once the notice is there.
            if let Some(why) = unseen {
                v.append(&text(why, 14, 400, &["tafs-amber-text"]));
                let again =
                    gtk::Button::with_label(&page.w.line("common.try_again").unwrap_or_default());
                again.add_css_class("flat");
                again.set_halign(gtk::Align::Start);
                let p = Rc::downgrade(page);
                again.connect_clicked(move |b| {
                    if let Some(p) = p.upgrade() {
                        b.set_sensitive(false);
                        let b = b.clone();
                        glib::spawn_future_local(async move {
                            p.read_thread_now().await;
                            p.draw();
                            b.set_sensitive(true);
                        });
                    }
                });
                v.append(&again);
            }
            let mut row = Vec::new();
            // Coach at work doesn't stop a tap: the answer waits for it. Answered here, it's quiet.
            let answered = page.conv.borrow().is_answered(id);
            for (label, value) in options {
                let b = gtk::Button::with_label(label);
                b.add_css_class("tafs-capsule");
                b.set_sensitive(!answered);
                b.set_halign(gtk::Align::Start);
                let (p, id, value) = (Rc::downgrade(page), id.clone(), value.clone());
                // An Agree sends the digest of the rows drawn with this card, never rows read after.
                let digest = rows_digest
                    .clone()
                    .filter(|_| value == tafs_core::coach::Component::AGREE);
                b.connect_clicked(move |_| {
                    if let Some(p) = p.upgrade() {
                        p.answer_drawn(&id, Kind::Confirm, &value, digest.as_deref(), false);
                    }
                });
                let line = b.child().and_downcast::<gtk::Label>();
                row.push((b, line.into_iter().collect()));
            }
            v.append(&choice_rows(row));
            if let Some(n) = card_note(page, id) {
                v.append(&n);
            }
            v.upcast()
        }
        Card::Questions { .. } => questions_card(page, card_ref, card),
        Card::Approval(a) => approval(page, a),
        Card::SignIn(s) => sign_in(page, s),
        Card::Ended { line, again } => {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 8);
            v.append(&outcome(line));
            if let Some(again) = again {
                v.append(&ask_again(page, again));
            }
            v.upcast()
        }
        Card::Result(r) => result(page, r, open),
        Card::Drive {
            eyebrow: e,
            task,
            note,
            gate,
            not_now,
        } => {
            let p = card_panel(Tone::Amber);
            p.append(&eyebrow_in(e, Tone::Amber));
            p.append(&text(task, 20, 700, &["tafs-ink"]));
            p.append(&text(note, 14, 400, &["tafs-soft"]));
            p.append(&refuse_button(page, not_now));
            if let Some(g) = gate {
                p.append(&crate::approval::not_ready(g));
            }
            p.upcast()
        }
        Card::Title(t) => {
            let p = panel(false);
            p.append(&text(t, 15, 600, &["tafs-ink"]));
            p.upcast()
        }
        // A card of a kind this app can't draw (Android's `UnknownCard`): that it's there, and
        // when it stops waiting.
        Card::Unknown { text: t, by } => {
            let p = card_panel(Tone::Amber);
            p.set_widget_name("coach-unknown-card");
            p.append(&text(t, 14, 400, &["tafs-soft"]));
            if let Some(b) = by {
                p.append(&text(b, 14, 600, &["tafs-amber-text"]));
            }
            p.upcast()
        }
        Card::Knob(k) => knob_card(page, k),
        Card::AppEvent(e) => app_event_card(page, e),
        Card::AskTaf(l) => ask_taf_card(open, l),
    }
}

/// Coach hands the person's words to one of their tafs (`ask_taf`): the taf's name, the words, and
/// "Open in the taf's chat", which opens that taf on its chat with the words in its box, ahead of
/// what was typed there, and sends nothing. A taf the person may not use has no button; one the
/// account doesn't hold says so, in tafs cloud's words.
fn ask_taf_card(
    open: &Rc<dyn Fn(Selection)>,
    l: &tafs_core::coach_lines::AskTafLines,
) -> gtk::Widget {
    let p = card_panel(Tone::Dim);
    p.set_widget_name("coach-ask-taf-card");
    if let Some(name) = &l.name {
        p.append(&text(name, 14, 600, &["tafs-ink"]));
    }
    p.append(&text(&l.text, 14, 400, &["tafs-ink"]));
    if let Some(gone) = &l.gone {
        p.append(&text(gone, 13, 400, &["tafs-soft"]));
    }
    if let Some(o) = &l.open {
        let b = primary(&o.words);
        let (open, o, words) = (open.clone(), o.clone(), l.text.clone());
        b.connect_clicked(move |_| {
            crate::taf_chat::bring(&o.cloud, &words);
            crate::taf::open_on_chat(&o.cloud);
            open(Selection::Taf(o.key.clone()));
        });
        p.append(&b);
    }
    p.upcast()
}

/// `AppEventCard`: the dial's stop the card names, its label in amber, the taf by its own name and
/// the stop's words; then Not now, and the gate's line where Approve event would be, since an
/// event's approval is signed; or tafs cloud's own word for it, replaced, or still being read.
fn app_event_card(page: &Rc<Page>, e: &tafs_core::coach_lines::AppEventLines) -> gtk::Widget {
    use tafs_core::coach_lines::AppEventBody;
    let p = card_panel(Tone::Amber);
    if let Some(l) = &e.eyebrow {
        p.append(&eyebrow_in(l, Tone::Amber));
    }
    if let Some(t) = &e.taf {
        p.append(&text(t, 16, 700, &["tafs-ink"]));
    }
    if let Some(w) = &e.words {
        p.append(&text(w, 14, 400, &["tafs-ink"]));
    }
    match &e.body {
        AppEventBody::Reading => {
            let s = gtk::Spinner::new();
            s.start();
            s.set_halign(gtk::Align::Start);
            p.append(&s);
        }
        AppEventBody::Unread(u) => p.append(&dial_unread(page, u)),
        AppEventBody::Replaced(l) => p.append(&text(l, 14, 400, &["tafs-dim"])),
        AppEventBody::Stated(Some(l)) => p.append(&text(l, 13, 600, &["tafs-soft"])),
        AppEventBody::Stated(None) => {}
        AppEventBody::Asks { gate, not_now } => {
            p.append(&refuse_button(page, not_now));
            if let Some(g) = gate {
                p.append(&crate::approval::not_ready(g));
            }
        }
    }
    p.upcast()
}

/// Decline on a card of Coach's: the version ends, the card says so at once, and what the card is drawn from is read again.
fn decline(
    page: &Rc<Page>,
    no: &tafs_core::coach_lines::VersionYes,
    slot: &gtk::Box,
) -> gtk::Button {
    let taf = crate::versions::VersionsTaf {
        id: no.taf.clone(),
        name: no.name.clone(),
        chat: versions_chat(&page.source),
    };
    let done = {
        let (page, taf) = (Rc::downgrade(page), no.taf.clone());
        Rc::new(move |_| {
            let Some(p) = page.upgrade() else { return };
            let taf = taf.clone();
            glib::spawn_future_local(async move {
                p.read_versions(vec![taf]).await;
                p.draw();
            });
        })
    };
    crate::versions::decline_button(&page.w, taf, no.version, &no.words, slot, done)
}

/// A dial that couldn't be read: why, and Try again, which reads that taf's alone.
fn dial_unread(page: &Rc<Page>, u: &tafs_core::coach_lines::Unread) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    v.append(&text(&u.line, 14, 400, &["tafs-no"]));
    let again = outline(&u.again);
    again.set_halign(gtk::Align::Start);
    again.set_widget_name("coach.dial-again");
    let (page, taf) = (Rc::downgrade(page), u.taf.clone());
    again.connect_clicked(move |b| {
        let Some(p) = page.upgrade() else { return };
        b.set_sensitive(false);
        let taf = taf.clone();
        glib::spawn_future_local(async move {
            p.read_knobs(vec![taf]).await;
            p.draw();
        });
    });
    v.append(&again);
    v
}

/// `KnobDraftCard`: whose dial it is, then its rings in tafs cloud's words, each connection's
/// apart, under the ring's name in its colour; Change, which goes back to the message box, and
/// the gate's line where Confirm would be; or that it's live, replaced, or still being read.
fn knob_card(page: &Rc<Page>, k: &tafs_core::coach_lines::KnobLines) -> gtk::Widget {
    use tafs_core::coach_lines::KnobBody;
    let p = panel(false);
    if let Some(e) = &k.eyebrow {
        p.append(&eyebrow_in(e, Tone::Dim));
    }
    match &k.body {
        KnobBody::Live(l) => p.append(&text(l, 14, 400, &["tafs-ok"])),
        KnobBody::Replaced(l) | KnobBody::Declined(l) => p.append(&text(l, 14, 400, &["tafs-dim"])),
        KnobBody::Reading => {
            let s = gtk::Spinner::new();
            s.start();
            s.set_halign(gtk::Align::Center);
            p.append(&s);
        }
        KnobBody::Unread(u) => p.append(&dial_unread(page, u)),
        KnobBody::Draft { groups, words } => {
            for (name, rings) in groups {
                let g = gtk::Box::new(gtk::Orientation::Vertical, 6);
                if let Some(n) = name {
                    g.append(&text(n, 14, 600, &["tafs-ink"]));
                }
                for (ring, lines) in rings {
                    let r = gtk::Box::new(gtk::Orientation::Vertical, 2);
                    r.append(&text(ring, 11, 600, &["tafs-amber-text"]));
                    for l in lines {
                        r.append(&text(l, 14, 400, &["tafs-ink"]));
                    }
                    g.append(&r);
                }
                p.append(&g);
            }
            for l in words {
                p.append(&text(l, 15, 400, &["tafs-ink"]));
            }
        }
    }
    // They go on in a second row: in Hungarian the three are wider than Coach's panel, and the last one was cut off.
    let row = crate::widgets::wrap_row(8);
    if let Some(change) = &k.change {
        let b = outline(change);
        b.set_halign(gtk::Align::Start);
        let page = page.clone();
        b.connect_clicked(move |_| {
            page.composer.view.grab_focus();
        });
        crate::widgets::in_row(&row, &b);
        p.append(&row);
    }
    let slot = gtk::Box::new(gtk::Orientation::Vertical, 8);
    if let Some(yes) = &k.yes {
        let after: Rc<dyn Fn()> = {
            let (page, taf) = (Rc::downgrade(page), yes.taf.clone());
            Rc::new(move || {
                let Some(p) = page.upgrade() else { return };
                let taf = taf.clone();
                glib::spawn_future_local(async move {
                    p.read_knobs(vec![taf.clone()]).await;
                    p.read_versions(vec![taf]).await;
                    p.draw();
                });
            })
        };
        match crate::versions::yes_under_way(&page.w, &yes.taf, yes.version, after.clone()) {
            Some(asked) => slot.append(&asked),
            None => {
                let b = primary(&yes.words);
                b.set_hexpand(false);
                b.set_widget_name("coach.change-yes");
                let (w, slot, n) = (page.w.clone(), slot.clone(), yes.version);
                let taf = crate::versions::VersionsTaf {
                    id: yes.taf.clone(),
                    name: yes.name.clone(),
                    chat: versions_chat(&page.source),
                };
                b.connect_clicked(move |b| {
                    crate::versions::yes_on_card(
                        w.clone(),
                        taf.clone(),
                        n,
                        b,
                        &slot,
                        after.clone(),
                    );
                });
                crate::widgets::in_row(&row, &b);
            }
        }
    }
    if let Some(no) = &k.decline {
        crate::widgets::in_row(&row, &decline(page, no, &slot));
    }
    p.append(&slot);
    if let Some(g) = &k.gate {
        p.append(&crate::approval::not_ready(g));
    }
    if let Some(o) = &k.one_confirmation {
        p.append(&text(o, 12, 400, &["tafs-dim"]));
    }
    p.upcast()
}

/// tafs cloud's `wider` line, above where the buttons go (`WiderLine`): 14 medium, in the amber.
fn wider_line(words: &str) -> gtk::Label {
    let l = text(words, 14, 500, &["tafs-amber-text"]);
    l.set_widget_name("card.wider");
    l
}

/// The taf's Card on an approval: KIFF's draft, its title (or tafs cloud's words for the one
/// approved next) over its lines in monospace on the raised colour; or why it isn't drawn yet,
/// with Try again when KIFF wouldn't give it.
fn draft_shown(page: &Rc<Page>, d: &DraftShown) -> gtk::Widget {
    match d {
        DraftShown::Card {
            title,
            next_words,
            lines,
            kinds,
            draft,
            may_do,
            coach,
            version: _,
        } => {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
            v.add_css_class("tafs-card-words");
            v.set_widget_name("approval.card");
            if let Some(words) = next_words {
                let l = text(words, 13, 600, &["tafs-soft"]);
                l.set_widget_name("approval.card-next");
                v.append(&l);
            } else if let Some(t) = title {
                v.append(&crate::widgets::card_heading(t));
            }
            let tone = if next_words.is_some() {
                "tafs-dim"
            } else {
                "tafs-ink"
            };
            // KIFF's lines by category when the draft as shown carries them (with picks, the
            // preview's own), else its Cards' lines.
            if let Some(m) = may_do {
                let section = may_do_section(m);
                // What KIFF folds, and the tools by kind where it knows every one, on the same card before the yes.
                let by_kind = kinds.as_ref().filter(|k| k.all_known());
                if m.details.is_some() || by_kind.is_some() {
                    let by_kind = by_kind.map(|k| kinds_section(page, draft, k));
                    section.append(&may_do_details(&page.w, draft, m, by_kind));
                }
                if next_words.is_some() {
                    section.set_opacity(0.6);
                }
                v.append(&section);
            } else {
                for line in lines {
                    v.append(&text(line, 12, 400, &[tone, "tafs-mono"]));
                }
            }
            if let Some(k) = kinds {
                if may_do.is_none() || !k.all_known() {
                    v.append(&kinds_section(page, draft, k));
                }
            }
            if let Some(c) = coach {
                v.append(&coach_line(&page.w, c));
            }
            // Right above Approve: the one approval is the agreement.
            if let Some(m) = may_do {
                let l = text(&m.one_approval, 13, 400, &["tafs-soft"]);
                l.set_widget_name("may-do.one-approval");
                l.set_margin_top(10);
                if next_words.is_some() {
                    l.set_opacity(0.6);
                }
                v.append(&l);
            }
            v.upcast()
        }
        DraftShown::NotRead { id, why, try_again } => {
            let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
            v.append(&text(why, 13, 400, &["tafs-no"]));
            let b = gtk::Button::with_label(try_again);
            b.add_css_class("tafs-coach-link");
            b.add_css_class("small");
            b.set_halign(gtk::Align::Start);
            b.set_widget_name("approval.draft-try-again");
            let (p, id) = (Rc::downgrade(page), id.clone());
            b.connect_clicked(move |_| {
                if let Some(p) = p.upgrade() {
                    let p2 = p.clone();
                    let id = id.clone();
                    glib::spawn_future_local(async move {
                        p2.read_drafts(vec![id]).await;
                        p2.draw();
                    });
                }
            });
            v.append(&b);
            v.upcast()
        }
        DraftShown::Reading(words) => text(words, 13, 400, &["tafs-dim"]).upcast(),
    }
}

/// The taf's own Card for its page before the first yes: the same lines as the approval's, KIFF's
/// and never an example. None while it isn't read, or isn't the one approved now.
/// Whether a taf's own Card may get its page at all: never for a draft with no Card to issue. Its
/// first-taf rule is `first_yes::card`'s.
fn first_pages_shows(no_card: bool) -> bool {
    !no_card || tafs_core::first_pages::card(0, false, true).0
}

fn own_card(w: &WordBook, d: &DraftShown) -> Option<gtk::Widget> {
    let DraftShown::Card {
        title,
        next_words: None,
        lines,
        may_do,
        coach,
        ..
    } = d
    else {
        return None;
    };
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    v.add_css_class("tafs-card-words");
    v.set_widget_name("first.own-card");
    if let Some(t) = title {
        v.append(&crate::widgets::card_heading(t));
    }
    match may_do {
        Some(m) => v.append(&may_do_section(m)),
        None => {
            for line in lines {
                v.append(&text(line, 13, 400, &["tafs-ink", "tafs-mono"]));
            }
        }
    }
    if let Some(c) = coach {
        v.append(&coach_line(w, c));
    }
    Some(v.upcast())
}

/// Coach's own tools beside the job, the last box above Approve: KIFF's one line, and under Details each tool with what it
/// does and how often, in the card's own two groups. Every word is KIFF's or the shared words.
fn coach_line(w: &WordBook, c: &tafs_core::drafts::CoachOffer) -> gtk::Widget {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    v.set_widget_name("approval.coach");
    v.set_margin_top(10);
    let row = gtk::Box::new(gtk::Orientation::Vertical, 0);
    row.add_css_class("tafs-may-do-line");
    row.append(&text(&c.line, 14, 400, &["tafs-ink"]));
    v.append(&row);
    let inside = gtk::Box::new(gtk::Orientation::Vertical, 6);
    inside.set_margin_top(6);
    for (key, tone, tools) in [
        ("may_do.goes_ahead", "tafs-ok", &c.goes_ahead),
        ("may_do.asks_first", "tafs-amber-text", &c.asks_first),
    ] {
        if tools.is_empty() {
            continue;
        }
        let title = w.line(key).unwrap_or_default().to_uppercase();
        let title = text(&title, 11, 600, &[tone]);
        title.set_accessible_role(gtk::AccessibleRole::Heading);
        inside.append(&title);
        for t in tools {
            let one = gtk::Box::new(gtk::Orientation::Vertical, 2);
            one.add_css_class("tafs-may-do-line");
            one.append(&text(&t.name, 14, 600, &["tafs-ink"]));
            one.append(&text(&t.does, 13, 400, &["tafs-ink"]));
            if let Some(limit) = &t.limit {
                one.append(&text(limit, 12, 400, &["tafs-soft"]));
            }
            inside.append(&one);
        }
    }
    let e = crate::widgets::kept_fold(
        &format!("coach.{}", c.digest),
        &w.line("common.details").unwrap_or_default(),
    );
    e.set_widget_name("approval.coach.details");
    e.set_child(Some(&inside));
    v.append(&e);
    v.upcast()
}

/// What this taf may do for this job, as KIFF serves it on the draft (`lines`,
/// design/card-lines.md), drawn by design/card-lines-apple-mockup's frames: the groups in order,
/// each only with a line, its dot and title in its tone; each line in KIFF's words. Every word is
/// KIFF's or the shared words.
pub(crate) fn may_do_section(m: &tafs_core::coach_lines::MayDoShown) -> gtk::Box {
    use tafs_core::drafts::MayDoGroup;
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    v.set_widget_name("approval.may-do");
    let heading = text(&m.heading, 17, 600, &["tafs-ink"]);
    heading.set_accessible_role(gtk::AccessibleRole::Heading);
    v.append(&heading);
    for g in &m.groups {
        let (dot, tone) = match g.group {
            MayDoGroup::GoesAhead => ("ok", "tafs-ok"),
            MayDoGroup::AsksFirst => ("amber", "tafs-amber-text"),
            MayDoGroup::HandsToYou => ("blue", "tafs-blue"),
            MayDoGroup::Cant => ("no", "tafs-no"),
        };
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        head.set_margin_top(8);
        let d = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        d.add_css_class("tafs-may-do-dot");
        d.add_css_class(dot);
        d.set_valign(gtk::Align::Center);
        d.set_accessible_role(gtk::AccessibleRole::Presentation);
        head.append(&d);
        let title = text(&g.title.to_uppercase(), 11, 600, &[tone]);
        title.set_accessible_role(gtk::AccessibleRole::Heading);
        head.append(&title);
        v.append(&head);
        for line in &g.lines {
            let row = gtk::Box::new(gtk::Orientation::Vertical, 5);
            row.add_css_class("tafs-may-do-line");
            row.set_widget_name(&format!("may-do.{}.{}", g.group.id(), line.category));
            for part in &line.parts {
                row.append(&text(part, 14, 400, &["tafs-ink"]));
            }
            v.append(&row);
        }
    }
    v
}

/// Details of what a taf may do: the lines KIFF folds, word for word, then the tools by kind.
pub(crate) fn may_do_details(
    w: &WordBook,
    draft: &str,
    m: &tafs_core::coach_lines::MayDoShown,
    by_kind: Option<gtk::Widget>,
) -> gtk::Widget {
    let (label, lines) = match &m.details {
        Some((label, lines)) => (label.clone(), lines.as_slice()),
        None => (w.line("common.details").unwrap_or_default(), [].as_slice()),
    };
    let inside = gtk::Box::new(gtk::Orientation::Vertical, 6);
    inside.set_margin_top(6);
    for line in lines {
        inside.append(&text(line, 13, 400, &["tafs-soft"]));
    }
    if let Some(k) = by_kind {
        inside.append(&k);
    }
    let e = crate::widgets::kept_fold(&format!("may-do.{draft}"), &label);
    e.set_widget_name("may-do.details");
    e.set_margin_top(8);
    e.set_child(Some(&inside));
    e.upcast()
}

/// What this taf may do, by kind, under the Card being approved (`ToolKindsSection`): each kind
/// with how it runs, then its tools; a tool KIFF is sure of, guessed, or doesn't know is marked,
/// and the mark, pressed, says why in KIFF's terms. Nothing here changes the Card.
fn kinds_section(
    page: &Rc<Page>,
    draft: &str,
    k: &tafs_core::tool_kinds::KindLines,
) -> gtk::Widget {
    use tafs_core::tool_kinds::Sureness;
    let v = gtk::Box::new(gtk::Orientation::Vertical, 8);
    v.set_widget_name("approval.kinds");
    v.set_margin_top(6);
    v.append(&eyebrow(&k.heading, false));
    if let Some(n) = &k.unknown_count {
        v.append(&text(n, 12, 500, &["tafs-amber-text"]));
    }
    if let Some(why) = &k.refused {
        let l = text(why, 12, 400, &["tafs-no"]);
        l.set_widget_name("kinds.refused");
        v.append(&l);
    }
    for g in &k.groups {
        let group = gtk::Box::new(gtk::Orientation::Vertical, 4);
        group.append(&text(&g.heading, 13, 600, &["tafs-ink"]));
        // For an access gate: which calls ask or are closed, then what the tool's other calls
        // get, as KIFF serves them.
        for l in &g.lines {
            group.append(&text(l, 12, 400, &["tafs-soft"]));
        }
        for r in &g.rows {
            // The tool's name on its own line, its mark and "It only reads" under it: beside them, a
            // narrow Coach panel left the name a word a line.
            let line = gtk::Box::new(gtk::Orientation::Vertical, 2);
            line.set_widget_name(&format!("kinds.row.{}", r.action));
            let title = text(&r.title, 13, 400, &["tafs-ink"]);
            title.set_hexpand(true);
            line.append(&title);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.set_halign(gtk::Align::Start);
            let why = r.why.as_ref().map(|w| {
                let l = text(w, 12, 400, &["tafs-soft"]);
                l.set_visible(false);
                l
            });
            if let Some(mark) = &r.mark {
                let tone = match r.sureness {
                    Sureness::Known => "tafs-ok",
                    _ => "tafs-amber-text",
                };
                let b = gtk::Button::with_label(mark);
                b.add_css_class("flat");
                b.add_css_class(tone);
                if let Some(why) = &why {
                    let why = why.clone();
                    b.connect_clicked(move |_| why.set_visible(!why.is_visible()));
                }
                row.append(&b);
            }
            // "It only reads", said back before OK keeps it: KIFF's draft is then read with it
            // written in, and that is what's drawn and signed.
            if let Some((say, said)) = &r.say_reads {
                let b = gtk::Button::with_label(say);
                b.add_css_class("tafs-coach-link");
                b.add_css_class("small");
                b.set_widget_name(&format!("kinds.say_reads.{}", r.action));
                let (p, draft, action, said) = (
                    Rc::downgrade(page),
                    draft.to_string(),
                    r.action.clone(),
                    said.clone(),
                );
                b.connect_clicked(move |b| {
                    let Some(p) = p.upgrade() else { return };
                    let ask = adw::AlertDialog::new(None, Some(&said));
                    ask.add_response("cancel", &p.w.line("common.cancel").unwrap_or_default());
                    ask.add_response("ok", &p.w.line("common.ok").unwrap_or_default());
                    ask.set_default_response(Some("cancel"));
                    ask.set_close_response("cancel");
                    let (p, draft, action) = (p.clone(), draft.clone(), action.clone());
                    ask.connect_response(None, move |_, response| {
                        if response == "ok" {
                            p.say_reads(&draft, &action);
                        }
                    });
                    ask.present(Some(b));
                });
                row.append(&b);
            } else if let Some(back) = &r.take_back {
                // The drafted kind, picked again, takes it back.
                let b = gtk::Button::with_label(back);
                b.add_css_class("tafs-coach-link");
                b.add_css_class("small");
                b.set_widget_name(&format!("kinds.unsay_reads.{}", r.action));
                let (p, draft, action) = (Rc::downgrade(page), draft.to_string(), r.action.clone());
                b.connect_clicked(move |_| {
                    if let Some(p) = p.upgrade() {
                        p.say_reads(&draft, &action);
                    }
                });
                row.append(&b);
            }
            if row.first_child().is_some() {
                line.append(&row);
            }
            group.append(&line);
            if let Some(why) = why {
                group.append(&why);
            }
        }
        v.append(&group);
    }
    v.upcast()
}

/// `SetupShapePanel`: "Taking shape", the taf's name or the plan's title, then the plan with
/// each step's mark, and the Card KIFF drafted, dashed until it's confirmed.
fn shape_panel(into: &gtk::Box, l: &tafs_core::setup_shape::ShapeLines) {
    let head = gtk::Box::new(gtk::Orientation::Vertical, 6);
    head.append(&eyebrow(&l.eyebrow, false));
    if let Some(h) = &l.heading {
        head.append(&text(h, 26, 700, &["tafs-ink"]));
    }
    if let Some(e) = &l.empty {
        head.append(&text(e, 14, 400, &["tafs-soft"]));
    }
    into.append(&head);
    if let Some((progress, steps)) = &l.plan {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 10);
        v.append(&eyebrow(progress, false));
        for step in steps {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let m = plan_mark(&step.mark);
            m.set_valign(gtk::Align::Start);
            m.set_halign(gtk::Align::Start);
            m.set_hexpand(false);
            m.set_margin_top(1);
            row.append(&m);
            let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
            words.set_hexpand(true);
            let label = text(
                &step.mark.label,
                14,
                if step.strong { 600 } else { 400 },
                &[if step.dim { "tafs-dim" } else { "tafs-ink" }],
            );
            if step.struck {
                if let Some(attrs) = label.attributes() {
                    attrs.insert(gtk::pango::AttrInt::new_strikethrough(true));
                    label.set_attributes(Some(&attrs));
                }
            }
            words.append(&label);
            if let Some(n) = &step.needs_you {
                words.append(&text(n, 12, 600, &["tafs-amber-text"]));
            }
            row.append(&words);
            v.append(&row);
        }
        into.append(&v);
    }
    // The tools it connects, from planque's grants: each vendor, its state, its tools once
    // connected, planque's why when it failed; then that no taf sees the sign-ins.
    if let Some((title, rows, sealed)) = &l.tools {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 10);
        v.append(&eyebrow(title, false));
        for r in rows {
            let row = gtk::Box::new(gtk::Orientation::Vertical, 3);
            row.add_css_class("tafs-shape-card");
            let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let vendor = text(&r.vendor, 15, 600, &["tafs-ink"]);
            vendor.set_hexpand(true);
            head.append(&vendor);
            let class = match r.tone {
                "ok" => "tafs-ok",
                "no" => "tafs-no",
                _ => "tafs-amber-text",
            };
            head.append(&text(&r.status, 12, 600, &[class]));
            row.append(&head);
            if let Some(a) = &r.actions {
                row.append(&text(a, 12, 400, &["tafs-soft"]));
            }
            if let Some(why) = &r.why {
                row.append(&text(why, 12, 400, &["tafs-soft"]));
            }
            v.append(&row);
        }
        v.append(&text(sealed, 12, 400, &["tafs-dim"]));
        into.append(&v);
    }
    if let Some(card) = &l.card {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 10);
        v.append(&eyebrow(&card.eyebrow, false));
        let face = gtk::Box::new(gtk::Orientation::Vertical, 6);
        face.add_css_class("tafs-shape-card");
        if card.confirmed {
            face.add_css_class("confirmed");
        }
        face.append(&text(&card.title, 13, 600, &["tafs-ink", "tafs-mono"]));
        for line in &card.lines {
            face.append(&text(line, 12, 400, &["tafs-ink", "tafs-mono"]));
        }
        v.append(&face);
        if let Some(u) = &card.until {
            v.append(&text(u, 12, 400, &["tafs-dim"]));
        }
        into.append(&v);
    }
}

/// `SetupApproval`, read only.
fn approval(page: &Rc<Page>, a: &ApprovalLines) -> gtk::Widget {
    let p = card_panel(a.stroke);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let e = eyebrow_in(&a.eyebrow, a.eyebrow_tone);
    e.set_hexpand(true);
    head.append(&e);
    let fold = a.fold.as_ref().map(|f| {
        let b = gtk::Button::with_label(f);
        b.add_css_class("tafs-plain");
        b.add_css_class("tafs-dim");
        head.append(&b);
        b
    });
    p.append(&head);
    if let Some(done) = &a.done {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let m = symbol("emblem-ok-symbolic", 14);
        m.add_css_class("tafs-ok");
        h.append(&m);
        h.append(&text(done, 14, 600, &["tafs-ok"]));
        p.append(&h);
    }
    if let Some(t) = &a.title {
        p.append(&text(t, 17, 600, &["tafs-ink"]));
    }
    if let Some(t) = &a.text {
        p.append(&text(t, 15, 400, &["tafs-ink"]));
    }
    // planque's grant, once read: connected or signed in, in one line; else its request.
    if let Some(c) = &a.connected {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let m = symbol("emblem-ok-symbolic", 14);
        m.add_css_class("tafs-ok");
        h.append(&m);
        h.append(&text(c, 14, 600, &["tafs-ok"]));
        p.append(&h);
    }
    if let Some(r) = &a.request {
        p.append(&request_shown(page, r));
    }
    // Setup's reads asked again: what Setup's read Card may do, by kind, no pick offered here.
    if let Some(k) = &a.setup_reads {
        let s = kinds_section(page, "", k);
        s.set_widget_name("approval.setup-reads");
        p.append(&s);
    }
    // KIFF wouldn't give that preview: why, with Try again, as a draft read's.
    if let Some(n) = &a.setup_reads_not_read {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
        v.set_widget_name("approval.setup-reads-not-read");
        v.append(&text(&n.why, 13, 400, &["tafs-no"]));
        let b = gtk::Button::with_label(&n.try_again);
        b.add_css_class("tafs-coach-link");
        b.add_css_class("small");
        b.set_halign(gtk::Align::Start);
        b.set_widget_name("approval.setup-reads-try-again");
        let (pg, grant) = (Rc::downgrade(page), n.grant.clone());
        b.connect_clicked(move |_| {
            if let Some(pg) = pg.upgrade() {
                pg.conv.borrow_mut().read_setup_reads_again(&grant);
                // The reason goes at once, so the card says it's reading, not the old reason.
                pg.draw();
                glib::spawn_future_local(async move {
                    pg.read_setup_reads().await;
                });
            }
        });
        v.append(&b);
        p.append(&v);
    }
    // tafs cloud's words for the Card signed now: above it and outside its box, read before
    // Approve.
    if let Some(now) = &a.card_now {
        p.append(&text(now, 13, 400, &["tafs-soft"]));
    }
    // Not read: said once, where Approve will be, with one Try again that reads all of it.
    let one_line = reads_here(page) && a.one_line(&page.conv.borrow());
    if let Some(d) = a.draft.as_ref().filter(|_| !one_line) {
        p.append(&draft_shown(page, d));
        if let Some(own) =
            own_card(&page.w, d).filter(|_| OPEN_FIRST_CARD.with(|f| f.replace(false)))
        {
            let pg = page.clone();
            glib::idle_add_local_once(move || {
                if let Some(root) = pg.composer.view.root() {
                    let to = pg.clone();
                    crate::first_yes::picture_card(&pg.w, &root, own, move || {
                        to.composer.view.grab_focus();
                    });
                }
            });
        }
    }
    if let Some(next) = &a.card_next {
        p.append(&text(next, 13, 600, &["tafs-soft"]));
    }
    if let Some(w) = &a.wider {
        p.append(&wider_line(w));
    }
    if let Some(r) = &a.replaced {
        p.append(&text(r, 13, 400, &["tafs-soft"]));
    }
    if let Some(f) = &a.failed {
        p.append(&text(f, 14, 400, &["tafs-no"]));
    }
    // Declined here: tafs cloud says so once Coach goes on, which waits for every card of the step. Until then nothing on
    // this one can be pressed, and its phone isn't asked for what was just declined.
    let answered = a
        .decline
        .as_ref()
        .is_some_and(|d| page.conv.borrow().is_answered(&d.id));
    // The card's answers stand in one place: Approve with Decline beside it, on this computer's key or asked of the phone.
    let decline = a.decline.as_ref();
    if answered {
        if let Some(d) = decline {
            p.append(&crate::ask_phone::answers(
                None,
                Some(refuse_button(page, d)),
            ));
        }
    } else if let Some(asks) = card_ask(page, a) {
        p.append(&asks);
    } else if decline.is_some_and(|d| page.conv.borrow().approving.as_ref() == Some(&d.id)) {
        // Pressed, and on its way to the phone or the key: said in Approve's place, with no Decline beside it.
        let b = primary(&page.w.line("approval.approving").unwrap_or_default());
        b.set_widget_name("approval.approving");
        b.set_sensitive(false);
        p.append(&crate::ask_phone::answers(Some(b), None));
    } else if a.approve.is_none() {
        let (ask, gate, unread) = (a.phone_ask.as_ref(), a.gate.as_ref(), a.unread.as_ref());
        let failed = a.unread_failed;
        if !app_page(page, &p, a.tap.as_ref(), ask, gate, decline) {
            connection_ask(page, &p, ask, gate, unread, failed, decline);
        }
    }
    if let Some(approve) = a.approve.as_ref().filter(|_| !answered) {
        // The Card's step, on this computer's security key (`setup_approval`): its connection is
        // made, and the Card is what's left to approve. The connection's own approval stays the
        // phone's.
        let b = primary(&approve.words);
        b.set_widget_name(&format!("approval.card-step.{}", approve.id));
        let (pg, id) = (Rc::downgrade(page), approve.id.clone());
        let own = a.draft.clone();
        b.connect_clicked(move |b| {
            if let Some(pg) = pg.upgrade() {
                pg.first_card(&id, own.as_ref(), b.upcast_ref());
            }
        });
        let decline = decline.map(|d| refuse_button(page, d));
        p.append(&crate::ask_phone::answers(Some(b), decline));
    }
    let Some(folded) = &a.folded else {
        return p.upcast();
    };
    // Answered, or asked again below: its line, which opens the card; Fold puts it back.
    let stack = gtk::Stack::new();
    stack.set_vhomogeneous(false);
    stack.set_hhomogeneous(false);
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(200);
    let line = gtk::Button::new();
    line.add_css_class("tafs-outcome-button");
    line.set_child(Some(&outcome_with(folded, &a.signed_lines)));
    if let Some(hint) = &folded.hint {
        line.update_property(&[gtk::accessible::Property::Description(hint)]);
    }
    let closed = gtk::Box::new(gtk::Orientation::Vertical, 8);
    closed.append(&line);
    if let Some(again) = &a.ask_again {
        closed.append(&ask_again(page, again));
    }
    stack.add_named(&closed, Some("line"));
    stack.add_named(&p, Some("card"));
    stack.set_visible_child_name("line");
    {
        let stack = stack.clone();
        line.connect_clicked(move |_| stack.set_visible_child_name("card"));
    }
    if let Some(fold) = fold {
        let stack = stack.clone();
        fold.connect_clicked(move |_| stack.set_visible_child_name("line"));
    }
    stack.upcast()
}

/// An approval's request as planque has it: its words, its exact terms under Details (folded,
/// selectable), KIFF's words for its profile, and the digest line when it doesn't match.
fn request_shown(page: &Rc<Page>, r: &tafs_core::coach_lines::RequestShown) -> gtk::Widget {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 8);
    v.append(&text(&r.text, 15, 400, &["tafs-ink"]));
    if !r.terms.is_empty() {
        let terms = gtk::Label::new(Some(&r.terms.join("\n")));
        terms.set_xalign(0.0);
        terms.set_wrap(true);
        terms.set_selectable(true);
        terms.add_css_class("monospace");
        terms.add_css_class("tafs-dim");
        let e = crate::widgets::kept_fold(&format!("request.{}", r.terms.join("\n")), &r.details);
        e.set_child(Some(&terms));
        v.append(&e);
    }
    if let Some(profile) = &r.profile {
        let read = match &page.source {
            CoachSource::Cloud {
                kept, languages, ..
            } => Some((kept.token.clone(), languages.clone())),
            _ => None,
        };
        v.append(&crate::connections::profile_words_panel(
            page.w.clone(),
            read,
            profile,
        ));
    }
    if let Some(m) = &r.mismatch {
        v.append(&text(m, 13, 400, &["tafs-no"]));
    }
    v.upcast()
}

/// A card's refusal (Decline, Not now): an outline button that answers the card as data, as the
/// iPad's sits outside `ApprovalGate`. It grants nothing. The chat is read first: where a yes was given meanwhile, on a phone
/// perhaps, the card shows it and nothing is sent. A read that's late or fails holds no refusal back.
fn refuse_button(page: &Rc<Page>, r: &tafs_core::coach_lines::Refuse) -> gtk::Button {
    let b = outline(&r.words);
    b.set_halign(gtk::Align::Start);
    b.set_widget_name(&format!("card.refuse.{}", r.id));
    b.set_sensitive(!page.conv.borrow().is_answered(&r.id));
    let (p, r) = (Rc::downgrade(page), r.clone());
    b.connect_clicked(move |_| {
        if let Some(p) = p.upgrade() {
            p.refuse(&r.id, r.kind, r.answer);
        }
    });
    b
}

/// How long a refusal waits for the chat to be read before it goes.
const REFUSAL_READS_FOR: std::time::Duration = std::time::Duration::from_secs(4);

/// A card's refusal as the ask's place makes it, each time it's drawn.
fn beside(
    page: &Rc<Page>,
    r: Option<&tafs_core::coach_lines::Refuse>,
) -> crate::ask_phone::Decline {
    let (page, r) = (Rc::downgrade(page), r?.clone());
    Some(Rc::new(move || match page.upgrade() {
        Some(page) => refuse_button(&page, &r),
        None => outline(&r.words),
    }))
}

/// What a press on a Card's Approve is for.
#[allow(clippy::large_enum_variant)]
enum Tap {
    /// The Card as it was drawn when they pressed, and no other.
    Drawn(Option<DraftShown>),
    /// Signed on the phone already: tafs cloud is told, and nothing is signed.
    Signed,
}

/// The taf's own Card this computer can't sign: a session that may ask its phone asks it for exactly
/// the version drawn, in the gate's place.
fn card_ask(page: &Rc<Page>, a: &ApprovalLines) -> Option<gtk::Box> {
    // Where nothing is left to ask, the yes that the phone gave stands in its place until Coach goes on.
    let (id, (draft, version)) = match &a.card_on_phone {
        Some(s) => (s.id.clone(), (s.draft.clone(), s.version.clone())),
        None => {
            let id = a.decline.as_ref()?.id.clone();
            let yes = page.cards_yes(&id)?;
            (id, yes)
        }
    };
    let CoachSource::Cloud {
        kept, languages, ..
    } = &page.source
    else {
        return None;
    };
    if !crate::ask_phone::offers(Some(kept)) {
        return None;
    }
    let (p, own) = (Rc::downgrade(page), a.draft.clone());
    let tap = move || {
        if let Some(p) = p.upgrade() {
            let over = p.composer.view.clone().upcast::<gtk::Widget>();
            p.first_card(&id, own.as_ref(), &over);
        }
    };
    Some(crate::ask_phone::card_box(
        &page.w,
        crate::ask_phone::CardAsk {
            draft,
            version,
            decline: beside(page, a.decline.as_ref()),
            tap: Rc::new(tap),
        },
        languages.iter().map(|l| l.to_string()).collect(),
    ))
}

/// A connection's card this computer can't approve: a session that may ask its phone asks it for planque's approve (3.1)
/// in the gate's place, with the card's refusal beside it; any other keeps the gate's line, or, where what there is to
/// approve isn't read yet, says that ([`crate::ask_phone::reading_box`]).
fn connection_ask(
    page: &Rc<Page>,
    card: &gtk::Box,
    ask: Option<&tafs_core::coach_lines::GrantAsk>,
    gate: Option<&tafs_core::approval::NotReady>,
    unread: Option<&String>,
    failed: bool,
    refuse: Option<&tafs_core::coach_lines::Refuse>,
) {
    let stands = refuse
        .filter(|_| ask.is_none())
        .and_then(|r| page.phones_yes(&r.id));
    let asks = match (ask.or(stands.as_ref()), &page.source) {
        (
            Some(ask),
            CoachSource::Cloud {
                kept, languages, ..
            },
        ) if crate::ask_phone::offers(Some(kept)) => {
            let done: Rc<dyn Fn()> = {
                let p = Rc::downgrade(page);
                Rc::new(move || {
                    if let Some(p) = p.upgrade() {
                        p.read_grants();
                        glib::spawn_future_local(async move { p.read_thread_now().await });
                    }
                })
            };
            Some(crate::ask_phone::grant_box(
                &page.w,
                ask.clone(),
                beside(page, refuse),
                done,
                languages.iter().map(|l| l.to_string()).collect(),
            ))
        }
        _ => None,
    };
    if let Some(ask) = asks {
        return card.append(&ask);
    }
    match (gate, unread.filter(|_| reads_here(page))) {
        (_, Some(request)) => {
            let again: Rc<dyn Fn()> = {
                let (p, request) = (Rc::downgrade(page), request.clone());
                Rc::new(move || {
                    if let Some(p) = p.upgrade() {
                        // Its minute and its reads by itself begin again.
                        tafs_core::coach_lines::read_anew(&mut p.conv.borrow_mut(), &request);
                        p.unread.borrow_mut().remove(&request);
                        p.unread_since(&request);
                        p.mark_reads.set(0);
                        p.read_grants();
                        glib::spawn_future_local(async move {
                            p.read_thread_now().await;
                            p.draw();
                        });
                    }
                })
            };
            let why: Rc<dyn Fn() -> Option<String>> = {
                let (p, request) = (Rc::downgrade(page), request.clone());
                Rc::new(move || {
                    tafs_core::coach_lines::unread_why(&p.upgrade()?.conv.borrow(), &request)
                })
            };
            let since = page.unread_since(request);
            let reading = crate::ask_phone::reading_box(&page.w, since, failed, why, again);
            card.append(&reading);
        }
        (Some(g), None) => card.append(&crate::approval::not_ready(g)),
        (None, None) => {}
    }
    if let Some(r) = refuse {
        card.append(&crate::ask_phone::answers(
            None,
            Some(refuse_button(page, r)),
        ));
    }
}

/// A sign-in that a tap opens (`crate::app_page`), in the place where any other connection asks the phone, which stays its way
/// once a signature is wanted after all. False where this card gives no tap, or nobody is signed in.
fn app_page(
    page: &Rc<Page>,
    card: &gtk::Box,
    tap: Option<&tafs_core::sign_in_tap::Tap>,
    ask: Option<&tafs_core::coach_lines::GrantAsk>,
    gate: Option<&tafs_core::approval::NotReady>,
    refuse: Option<&tafs_core::coach_lines::Refuse>,
) -> bool {
    let (
        Some(tap),
        Some(r),
        CoachSource::Cloud {
            kept, languages, ..
        },
    ) = (tap, refuse, &page.source)
    else {
        return false;
    };
    let (taf, session) = {
        let c = page.conv.borrow();
        let shown = c.thread.components.iter().rev();
        let session = shown
            .filter(|s| s.component.id == r.id)
            .map(|s| s.session.clone())
            .next();
        match (c.setup.clone(), session) {
            (Some(taf), Some(session)) => (taf, session),
            _ => return false,
        }
    };
    let at = crate::app_page::At {
        tap: tap.clone(),
        taf,
        component: r.id.clone(),
        session,
        kept: (**kept).clone(),
        device: page.device.borrow().clone(),
        languages: languages.clone(),
    };
    let changed: Rc<dyn Fn()> = {
        let p = Rc::downgrade(page);
        Rc::new(move || {
            if let Some(p) = p.upgrade() {
                p.read_grants();
                glib::spawn_future_local(async move { p.read_thread_now().await });
            }
        })
    };
    let signed: Rc<dyn Fn(&gtk::Box)> = {
        let (p, ask, gate, r) = (Rc::downgrade(page), ask.cloned(), gate.cloned(), r.clone());
        Rc::new(move |b| {
            if let Some(p) = p.upgrade() {
                connection_ask(&p, b, ask.as_ref(), gate.as_ref(), None, false, Some(&r));
            }
        })
    };
    let signed_out: Rc<dyn Fn()> = {
        let p = Rc::downgrade(page);
        Rc::new(move || {
            if let Some(p) = p.upgrade() {
                p.signed_out();
            }
        })
    };
    let around = crate::app_page::Around {
        decline: beside(page, refuse),
        changed,
        signed,
        signed_out,
    };
    card.append(&crate::app_page::page_box(&page.w, at, around));
    true
}

/// Whether a card here says that its request is being read: from a session that may ask the phone.
fn reads_here(page: &Page) -> bool {
    matches!(&page.source, CoachSource::Cloud { kept, .. } if crate::ask_phone::offers(Some(kept)))
}

/// The server's button under a request that ended. It opens and connects nothing itself: Coach is asked, in the person's own words, and
/// a new card comes.
fn ask_again(page: &Rc<Page>, again: &tafs_core::coach::AskAgain) -> gtk::Button {
    let b = outline(&again.button);
    b.set_widget_name("card.ask-again");
    b.set_halign(gtk::Align::Start);
    let (pg, ask) = (Rc::downgrade(page), again.ask.clone());
    b.connect_clicked(move |b| {
        b.set_sensitive(false);
        if let Some(pg) = pg.upgrade() {
            pg.send_now(&ask);
        }
    });
    b
}

/// A vendor's sign-in: its words, the wider line, and, in its button's place, the ask of the phone, which approves the
/// connection and signs in there, or why this computer can't.
fn sign_in(page: &Rc<Page>, s: &SignInLines) -> gtk::Widget {
    let p = card_panel(s.stroke);
    p.append(&eyebrow_in(&s.eyebrow, s.eyebrow_tone));
    p.append(&text(&s.title, 20, 700, &["tafs-ink"]));
    if let Some(f) = &s.failed {
        p.append(&text(f, 14, 400, &["tafs-no"]));
    }
    p.append(&text(&s.note, 14, 400, &["tafs-soft"]));
    if let Some(w) = &s.wider {
        p.append(&wider_line(w));
    }
    let (ask, gate, unread) = (s.phone_ask.as_ref(), s.gate.as_ref(), s.unread.as_ref());
    let (failed, not_now) = (s.unread_failed, s.not_now.as_ref());
    if !app_page(page, &p, s.tap.as_ref(), ask, gate, not_now) {
        connection_ask(page, &p, ask, gate, unread, failed, not_now);
    }
    p.upcast()
}

/// Where a taf's versions are read from Coach: tafs cloud as Coach's session; none from a file
/// (a screenshot's versions come from `--versions`).
fn versions_chat(source: &CoachSource) -> crate::taf_chat::ChatSource {
    match source {
        CoachSource::Cloud {
            kept,
            languages,
            signed_out,
        } => crate::taf_chat::ChatSource::Cloud {
            token: kept.token.clone(),
            languages: languages.clone(),
            signed_out: signed_out.clone(),
        },
        _ => crate::taf_chat::ChatSource::None,
    }
}

/// A result: the taf set up, or its new version.
fn result(page: &Rc<Page>, r: &ResultLines, open: &Rc<dyn Fn(Selection)>) -> gtk::Widget {
    let p = card_panel(Tone::Ok);
    p.append(&eyebrow_in(&r.eyebrow, Tone::Ok));
    p.append(&text(&r.text, 15, 400, &["tafs-ink"]));
    if let Some(d) = &r.detail {
        p.append(&text(d, 13, 400, &["tafs-soft"]));
    }
    if let Some((words, choose)) = &r.plan_needed {
        p.append(&text(words, 14, 600, &["tafs-amber-text"]));
        let b = outline(choose);
        let open = open.clone();
        b.connect_clicked(move |_| open(Selection::Usage));
        p.append(&b);
    }
    if let Some((words, key)) = &r.open {
        let b = primary(words);
        let (open, key) = (open.clone(), key.clone());
        b.connect_clicked(move |_| open(Selection::Taf(key.clone())));
        p.append(&b);
    }
    for (words, tone) in &r.lines {
        p.append(&text(words, 13, 400, &[tone_class(*tone)]));
    }
    if let Some((words, key, name)) = &r.see_version {
        // Its Versions, pushed in Coach's panel as the iPad's; elsewhere, the taf's page with its
        // Versions open.
        let b = primary(words);
        b.set_widget_name("coach.see-version");
        let (open, key, name) = (open.clone(), key.clone(), name.clone());
        let (w, chat) = (page.w.clone(), versions_chat(&page.source));
        b.connect_clicked(move |b| {
            let taf = crate::versions::VersionsTaf {
                id: key.clone(),
                name: name.clone(),
                chat: chat.clone(),
            };
            if let Some(nav) = crate::coach_mode::coach_nav(b) {
                if crate::versions::push(w.clone(), taf, &nav) {
                    return;
                }
            }
            crate::versions::OPEN.with(|o| *o.borrow_mut() = Some("versions"));
            open(Selection::Taf(key.clone()));
        });
        p.append(&b);
    }
    if let Some(no) = &r.decline {
        let slot = gtk::Box::new(gtk::Orientation::Vertical, 8);
        slot.set_visible(false);
        p.append(&decline(page, no, &slot));
        p.append(&slot);
    }
    if let Some(preparing) = &r.preparing {
        // While the version is made: the button is there, dimmed.
        let b = primary(preparing);
        b.set_sensitive(false);
        p.append(&b);
    }
    p.upcast()
}

/// `CardNote`: why an answer didn't go, under its card.
fn card_note(page: &Page, id: &str) -> Option<gtk::Widget> {
    let note = page.conv.borrow().notes.get(id).cloned()?;
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let m = symbol("dialog-information-symbolic", 13);
    m.add_css_class("tafs-soft");
    m.set_valign(gtk::Align::Start);
    m.set_accessible_role(gtk::AccessibleRole::Presentation);
    h.append(&m);
    let l = text(&note, 13, 400, &["tafs-soft"]);
    l.set_hexpand(true);
    h.append(&l);
    Some(h.upcast())
}

/// `QuestionsCard` as it waits: each question's choices and Something else…, its own-answer
/// field, Send answers once each question has one, and Chat about this, which puts the card away
/// so the owner talks it through instead.
fn questions_card(page: &Rc<Page>, card_ref: &str, card: &Card) -> gtk::Widget {
    let Card::Questions {
        id,
        text: words,
        eyebrow: e,
        questions,
        asked,
        something_else,
        own_answer,
        send,
        chat_about,
        talking,
        show_again,
        ..
    } = card
    else {
        return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast();
    };
    let card_ref = card_ref.to_string();
    if page.chatting.borrow().contains(&card_ref) {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        h.append(&text(talking, 13, 400, &["tafs-soft"]));
        let again = gtk::Button::with_label(show_again);
        again.add_css_class("tafs-coach-link");
        again.add_css_class("small");
        let (p, r) = (Rc::downgrade(page), card_ref.clone());
        again.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.chatting.borrow_mut().remove(&r);
                p.draw();
            }
        });
        h.append(&again);
        return h.upcast();
    }
    let busy = page.conv.borrow().is_answered(id);
    let selection = page
        .selections
        .borrow()
        .get(&card_ref)
        .cloned()
        .unwrap_or_default();
    let p = panel(false);
    if let Some(t) = words {
        p.append(&text(t, 15, 400, &["tafs-ink"]));
    }
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let eb = eyebrow(e, false);
    eb.set_hexpand(true);
    h.append(&eb);
    let count_of = {
        let w = page.w.clone();
        let asked = asked.clone();
        move |s: &QuestionSelection| {
            tafs_core::coach_lines::answered_of(&w, s.answered(&asked), asked.len())
                .unwrap_or_default()
        }
    };
    let count = text(&count_of(&selection), 12, 400, &["tafs-mono", "tafs-dim"]);
    h.append(&count);
    p.append(&h);
    let send_button = primary(send);
    send_button.set_hexpand(false);
    crate::widgets::keeps_the_keyboard(&send_button, "questions.send");
    send_button.set_sensitive(!busy && selection.send(asked).is_some());
    // Typing in an own answer changes its count and Send at once, with no redraw.
    let typed: Rc<dyn Fn()> = {
        let (page, r, count, send_button, asked) = (
            Rc::downgrade(page),
            card_ref.clone(),
            count.clone(),
            send_button.clone(),
            asked.clone(),
        );
        Rc::new(move || {
            let Some(page) = page.upgrade() else { return };
            let s = page
                .selections
                .borrow()
                .get(&r)
                .cloned()
                .unwrap_or_default();
            count.set_label(&count_of(&s));
            send_button.set_sensitive(!busy && s.send(&asked).is_some());
        })
    };
    for (q, lines) in asked.iter().zip(questions) {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 10);
        v.append(&text(&lines.title, 16, 600, &["tafs-ink"]));
        let mut row = Vec::new();
        let own_open = selection.own_open.contains(&q.id);
        let choices = q
            .options
            .iter()
            .zip(&lines.options)
            .map(|(o, (label, detail))| {
                (
                    label.clone(),
                    detail.clone(),
                    Some(o.value.clone()),
                    selection.is_picked(q, &o.value),
                )
            })
            .chain(std::iter::once((
                something_else.clone(),
                None,
                None,
                own_open,
            )));
        for (label, detail, value, on) in choices {
            let b = gtk::Button::new();
            b.add_css_class("tafs-choice");
            if on {
                b.add_css_class("on");
            }
            let inner = gtk::Box::new(gtk::Orientation::Vertical, 2);
            let l = text(&label, 15, if on { 600 } else { 400 }, &[]);
            l.set_wrap(false);
            inner.append(&l);
            let mut lines = vec![l];
            if let Some(d) = &detail {
                let l = text(d, 12, 400, &["detail"]);
                l.set_wrap(false);
                inner.append(&l);
                lines.push(l);
            }
            b.set_child(Some(&inner));
            // The chat is drawn again at each choice: by its name the keyboard stays on it.
            let what = value.as_deref().unwrap_or("own");
            crate::widgets::keeps_the_keyboard(&b, &format!("choice.{}.{what}", q.id));
            b.set_sensitive(!busy);
            b.set_halign(gtk::Align::Start);
            b.update_state(&[gtk::accessible::State::Pressed(if on {
                gtk::AccessibleTristate::True
            } else {
                gtk::AccessibleTristate::False
            })]);
            let (pg, r, q) = (Rc::downgrade(page), card_ref.clone(), q.clone());
            b.connect_clicked(move |_| {
                let Some(pg) = pg.upgrade() else { return };
                {
                    let mut all = pg.selections.borrow_mut();
                    let s = all.entry(r.clone()).or_default();
                    match &value {
                        Some(v) => s.pick(&q, v),
                        None => {
                            s.toggle_own(&q);
                            if s.own_open.contains(&q.id) {
                                *pg.typing.borrow_mut() = Some((r.clone(), q.id.clone()));
                            }
                        }
                    }
                }
                pg.draw();
            });
            row.push((b, lines));
        }
        v.append(&choice_rows(row));
        if own_open {
            let entry = gtk::Entry::new();
            entry.add_css_class("tafs-own-answer");
            entry.set_placeholder_text(Some(own_answer));
            entry.update_property(&[gtk::accessible::Property::Label(&lines.own_answer_to)]);
            entry.set_text(selection.own.get(&q.id).map(String::as_str).unwrap_or(""));
            entry.set_sensitive(!busy);
            {
                let (pg, r, qid, typed) = (
                    Rc::downgrade(page),
                    card_ref.clone(),
                    q.id.clone(),
                    typed.clone(),
                );
                entry.connect_changed(move |e| {
                    let Some(pg) = pg.upgrade() else { return };
                    pg.selections
                        .borrow_mut()
                        .entry(r.clone())
                        .or_default()
                        .own
                        .insert(qid.clone(), e.text().to_string());
                    typed();
                });
            }
            let focus = gtk::EventControllerFocus::new();
            {
                let (pg, r, qid) = (Rc::downgrade(page), card_ref.clone(), q.id.clone());
                focus.connect_enter(move |_| {
                    if let Some(pg) = pg.upgrade() {
                        *pg.typing.borrow_mut() = Some((r.clone(), qid.clone()));
                    }
                });
            }
            {
                let (pg, r, qid) = (Rc::downgrade(page), card_ref.clone(), q.id.clone());
                focus.connect_leave(move |_| {
                    if let Some(pg) = pg.upgrade() {
                        let mut t = pg.typing.borrow_mut();
                        if t.as_ref() == Some(&(r.clone(), qid.clone())) {
                            *t = None;
                        }
                    }
                });
            }
            entry.add_controller(focus);
            // The field that had the keyboard before a redraw has it again.
            if page.typing.borrow().as_ref() == Some(&(card_ref.clone(), q.id.clone())) {
                let entry = entry.clone();
                glib::idle_add_local_once(move || {
                    entry.grab_focus();
                    entry.set_position(-1);
                });
            }
            v.append(&entry);
        }
        if let Some(n) = &lines.note {
            v.append(&text(n, 13, 400, &["tafs-soft"]));
        }
        p.append(&v);
    }
    let line = gtk::Separator::new(gtk::Orientation::Horizontal);
    line.add_css_class("tafs-line");
    p.append(&line);
    let row = crate::widgets::wrap_row(12);
    {
        let (pg, r, id, asked) = (
            Rc::downgrade(page),
            card_ref.clone(),
            id.clone(),
            asked.clone(),
        );
        send_button.connect_clicked(move |_| {
            let Some(pg) = pg.upgrade() else { return };
            let words = pg.selections.borrow().get(&r).and_then(|s| s.send(&asked));
            if let Some(words) = words {
                pg.answer(&id, Kind::Questions, &words);
            }
        });
    }
    crate::widgets::in_row(&row, &send_button);
    let chat = gtk::Button::new();
    chat.add_css_class("tafs-coach-link");
    crate::widgets::keeps_the_keyboard(&chat, "questions.chat-about");
    let ch = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let bubble = symbol("tafs-bubble-symbolic", 15);
    bubble.set_accessible_role(gtk::AccessibleRole::Presentation);
    ch.append(&bubble);
    ch.append(&gtk::Label::new(Some(chat_about)));
    chat.set_child(Some(&ch));
    chat.update_property(&[gtk::accessible::Property::Label(chat_about)]);
    {
        let (pg, r) = (Rc::downgrade(page), card_ref.clone());
        chat.connect_clicked(move |_| {
            if let Some(pg) = pg.upgrade() {
                pg.chatting.borrow_mut().insert(r.clone());
                pg.draw();
            }
        });
    }
    crate::widgets::in_row(&row, &chat);
    p.append(&row);
    if let Some(n) = card_note(page, id) {
        p.append(&n);
    }
    p.upcast()
}

/// Previous conversations' list, and Archived's, filled again on each change.
type Fill = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

fn refill(fill: &Fill) {
    let f = fill.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

impl Page {
    /// A read at tafs cloud as the session, off the main thread: the body of a 2xx. None for a
    /// screenshot, or a read that didn't go; a 401 signs out.
    async fn get(&self, path: String) -> Option<Vec<u8>> {
        let CoachSource::Cloud {
            kept, languages, ..
        } = self.source.clone()
        else {
            return None;
        };
        let a = gtk::gio::spawn_blocking(move || {
            crate::kiff::cloud(&kept.token, &languages, &path).ok()
        })
        .await
        .ok()
        .flatten()?;
        if a.status == 401 {
            self.signed_out();
            return None;
        }
        (200..300).contains(&a.status).then_some(a.body)
    }

    /// Forgets what was drawn and picked: another conversation is drawn from nothing.
    fn redraw_from_nothing(self: &Rc<Self>) {
        self.open_box();
        self.jump.reland();
        self.selections.borrow_mut().clear();
        self.chatting.borrow_mut().clear();
        *self.typing.borrow_mut() = None;
        *self.drawn.borrow_mut() = None;
        *self.polls.borrow_mut() = coach_send::polls();
        self.draw();
    }

    /// New conversation (`newConversation`): an empty chat, and the next message starts it. One
    /// that's empty already stays, and shows its top. The box gets the keyboard.
    fn new_conversation(self: &Rc<Self>) {
        if self.conv.borrow().is_empty() {
            self.scroller.vadjustment().set_value(0.0);
        } else {
            self.conv.borrow_mut().new_chat();
            self.redraw_from_nothing();
        }
        self.composer.view.grab_focus();
    }

    /// One of Coach's chats reopened (`openSetupChat`): shown alone, and messages go on in it.
    fn open_chat(self: &Rc<Self>, session: &str) {
        if matches!(self.source, CoachSource::File { .. }) {
            return;
        }
        self.conv.borrow_mut().open_chat(session);
        self.redraw_from_nothing();
        let p = self.clone();
        glib::spawn_future_local(async move { p.load_thread().await });
    }

    /// `SetupChatsList`: Coach's chats, newest first, each by what the owner asked; one opens it,
    /// Archive takes it out of the list once confirmed, and Archived lists the ones put away.
    fn previous(self: &Rc<Self>) {
        let Some(window) = self.root.root() else {
            return;
        };
        let w = self.w.clone();
        let l = |k: &str| w.line(k).unwrap_or_default();
        let dialog = adw::Dialog::new();
        dialog.set_content_width(520);
        dialog.set_content_height(560);
        let nav = adw::NavigationView::new();
        dialog.set_child(Some(&nav));
        let note: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let fill: Fill = Rc::new(RefCell::new(None));
        let archived = self.archived_page(&dialog);
        let fill_now: Rc<dyn Fn()> = {
            let (p, list, note, dialog, nav, w) = (
                Rc::downgrade(self),
                list.clone(),
                note.clone(),
                dialog.downgrade(),
                nav.downgrade(),
                w.clone(),
            );
            let fill = Rc::downgrade(&fill);
            Rc::new(move || {
                let (Some(p), Some(dialog), Some(nav)) =
                    (p.upgrade(), dialog.upgrade(), nav.upgrade())
                else {
                    return;
                };
                while let Some(c) = list.first_child() {
                    list.remove(&c);
                }
                if let Some(n) = note.borrow().as_ref() {
                    list.append(&text(n, 13, 400, &["tafs-no"]));
                }
                let rows = {
                    let c = p.conv.borrow();
                    let shown = if c.fresh { None } else { c.chat.clone() };
                    tafs_core::coach_lines::chat_rows(&w, &c.chats, shown.as_deref())
                        .unwrap_or_default()
                };
                if rows.is_empty() {
                    let none = text(
                        &w.line("coach.chats.none").unwrap_or_default(),
                        14,
                        400,
                        &["tafs-dim"],
                    );
                    none.set_xalign(0.5);
                    none.set_margin_top(24);
                    none.set_margin_bottom(24);
                    list.append(&none);
                }
                for row in rows {
                    let h = chat_row(&row);
                    {
                        let (p, dialog, session) =
                            (Rc::downgrade(&p), dialog.downgrade(), row.session.clone());
                        h.0.connect_clicked(move |_| {
                            if let Some(d) = dialog.upgrade() {
                                d.close();
                            }
                            if let Some(p) = p.upgrade() {
                                p.open_chat(&session);
                            }
                        });
                    }
                    let archive =
                        gtk::Button::with_label(&w.line("coach.chats.archive").unwrap_or_default());
                    archive.add_css_class("tafs-unsent-act");
                    archive.set_valign(gtk::Align::Center);
                    {
                        let (p, dialog, session, note, fill) = (
                            Rc::downgrade(&p),
                            dialog.downgrade(),
                            row.session.clone(),
                            note.clone(),
                            fill.clone(),
                        );
                        archive.connect_clicked(move |_| {
                            let (Some(p), Some(dialog)) = (p.upgrade(), dialog.upgrade()) else {
                                return;
                            };
                            let fill = fill.upgrade();
                            p.ask_archive(&dialog, &session, note.clone(), fill);
                        });
                    }
                    h.1.append(&archive);
                    let gone: Rc<dyn Fn(&str)> = Rc::new(|_: &str| {});
                    if let Some(delete) =
                        p.delete_button(&dialog, &row.session, note.clone(), fill.upgrade(), gone)
                    {
                        h.1.append(&delete);
                        // `--page coach-delete`: the first chat's question, for its screenshot.
                        if OPEN_DELETE.with(|o| o.replace(false)) {
                            let d = delete.clone();
                            glib::idle_add_local_once(move || d.emit_clicked());
                        }
                    }
                    list.append(&h.1);
                }
                let to_archived = gtk::Button::new();
                to_archived.add_css_class("tafs-chat-row");
                let a = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                let icon = symbol("tafs-archive-symbolic", 16);
                icon.add_css_class("tafs-ink");
                icon.set_accessible_role(gtk::AccessibleRole::Presentation);
                a.append(&icon);
                a.append(&text(
                    &w.line("coach.chats.archived").unwrap_or_default(),
                    15,
                    400,
                    &["tafs-ink"],
                ));
                to_archived.set_child(Some(&a));
                let archived = archived.clone();
                let nav = nav.downgrade();
                to_archived.connect_clicked(move |_| {
                    if let Some(nav) = nav.upgrade() {
                        nav.push(&archived);
                    }
                });
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                line.add_css_class("tafs-chat-line");
                to_archived.set_hexpand(true);
                line.append(&to_archived);
                list.append(&line);
            })
        };
        *fill.borrow_mut() = Some(fill_now.clone());
        fill_now();
        // W11, "From your watch": under the chats, once tafs cloud lists the days.
        let both = gtk::Box::new(gtk::Orientation::Vertical, 8);
        both.append(&list);
        let watch = gtk::Box::new(gtk::Orientation::Vertical, 8);
        both.append(&watch);
        nav.add(&sheet_page(
            &l("coach.chats.previous"),
            &both,
            &dialog,
            &l("record.filter.done"),
        ));
        self.watch_days(&dialog, &nav, &watch);
        // The list's filler lives as long as the sheet.
        let keep = fill.clone();
        dialog.connect_closed(move |_| {
            keep.borrow_mut().take();
        });
        dialog.present(Some(&window));
        // `.task { loadSetupChats() }`: read again as it opens.
        let p = self.clone();
        glib::spawn_future_local(async move {
            let Some(setup) = p.conv.borrow().setup.clone() else {
                return;
            };
            let Some(chats) = p.read_chats(coach::chats_path(&setup)).await else {
                return;
            };
            p.conv.borrow_mut().chats = chats;
            refill(&fill);
        });
    }

    /// W11, "From your watch" (`WatchDaysSection`): the days the person asked from their watch, newest first, each with
    /// how many; none drawn when tafs cloud has none or its switch is off (404). Each opens that day (`WatchDayView`).
    fn watch_days(
        self: &Rc<Self>,
        dialog: &adw::Dialog,
        nav: &adw::NavigationView,
        into: &gtk::Box,
    ) {
        use tafs_core::watch_days;
        let (p, dialog, nav, into) = (
            Rc::downgrade(self),
            dialog.downgrade(),
            nav.downgrade(),
            into.clone(),
        );
        glib::spawn_future_local(async move {
            let Some(page) = p.upgrade() else {
                return;
            };
            let body = match WATCH_FILE.with(|f| f.borrow().clone()) {
                Some(path) => read_watch_file(&path, None),
                None => page.get(watch_days::DAYS_PATH.to_string()).await,
            };
            let days = body.map(|b| watch_days::read_days(&b)).unwrap_or_default();
            if days.days.is_empty() {
                return;
            }
            let w = page.w.clone();
            into.append(&crate::widgets::eyebrow(
                &w.line("coach.chats.from_your_watch").unwrap_or_default(),
                false,
            ));
            let now = chrono::Utc::now();
            for d in &days.days {
                let title =
                    watch_days::title(&w, &d.date, days.today.as_deref(), now).unwrap_or_default();
                let b = gtk::Button::new();
                b.add_css_class("tafs-chat-row");
                let r = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                r.append(&text("⌚", 15, 400, &["tafs-ink"]));
                let t = text(&title, 15, 400, &["tafs-ink"]);
                t.set_hexpand(true);
                r.append(&t);
                r.append(&text(
                    &tafs_core::locale::number(d.count, 0, w.language()),
                    13,
                    400,
                    &["tafs-dim"],
                ));
                b.set_child(Some(&r));
                let (p, dialog, nav, date) =
                    (p.clone(), dialog.clone(), nav.clone(), d.date.clone());
                b.connect_clicked(move |_| {
                    let (Some(p), Some(dialog), Some(nav)) =
                        (p.upgrade(), dialog.upgrade(), nav.upgrade())
                    else {
                        return;
                    };
                    nav.push(&p.watch_day(&dialog, &date, &title));
                });
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                line.add_css_class("tafs-chat-line");
                b.set_hexpand(true);
                line.append(&b);
                into.append(&line);
                // `--page coach-watch-day`: the first day opens, for its screenshot.
                if OPEN_WATCH_DAY.with(|o| o.replace(false)) {
                    b.emit_clicked();
                }
            }
        });
    }

    /// One day from the watch (`WatchDayView`), oldest first: each thing said, labelled as sent from the watch with its
    /// time in the account's zone, then the taf that took it and what came of it. Read only; nothing of it is kept.
    fn watch_day(
        self: &Rc<Self>,
        dialog: &adw::Dialog,
        date: &str,
        title: &str,
    ) -> adw::NavigationPage {
        use tafs_core::watch_days;
        let w = self.w.clone();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
        let spin = gtk::Spinner::new();
        spin.start();
        list.append(&spin);
        let page = sheet_page(
            title,
            &list,
            dialog,
            &w.line("record.filter.done").unwrap_or_default(),
        );
        let (p, list2, date) = (Rc::downgrade(self), list.clone(), date.to_string());
        glib::spawn_future_local(async move {
            let Some(p) = p.upgrade() else {
                return;
            };
            let body = match WATCH_FILE.with(|f| f.borrow().clone()) {
                Some(path) => read_watch_file(&path, Some(&date)),
                None => p.get(watch_days::day_path(&date)).await,
            };
            while let Some(c) = list2.first_child() {
                list2.remove(&c);
            }
            let w = p.w.clone();
            let Some(body) = body else {
                list2.append(&text(
                    &w.get(
                        "coach.conversation_not_loaded",
                        &[("why", &w.line("error.offline").unwrap_or_default())],
                    )
                    .unwrap_or_default(),
                    14,
                    400,
                    &["tafs-no"],
                ));
                return;
            };
            for turn in watch_days::read_turns(&body) {
                let v = crate::widgets::panel(false);
                if turn.reply_to.is_some() {
                    v.set_margin_start(16);
                }
                let mut head = w
                    .line("coach.chats.sent_from_your_watch")
                    .unwrap_or_default();
                if let Some(at) = &turn.said_at {
                    head = format!(
                        "{head} · {}",
                        tafs_core::account_time::short_time(w.language(), at)
                    );
                }
                v.append(&text(&head, 12, 400, &["tafs-dim"]));
                let said = text(&turn.said, 15, 400, &["tafs-ink"]);
                said.set_selectable(true);
                v.append(&said);
                let out = match &turn.taf {
                    Some(t) => format!("{} · {}", t.name, turn.outcome()),
                    None => turn.outcome().to_string(),
                };
                v.append(&text(&out, 13, 400, &["tafs-dim"]));
                list2.append(&v);
            }
        });
        page
    }

    /// Archive's question, then the archive (`archiveSetupChat`): the one shown gives way to a new
    /// conversation; refused, why is said in the list.
    fn ask_archive(
        self: &Rc<Self>,
        dialog: &adw::Dialog,
        session: &str,
        note: Rc<RefCell<Option<String>>>,
        fill: Option<Fill>,
    ) {
        let l = |k: &str| self.w.line(k).unwrap_or_default();
        let ask = adw::AlertDialog::new(
            Some(&l("coach.chats.archive_title")),
            Some(&l("coach.chats.archive_body")),
        );
        ask.add_response("cancel", &l("common.cancel"));
        ask.add_response("archive", &l("coach.chats.archive"));
        ask.set_default_response(Some("cancel"));
        ask.set_close_response("cancel");
        let (p, session) = (self.clone(), session.to_string());
        ask.connect_response(None, move |_, response| {
            if response != "archive" {
                return;
            }
            let (p, session, note, fill) = (p.clone(), session.clone(), note.clone(), fill.clone());
            glib::spawn_future_local(async move {
                *note.borrow_mut() = None;
                let Some(setup) = p.conv.borrow().setup.clone() else {
                    return;
                };
                let why = match p
                    .post(coach_send::archive_path(&setup, &session), b"{}".to_vec())
                    .await
                {
                    None => return,
                    Some(Ok(a)) if a.status == 401 => return p.signed_out(),
                    Some(Ok(a)) if (200..300).contains(&a.status) => {
                        match coach_send::archived(&a.body) {
                            Some(_) => None,
                            None => {
                                Some(tafs_core::signin::plain_words(&p.w, 200).unwrap_or_default())
                            }
                        }
                    }
                    Some(Ok(a)) => Some(
                        Refusal::read(a.status, &a.body)
                            .words(&p.w)
                            .unwrap_or_default(),
                    ),
                    Some(Err(why)) => Some(why),
                };
                match why {
                    None => {
                        if p.conv.borrow_mut().archived(&session) {
                            p.redraw_from_nothing();
                        }
                    }
                    Some(why) => {
                        *note.borrow_mut() = Some(
                            p.w.get("taf.not_archived", &[("why", &why)])
                                .or_else(|_| p.w.line("coach.not_archived_try_again"))
                                .unwrap_or(why),
                        );
                    }
                }
                if let Some(f) = fill {
                    refill(&f);
                }
            });
        });
        ask.present(Some(dialog));
    }

    /// `ArchivedSetupChats`: the chats put away, read as it opens; one opens it, Put back returns it
    /// to the list.
    fn archived_page(self: &Rc<Self>, dialog: &adw::Dialog) -> adw::NavigationPage {
        let w = self.w.clone();
        let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let chats: Rc<RefCell<Vec<coach::Chat>>> = Rc::new(RefCell::new(Vec::new()));
        let note: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let fill: Fill = Rc::new(RefCell::new(None));
        let fill_now: Rc<dyn Fn()> = {
            let (p, list, chats, note, dialog, w) = (
                Rc::downgrade(self),
                list.clone(),
                chats.clone(),
                note.clone(),
                dialog.downgrade(),
                w.clone(),
            );
            let fill = Rc::downgrade(&fill);
            Rc::new(move || {
                let Some(p) = p.upgrade() else { return };
                while let Some(c) = list.first_child() {
                    list.remove(&c);
                }
                if let Some(n) = note.borrow().as_ref() {
                    list.append(&text(n, 13, 400, &["tafs-no"]));
                }
                let rows = tafs_core::coach_lines::chat_rows(&w, &chats.borrow(), None)
                    .unwrap_or_default();
                if rows.is_empty() {
                    let none = text(
                        &w.line("coach.chats.nothing_archived").unwrap_or_default(),
                        14,
                        400,
                        &["tafs-dim"],
                    );
                    none.set_xalign(0.5);
                    none.set_margin_top(24);
                    list.append(&none);
                }
                for row in rows {
                    let h = chat_row(&row);
                    {
                        let (p, dialog, session) =
                            (Rc::downgrade(&p), dialog.clone(), row.session.clone());
                        h.0.connect_clicked(move |_| {
                            if let Some(d) = dialog.upgrade() {
                                d.close();
                            }
                            if let Some(p) = p.upgrade() {
                                p.open_chat(&session);
                            }
                        });
                    }
                    let back = gtk::Button::with_label(
                        &w.line("coach.chats.put_back").unwrap_or_default(),
                    );
                    back.add_css_class("tafs-unsent-act");
                    back.set_valign(gtk::Align::Center);
                    {
                        let (p, session, chats, note, fill) = (
                            Rc::downgrade(&p),
                            row.session.clone(),
                            chats.clone(),
                            note.clone(),
                            fill.clone(),
                        );
                        back.connect_clicked(move |_| {
                            let Some(p) = p.upgrade() else { return };
                            let (session, chats, note, fill) =
                                (session.clone(), chats.clone(), note.clone(), fill.clone());
                            glib::spawn_future_local(async move {
                                *note.borrow_mut() = None;
                                let Some(setup) = p.conv.borrow().setup.clone() else {
                                    return;
                                };
                                let why = match p
                                    .post(
                                        coach_send::unarchive_path(&setup, &session),
                                        b"{}".to_vec(),
                                    )
                                    .await
                                {
                                    None => return,
                                    Some(Ok(a)) if a.status == 401 => return p.signed_out(),
                                    Some(Ok(a)) if (200..300).contains(&a.status) => {
                                        match coach_send::archived(&a.body) {
                                            Some(_) => None,
                                            None => Some(
                                                tafs_core::signin::plain_words(&p.w, 200)
                                                    .unwrap_or_default(),
                                            ),
                                        }
                                    }
                                    Some(Ok(a)) => Some(
                                        Refusal::read(a.status, &a.body)
                                            .words(&p.w)
                                            .unwrap_or_default(),
                                    ),
                                    Some(Err(why)) => Some(why),
                                };
                                match why {
                                    None => {
                                        chats.borrow_mut().retain(|c| c.session != session);
                                        // Back in the list: Previous conversations reads it again.
                                        if let Some(read) = p
                                            .get(coach::chats_path(&setup))
                                            .await
                                            .and_then(|b| coach::chats(&b))
                                        {
                                            p.conv.borrow_mut().chats = read;
                                        }
                                    }
                                    Some(why) => {
                                        *note.borrow_mut() = Some(
                                            p.w.get("taf.not_put_back", &[("why", &why)])
                                                .or_else(|_| {
                                                    p.w.line("coach.not_put_back_try_again")
                                                })
                                                .unwrap_or(why),
                                        );
                                    }
                                }
                                if let Some(f) = fill.upgrade() {
                                    refill(&f);
                                }
                            });
                        });
                    }
                    h.1.append(&back);
                    let gone: Rc<dyn Fn(&str)> = {
                        let chats = chats.clone();
                        Rc::new(move |s: &str| chats.borrow_mut().retain(|c| c.session != s))
                    };
                    if let Some(delete) = dialog.upgrade().and_then(|d| {
                        p.delete_button(&d, &row.session, note.clone(), fill.upgrade(), gone)
                    }) {
                        h.1.append(&delete);
                    }
                    list.append(&h.1);
                }
            })
        };
        *fill.borrow_mut() = Some(fill_now.clone());
        fill_now();
        let title = w.line("coach.chats.archived").unwrap_or_default();
        let page = sheet_page(
            &title,
            &list,
            dialog,
            &w.line("record.filter.done").unwrap_or_default(),
        );
        // Read each time it's shown (`.task { loadArchivedSetupChats() }`).
        let (p, chats, fill2) = (Rc::downgrade(self), chats.clone(), fill.clone());
        page.connect_showing(move |_| {
            let Some(p) = p.upgrade() else { return };
            let (chats, fill) = (chats.clone(), fill2.clone());
            glib::spawn_future_local(async move {
                let Some(setup) = p.conv.borrow().setup.clone() else {
                    return;
                };
                if let Some(read) = p.read_chats(coach_send::archived_path(&setup)).await {
                    *chats.borrow_mut() = read;
                    refill(&fill);
                }
            });
        });
        // The page holds its own list's filler until it goes.
        let keep = fill.clone();
        page.connect_destroy(move |_| {
            keep.borrow_mut().take();
        });
        page
    }
}

/// A chat in a list: the button that opens it (its title in two lines at most and when it last
/// changed), in a row that takes its act at the end.
fn chat_row(row: &tafs_core::coach_lines::ChatRow) -> (gtk::Button, gtk::Box) {
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    h.add_css_class("tafs-chat-line");
    if row.shown {
        h.add_css_class("shown");
    }
    let b = gtk::Button::new();
    b.add_css_class("tafs-chat-row");
    b.set_hexpand(true);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let t = text(&row.title, 15, 400, &["tafs-ink"]);
    t.set_lines(2);
    t.set_ellipsize(gtk::pango::EllipsizeMode::End);
    v.append(&t);
    v.append(&text(&row.when, 12, 400, &["tafs-dim"]));
    b.set_child(Some(&v));
    h.append(&b);
    (b, h)
}

/// A sheet's page: its title in the bar with Done, and its list.
fn sheet_page(
    title: &str,
    list: &gtk::Box,
    dialog: &adw::Dialog,
    done: &str,
) -> adw::NavigationPage {
    list.set_margin_start(16);
    list.set_margin_end(16);
    list.set_margin_top(8);
    list.set_margin_bottom(16);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(list));
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(false);
    let d = gtk::Button::with_label(done);
    d.add_css_class("tafs-unsent-act");
    d.add_css_class("strong");
    // In Coach's blue, as Coach's own sheets are on the iPad.
    d.add_css_class("tafs-coach-tint");
    d.set_margin_end(8);
    let dialog = dialog.downgrade();
    d.connect_clicked(move |_| {
        if let Some(dialog) = dialog.upgrade() {
            dialog.close();
        }
    });
    header.pack_end(&d);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroller));
    crate::widgets::ground(&toolbar);
    adw::NavigationPage::new(&toolbar, title)
}

thread_local! {
    /// `--watch-days <file>` (the screenshots): tafs cloud's two answers, `days` and each day's `turns` by date, read in
    /// place of tafs cloud. Nothing is sent.
    pub static WATCH_FILE: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
    /// `--page coach-watch-day`: the first watch day opens once drawn.
    pub static OPEN_WATCH_DAY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// `--page coach-first-card`: the first Card drawn opens its own page.
    pub static OPEN_FIRST_CARD: Cell<bool> = const { Cell::new(false) };
    /// `--page coach-delete`: Previous conversations opens on its first chat's Delete question.
    pub static OPEN_DELETE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The screenshots' answer: `days` for the list, else `turns`'s for `date`.
fn read_watch_file(path: &std::path::Path, date: Option<&str>) -> Option<Vec<u8>> {
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let a = match date {
        None => v["days"].clone(),
        Some(d) => v["turns"][d].clone(),
    };
    (!a.is_null())
        .then(|| serde_json::to_vec(&a).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    /// A shop's web address among Coach's choices, met by hand on a signed file: in the side panel the whole chat was wider than
    /// the window, and each line of it was cut off.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn a_choice_with_a_long_web_address_never_widens_the_chat() {
        use gtk::prelude::*;
        let all = |labels: &[&str]| {
            super::choice_rows(
                labels
                    .iter()
                    .map(|s| {
                        let l = crate::widgets::text(s, 15, 400, &[]);
                        l.set_wrap(false);
                        let b = gtk::Button::new();
                        b.set_child(Some(&l));
                        (b, vec![l])
                    })
                    .collect(),
            )
        };
        let least = |w: &gtk::Widget| w.measure(gtk::Orientation::Horizontal, -1).0;
        let long = all(&[
            "a-shop-with-a-very-long-name-and-no-space-in-it.shops.example.com",
            "Something else…",
        ]);
        assert!(least(&long) <= super::CHOICE_ROW, "{}", least(&long));
        // Both stand there, under each other, and the long one is as tall as its lines.
        let (first, second) = (long.first_child().unwrap(), long.last_child().unwrap());
        assert_ne!(first, second);
        let tall = |w: &gtk::Widget| w.measure(gtk::Orientation::Vertical, super::CHOICE_ROW).0;
        assert!(tall(&first) > tall(&second));
        // Short ones stay in a row.
        assert!(all(&["Blue", "Green"]).is::<gtk::FlowBox>());
        assert!(!long.is::<gtk::FlowBox>());
        // Coach's questions and its yes or no are both drawn by it.
        let code = include_str!("coach.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        assert_eq!(code.matches("v.append(&choice_rows(row));").count(), 2);
    }

    /// A change's card in a language of long words: its last button, Decline, was cut off at the panel's edge.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn a_changes_buttons_go_on_in_a_second_row() {
        use gtk::prelude::*;
        let row = crate::widgets::wrap_row(8);
        let all: Vec<_> = ["Módosítás", "Megerősítés a telefonodon", "Elutasítás most"]
            .iter()
            .map(|s| gtk::Button::with_label(s))
            .collect();
        for b in &all {
            crate::widgets::in_row(&row, b);
            assert!(!b.parent().unwrap().is_focusable());
        }
        let wide = |b: &gtk::Button| b.measure(gtk::Orientation::Horizontal, -1).0;
        let (sum, widest) = (
            all.iter().map(wide).sum::<i32>(),
            all.iter().map(wide).max().unwrap(),
        );
        // It asks for no more than its widest button, and is taller where they don't fit beside each other.
        assert!(row.measure(gtk::Orientation::Horizontal, -1).0 < sum);
        let tall = |w: i32| row.measure(gtk::Orientation::Vertical, w).0;
        assert!(tall(widest + 20) > tall(sum + 100));
        // The card's three are each put in that row.
        let code = include_str!("coach.rs")
            .split("mod tests {")
            .next()
            .unwrap();
        let card = code.split("\nfn knob_card(").nth(1).unwrap();
        let card = card.split("\n}\n").next().unwrap();
        assert!(card.contains("let row = crate::widgets::wrap_row(8);"));
        assert_eq!(card.matches("in_row(&row, &").count(), 3);
        assert!(!card.contains("row.append("));
    }

    /// Attack: Enter pressed twice. The first says yes on one card, the chat is drawn again, and the second says yes to another
    /// thing: every card's Approve had one and the same name, and the keyboard was brought back by it. Or Enter on a question's
    /// choice loses the keyboard, met by hand on v1.2.47.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn a_second_enter_never_presses_another_cards_yes_nor_the_same_one_again() {
        use crate::widgets::{back_to, keeps_the_keyboard, let_go, own_card};
        use gtk::prelude::*;
        let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let window = gtk::Window::new();
        window.set_child(Some(&column));
        window.present();
        let button = |name: &str| {
            let b = gtk::Button::with_label(name);
            b.set_widget_name(name);
            b
        };
        // Two cards that wait, each with its yes by the same name, a button with none, and a question's answers.
        let draw = |cards: &[&str]| {
            while let Some(c) = column.first_child() {
                column.remove(&c);
            }
            for name in cards {
                let card = gtk::Box::new(gtk::Orientation::Vertical, 4);
                card.append(&button("approval.on-phone"));
                card.append(&gtk::Button::with_label("nameless"));
                let answer = gtk::Button::with_label("answer");
                keeps_the_keyboard(&answer, "choice.q1.yes");
                card.append(&answer);
                own_card(&card, name);
                column.append(&card);
            }
        };
        let on = |card: usize, button: i32| {
            let card = column.observe_children().item(card as u32).unwrap();
            let card = card.downcast::<gtk::Widget>().unwrap();
            card.observe_children()
                .item(button as u32)
                .and_downcast::<gtk::Button>()
                .unwrap()
        };
        let at = || gtk::prelude::RootExt::focus(&window);
        let name = || at().map(|w| w.widget_name().to_string());
        for pressed in [0, 1] {
            // Its yes, or a button with no name: the keyboard is on that card, and on no button.
            draw(&["card.a", "card.b"]);
            assert!(on(0, pressed).grab_focus());
            let held = let_go(&column).unwrap();
            assert!(at().is_none());
            draw(&["card.a", "card.b"]);
            back_to(&column, &held);
            assert_eq!(name().as_deref(), Some("card.a"));
            assert!(at().unwrap().downcast_ref::<gtk::Button>().is_none());
            // Tab goes on to the card's own first button.
            window.child_focus(gtk::DirectionType::TabForward);
            assert!(at().unwrap().parent().unwrap().widget_name() == "card.a");
            // The card is gone after its yes: nowhere, and never on the other one's.
            assert!(on(0, pressed).grab_focus());
            let held = let_go(&column).unwrap();
            draw(&["card.b"]);
            back_to(&column, &held);
            assert_eq!(name(), None);
        }
        // An answer keeps it, on its own card alone.
        draw(&["card.a", "card.b"]);
        assert!(on(1, 2).grab_focus());
        let held = let_go(&column).unwrap();
        draw(&["card.a", "card.b"]);
        back_to(&column, &held);
        assert_eq!(at(), Some(on(1, 2).upcast()));
        window.close();
    }

    /// The buttons that the keyboard may come back to, each by name, in the whole app: none says yes, buys or deletes. And each
    /// chat brings it back in this one way.
    #[test]
    fn only_an_answers_buttons_keep_the_keyboard() {
        let mut keep = vec![];
        for (file, s) in [
            ("coach", include_str!("coach.rs")),
            ("taf_chat", include_str!("taf_chat.rs")),
            ("needs_you", include_str!("needs_you.rs")),
            ("ask_phone", include_str!("ask_phone.rs")),
            ("knocks", include_str!("knocks.rs")),
            ("versions", include_str!("versions.rs")),
        ] {
            let s = &s[..s.find("\nmod tests {").unwrap_or(s.len())];
            let calls = s.split("keeps_the_keyboard(").skip(1);
            keep.extend(calls.map(|c| {
                let name = c.split('"').nth(1).unwrap();
                format!("{file} {name}")
            }));
        }
        assert_eq!(
            keep,
            [
                "coach questions.send",
                "coach choice.{}.{what}",
                "coach questions.chat-about"
            ]
        );
        for s in [include_str!("coach.rs"), include_str!("taf_chat.rs")] {
            let s = &s[..s.find("\nmod tests {").unwrap()];
            let let_go = s.find("let_go(&self.column)").unwrap();
            let empties = s.find("column.remove(&child)").unwrap();
            let back = s.find("back_to(&self.column, &held);").unwrap();
            assert!(let_go < empties && empties < back);
        }
    }

    /// Attack: Tab stops once at nothing before a row whose first button rests, as Send does until every question has its answer.
    /// Met by hand on v1.2.47, between "Chat about this" and the choices.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn tab_stops_at_buttons_alone() {
        use gtk::prelude::*;
        let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let choice = |s: &str| {
            let b = gtk::Button::new();
            let l = gtk::Label::new(Some(s));
            b.set_child(Some(&l));
            b.set_widget_name(s);
            (b, vec![l])
        };
        for all in [
            vec![choice("one"), choice("two"), choice("three")],
            vec![choice(&"wide ".repeat(30)), choice("last")],
        ] {
            column.append(&super::choice_rows(all));
        }
        let row = crate::widgets::wrap_row(12);
        let (send, chat) = (choice("send").0, choice("chat").0);
        send.set_sensitive(false);
        crate::widgets::in_row(&row, &send);
        crate::widgets::in_row(&row, &chat);
        column.append(&row);
        let window = gtk::Window::new();
        window.set_child(Some(&column));
        window.present();
        let from = std::time::Instant::now();
        while from.elapsed().as_secs() < 5 && chat.width() == 0 {
            gtk::glib::MainContext::default().iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(chat.grab_focus());
        let mut walked = vec![];
        for _ in 0..5 {
            window.child_focus(gtk::DirectionType::TabBackward);
            let on = gtk::prelude::RootExt::focus(&window);
            walked.push(on.map_or("nothing".into(), |w| w.widget_name().trim().to_string()));
        }
        window.close();
        let wide = "wide ".repeat(30);
        assert_eq!(walked, ["last", wide.trim(), "three", "two", "one"]);
    }

    /// Attack: Tab passes a card's answers by, so nobody without a mouse can say yes or no; or it stands still for good before
    /// a button that rests.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn tab_goes_from_answer_to_answer_and_out_of_the_row() {
        use gtk::prelude::*;
        let button = |s: &str| gtk::Button::with_label(s);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let (before, after) = (button("before"), button("after"));
        let row = crate::widgets::wrap_row(8);
        let all = ["first", "rests", "third", "hidden"].map(button);
        for b in &all {
            crate::widgets::in_row(&row, b);
        }
        all[1].set_sensitive(false);
        all[3].set_visible(false);
        column.append(&before);
        column.append(&row);
        column.append(&after);
        let window = gtk::Window::new();
        window.set_child(Some(&column));
        window.present();
        // Tab goes by where each stands, so the window has to have laid them out.
        let turn = || {
            let from = std::time::Instant::now();
            let there = |b: &gtk::Button| b.width() > 0 || !b.get_visible();
            while from.elapsed().as_secs() < 5 && !all.iter().all(there) {
                gtk::glib::MainContext::default().iteration(false);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(all.iter().all(there), "the window never laid them out");
        };
        turn();
        let at = || {
            let on = gtk::prelude::RootExt::focus(&window);
            let on = on.and_downcast::<gtk::Button>();
            on.and_then(|b| b.label()).unwrap_or_default().to_string()
        };
        let walk = |to: gtk::DirectionType, steps: usize| -> Vec<String> {
            (0..steps)
                .map(|_| {
                    window.child_focus(to);
                    at()
                })
                .collect()
        };
        assert!(before.grab_focus());
        assert_eq!(
            walk(gtk::DirectionType::TabForward, 3),
            ["first", "third", "after"]
        );
        assert_eq!(
            walk(gtk::DirectionType::TabBackward, 3),
            ["third", "first", "before"]
        );
        // One that wakes up, or is shown, is met in its turn.
        all[1].set_sensitive(true);
        all[3].set_visible(true);
        turn();
        assert_eq!(
            walk(gtk::DirectionType::TabForward, 5),
            ["first", "rests", "third", "hidden", "after"]
        );
        // A question's choices stand in the same row.
        let choices = super::choice_rows(
            ["Blue", "Green"]
                .map(|s| {
                    let l = gtk::Label::new(Some(s));
                    let b = gtk::Button::new();
                    b.set_child(Some(&l));
                    (b, vec![l])
                })
                .to_vec(),
        );
        assert!(choices.can_focus());
        assert!(choices.first_child().unwrap().has_css_class("tafs-place"));
        window.destroy();
    }

    /// The other rows of answers, each by the one row that wraps: on a version, a version being tried, in Needs you and in the brief.
    #[test]
    fn every_row_of_answers_is_the_one_that_wraps() {
        for (page, name, rows, buttons) in [
            (include_str!("versions.rs"), "buttons", 3, 4),
            (include_str!("needs_you.rs"), "row", 4, 6),
            (include_str!("brief.rs"), "row", 1, 2),
        ] {
            let page = page.split("mod tests").next().unwrap();
            let row = format!("let {name} = crate::widgets::wrap_row(");
            assert_eq!(page.matches(&row).count(), rows, "{name}");
            let put = format!("crate::widgets::in_row(&{name}, ");
            assert_eq!(page.matches(&put).count(), buttons, "{name}");
        }
        // None is put in past it, a question's choices among them: Tab would stop at the place, or stand still there.
        for page in [
            src(),
            include_str!("versions.rs"),
            include_str!("needs_you.rs"),
        ] {
            assert!(!page.contains("row.insert(") && !page.contains("buttons.insert("));
        }
        let look = include_str!("style.rs");
        assert!(look.contains("flowboxchild.tafs-place { padding: 0;"));
    }

    fn src() -> &'static str {
        let s = include_str!("coach.rs");
        &s[..s.find("\n#[cfg(test)]\nmod tests").unwrap()]
    }

    fn body_of<'a>(s: &'a str, start: &str) -> &'a str {
        let f = &s[s.find(start).unwrap()..];
        &f[..f.find("\n    }\n").unwrap()]
    }

    /// Coach asks for a grant while its page is open: planque's grants are read again for it, once,
    /// so its card says what it asks without being closed and opened.
    /// Attack: the phone said yes, the computer hasn't read it yet, and Decline sends a no to what was approved.
    #[test]
    fn a_no_reads_the_chat_first_and_none_is_held_back_by_a_read() {
        let this = include_str!("coach.rs");
        let refuse = &this[this.find("\nfn refuse_button(").unwrap()..];
        assert!(
            refuse[..refuse.find("\n}\n").unwrap()].contains("p.refuse(&r.id, r.kind, r.answer);")
        );
        let send = &this[this.find("\n    fn answer_drawn(").unwrap()..];
        let send = &send[..send.find("\n    }\n").unwrap()];
        // Built for its card first, then the chat is read, then it goes or is taken back.
        let at = |what: &str| send.find(what).unwrap_or_else(|| panic!("{what}"));
        let steps = [
            "c.answer_drawn(id, kind, words, rows_digest)",
            "if refuses {",
            "p.read_thread_now().await",
            "future_with_timeout(REFUSAL_READS_FOR, read)",
            "c.generation == generation && c.refusal_is_late(&send)",
            "p.yes_stands(&send.id)",
            "p.conv.borrow_mut().answer_not_taken(&send, None);\n                    return p.draw();",
            "p.post(path, body).await",
        ];
        for two in steps.windows(2) {
            assert!(at(two[0]) < at(two[1]), "{two:?}");
        }
    }

    /// Attack: Approve is pressed on a job's card, and for some six seconds Decline stands there alone, as if nothing had been
    /// pressed: seen by hand. The yes on its way is said, after the phone's own word and before anything else could stand.
    #[test]
    fn a_yes_on_its_way_is_said_and_has_no_decline_beside_it() {
        let s = src();
        let on_its_way = s
            .find("page.conv.borrow().approving.as_ref() == Some(&d.id)")
            .unwrap();
        assert!(
            s.find("} else if let Some(asks) = card_ask(page, a) {")
                .unwrap()
                < on_its_way
        );
        let said = &s[on_its_way..];
        let said = &said[..said.find("} else if a.approve.is_none() {").unwrap()];
        assert!(said.contains("\"approval.approving\"") && said.contains("set_sensitive(false)"));
        assert!(said.contains("answers(Some(b), None)") && !said.contains("refuse_button"));
    }

    /// Attack: two cards wait and one is declined. Coach goes on only once both are answered, so until then tafs cloud says
    /// nothing of the no, and the card stood there as if nobody had pressed: Decline again, or the phone asked for it.
    #[test]
    fn a_card_declined_here_can_be_pressed_no_more() {
        let this = include_str!("coach.rs");
        let refuse = &this[this.find("\nfn refuse_button(").unwrap()..];
        let refuse = &refuse[..refuse.find("\n}\n").unwrap()];
        assert!(refuse.contains("b.set_sensitive(!page.conv.borrow().is_answered(&r.id));"));
        let card = &this[this.find("let decline = a.decline.as_ref();").unwrap()..];
        let card = &card[..card.find("let Some(folded) = &a.folded else").unwrap()];
        let guard = card.find("if answered {").unwrap();
        assert!(
            guard
                < card
                    .find("} else if let Some(asks) = card_ask(page, a) {")
                    .unwrap()
        );
        assert!(guard < card.find("connection_ask(page,").unwrap());
        assert!(card.contains("a.approve.as_ref().filter(|_| !answered)"));
    }

    /// Attack: what there is to approve comes late, and the card says that this computer can't approve, for good. It says
    /// that it's reading, then that it couldn't, with Try again; a computer that may not ask its phone keeps its reason.
    #[test]
    fn a_request_not_read_is_never_a_computer_that_cant() {
        let this = include_str!("coach.rs");
        let f = &this[this.find("\nfn connection_ask(").unwrap()..];
        let f = &f[..f.find("\n}\n").unwrap()];
        assert!(f.contains("match (gate, unread.filter(|_| reads_here(page))) {"));
        // The draft's own line, with a Try again that read the draft alone, isn't drawn above it.
        let card = &this[this.find("\nfn approval(").unwrap()..];
        let one = card
            .find("let one_line = reads_here(page) && a.one_line(")
            .unwrap();
        assert!(card[one..].contains("if let Some(d) = a.draft.as_ref().filter(|_| !one_line) {"));
        let reading = f.find("(_, Some(request)) => {").unwrap();
        assert!(
            reading
                < f.find("(Some(g), None) => card.append(&crate::approval::not_ready(g))")
                    .unwrap()
        );
        assert!(f.contains("p.mark_reads.set(0);") && f.contains("p.read_thread_now().await;"));
    }

    /// Attack: Coach is opened before the account's first read, and its empty chat goes on without the jobs that read brought,
    /// since neither the tafs it knows nor its lines changed.
    #[test]
    fn an_empty_chat_opened_early_draws_what_the_first_read_brought() {
        let s = src();
        let read = &s[s.find("pub fn home_read(").unwrap()..];
        let read = &read[..read.find("\n}\n").unwrap()];
        assert!(read.contains("if page.open() {") && read.contains("page.draw();"));
        let draw = body_of(s, "    fn draw(self: &Rc<Self>) {");
        assert!(draw.contains("empty: empty.then(|| {") && draw.contains("RECIPES.with("));
    }

    #[test]
    fn a_grant_asked_for_while_coach_is_open_is_read() {
        let s = src();
        assert!(body_of(s, "    fn draw(self: &Rc<Self>) {").contains("self.keep_grants_read();"));
        let keep = body_of(s, "    fn keep_grants_read(");
        assert!(keep.contains("grant_reads.borrow_mut().wanted(unread.as_deref())"));
        // Kept by its number, and tried again while the card still has no words (`grant_reads`).
        let read = body_of(s, "    fn read_grants(");
        assert!(read.contains("grant_reads.borrow_mut().land(turn)"));
        assert!(read.contains("p.read_grants_again(turn);"));
    }

    /// Attack: tafs cloud couldn't read planque's request in time and sends the card without its marks; nothing reads it
    /// again, and it stays at "this device can't approve" until somebody closes Coach.
    #[test]
    fn a_card_that_came_without_its_marks_is_read_again() {
        let s = src();
        let load = body_of(s, "    async fn load_thread(");
        let took = load.find("c.took(r.thread, chrono::Utc::now());").unwrap();
        assert!(took < load.find("self.read_marks_again();").unwrap());
        let again = body_of(s, "    fn read_marks_again(");
        assert!(again.contains("p.load_thread().await"));
        // Six reads in about three minutes, and it stops: nobody's laptop asks for good.
        let waits: Vec<_> = (0..8)
            .map_while(tafs_core::setup_shape::marks_again)
            .collect();
        assert_eq!(waits.len(), 6);
        assert_eq!(waits.iter().map(|w| w.as_secs()).sum::<u64>(), 189);
    }

    /// Attack: a card is answered on the phone, and this window goes on asking until somebody closes Coach and opens it. Read
    /// again now and then, once at a time, only while a card waits and the window is the one they're in.
    #[test]
    fn a_card_answered_elsewhere_is_heard_here() {
        let s = src();
        let again = body_of(s, "    fn read_marks_again(");
        assert_eq!(again.matches("self.read_while_it_waits()").count(), 2);
        assert!(
            body_of(s, "    fn read_while_it_waits(").contains("|| self.waits_read.replace(true)")
        );
        let waits = body_of(s, "    fn read_after(");
        for held in [
            "return p.waits_read.set(false);",
            "waiting(&p.conv.borrow()).is_none()",
            "if !window.is_some_and(|w| w.is_active()) {",
            "if !p.reading.get() {",
        ] {
            assert!(waits.contains(held), "{held}");
        }
        // Soon at first, then less often, and never more than twelve times an hour for a card that waits for days.
        let secs: Vec<_> = (0..7)
            .map(|n| tafs_core::setup_shape::waits_again(n).as_secs())
            .collect();
        assert_eq!(secs, [20, 40, 80, 160, 300, 300, 300]);
        // Somebody who's there again hears it soon, and one who presses all the time never puts it off.
        let press = body_of(s, "    fn here_again(");
        assert!(press.contains("setup_shape::sooner(left)") && press.contains("next.remove();"));
        assert!(
            !press.contains("load_thread"),
            "a press reads nothing itself"
        );
        assert!(
            waits.contains("p.next_read.take();"),
            "a read that began is never taken away"
        );
        // The phone's yes, or a request that changed: the connections are read again too, not the chat alone.
        let this = include_str!("coach.rs");
        let ask = &this[this.find("\nfn connection_ask(").unwrap()..];
        let ask = &ask[..ask.find("crate::ask_phone::grant_box(").unwrap()];
        assert!(ask.contains("p.read_grants();") && ask.contains("p.read_thread_now().await"));
    }

    /// Two conversations opened, the first one's send failing once the second is there: its words and
    /// its files are the first one's again, whichever was opened last.
    #[test]
    fn a_failed_send_gives_back_to_its_own_conversation() {
        use super::{drop_box, give_back, same_box, tray_of, BOXES};
        use tafs_core::coach_box::Place;
        let open = |p: Place| BOXES.with(|b| b.borrow_mut().open(p));
        let words = |at| BOXES.with(|b| b.borrow().words(at).to_string());
        let first = open(Place::Chat("s1".into()));
        let (from, held) = (first, tray_of(first));
        let second = open(Place::Improve("bookings".into()));
        give_back(from, "Refund the last order", None);
        assert_eq!(words(first), "Refund the last order");
        assert_eq!(words(second), "");
        assert!(same_box(from, first) && !same_box(from, second));
        assert!(std::rc::Rc::ptr_eq(&held, &tray_of(first)));
        assert!(!std::rc::Rc::ptr_eq(&held, &tray_of(second)));
        // Deleted for good, with what was in it: a later failure brings nothing back.
        drop_box("s1");
        give_back(from, "Refund the last order", None);
        assert_eq!(words(first), "");
        assert!(!same_box(from, first), "gone, so nothing goes from it");
        assert_eq!(words(open(Place::Chat("s1".into()))), "");
        assert_eq!(words(second), "");
    }

    /// What's written and picked belongs to the conversation it was written in (`coach_box`): every way
    /// to another conversation opens that one's box and files, and a send that fails gives them back
    /// where they were.
    #[test]
    fn every_conversation_has_its_own_box_and_files() {
        let s = src();
        assert!(s.contains("page.open_box();\n    wire_composer(&page);"));
        assert!(body_of(s, "    fn redraw_from_nothing(").contains("self.open_box();"));
        // Each choice that changes the conversation opens a box before anything is drawn.
        for (choice, then) in [
            (".new_chat();", "self.redraw_from_nothing();"),
            (".open_chat(session);", "self.redraw_from_nothing();"),
            (".deleted(&session) {", "p.redraw_from_nothing();"),
            (".archived(&session) {", "p.redraw_from_nothing();"),
            (".improve(&id, &name);", "p.open_box();"),
        ] {
            for at in s.match_indices(&format!("conv.borrow_mut(){choice}")) {
                let next = s[at.0..].lines().nth(1).unwrap().trim();
                assert_eq!(next, then, "after {choice}");
            }
            assert!(
                s.contains(&format!("conv.borrow_mut(){choice}")),
                "{choice}"
            );
        }
        assert!(body_of(s, "    fn draw(self: &Rc<Self>) {").contains("self.name_box();"));
        // A send gives back to the box it left, and only what tafs cloud didn't take: whether its
        // conversation is still on screen never decides that.
        assert!(!s.contains("p.draft().is_empty()"));
        assert_eq!(s.matches("give_back(from, &words, None)").count(), 1);
        // One that was tried comes back as the message it was, and goes again as that one.
        assert_eq!(
            s.matches("give_back(from, &words, Some(message))").count(),
            4
        );
        assert_eq!(s.matches("self.as_it_came_back(from, &words, ").count(), 2);
        assert!(body_of(s, "    fn show_box(").contains("self.showing.set(true);"));
        // A message that didn't go is kept with the box at each draw, and comes back as the box is shown.
        assert!(body_of(s, "    fn draw(self: &Rc<Self>) {")
            .contains("keep_unsent(self.at.get(), &c.unsent)"));
        assert!(body_of(s, "    fn show_box(").contains("unsent_back(&unsent);"));
        let deliver = body_of(s, "    async fn deliver(");
        assert!(deliver.contains("return went != Went::NotTaken;"));
        assert_eq!(deliver.matches("self.here(d.generation)").count(), 2);
        // A first message waits for Coach to start, and goes only from the box it was written in; every
        // send takes what it belongs to before its first wait.
        let start = body_of(s, "    fn start_talking(");
        let (took, waits) = (
            start.find("let from = self.at.get();"),
            start.find(".await"),
        );
        assert!(took.unwrap() < waits.unwrap());
        let sends = start.find("p.send_now(&words);").unwrap();
        let asks = start.find("same_box(from, p.at.get())").unwrap();
        assert!(asks < sends && !start[asks..sends].contains(".await"));
        let checked = deliver.find("generation != d.generation").unwrap();
        assert!(checked < deliver.find("improving.clone()").unwrap());
        assert!(!deliver[..checked].contains(".await"));
        // The answer names the box it was sent from, before asking what's on screen.
        let follow = body_of(s, "    async fn follow_stream(");
        let named = follow.find("b.named(from, session)").unwrap();
        let left = follow
            .find("if !named && !(self.open() && here(self, generation)) {")
            .unwrap();
        assert!(named < left && left < follow.find("return;").unwrap());
        assert!(body_of(s, "    fn name_box(").contains("let at = self.at.get();"));
        assert!(s.contains("held.put_back(taken);"));
        // A chat deleted for good takes its box, before the page is drawn again.
        let (dropped, drawn) = (
            s.find("drop_box(&session);"),
            s.find(".deleted(&session) {"),
        );
        assert!(dropped.unwrap() < drawn.unwrap());
    }

    /// A message that can't go says why and stays in the box: it's read for its length before the box is emptied, a
    /// first one too, and what a tap sends goes in the box when it can't leave.
    #[test]
    fn a_message_that_cant_go_is_never_dropped() {
        let s = src();
        let send = body_of(s, "    fn send(self: &Rc<Self>) {");
        let long = send.find("too_long(&words)").unwrap();
        assert!(long < send.find("self.start_talking();").unwrap());
        assert!(long < send.find("self.set_draft(\"\");").unwrap());
        assert!(send[long..].contains("\"chat.too_long\""));
        let now = body_of(s, "    fn send_now(");
        assert_eq!(
            now.matches("give_back(self.at.get(), words, None)").count(),
            2
        );
        // The first try of a steer arrived: the chat is read again, with no row that says it didn't go.
        let steer = body_of(s, "    async fn steer(");
        let arrived = steer.find("if r.arrived_before() {").unwrap();
        assert!(steer[arrived..].starts_with(
            "if r.arrived_before() {\n                    self.load_thread().await;\n                    return true;"
        ));
    }

    /// Coach opened on a new conversation (a new taf in the person's own words, a job, a taf
    /// improved) reads nothing, and is drawn all the same: its box is hidden until a first draw,
    /// so without one the panel stays blank, with nowhere to write.
    #[test]
    fn a_new_conversation_is_drawn_though_nothing_is_read() {
        let s = src();
        let load = body_of(s, "    async fn load_thread(");
        let fresh = load.find("if self.conv.borrow().fresh {\n            return self.draw();");
        assert!(fresh.is_some_and(|f| f < load.find("read_thread(").unwrap()));
        // The box starts hidden, and a draw is what shows it.
        assert!(s.contains("composer.bar.set_visible(false);"));
        assert!(body_of(s, "    fn draw(self: &Rc<Self>) {").contains("self.composer_state();"));
        assert!(body_of(s, "    fn composer_state(").contains(".set_visible(c.setup.is_some()"));
    }

    /// Delete is drawn only in tafs cloud's words, on both lists, and asks in them; what it does
    /// is `delete_outcome`'s answer, and a chat that's gone takes the files opened from a chat
    /// with it before the lists change.
    #[test]
    fn delete_asks_in_tafs_clouds_words_and_follows_its_answer() {
        let s = src();
        let button = body_of(s, "    fn delete_button(");
        assert!(button.contains("let words = self.delete_words.borrow().clone()?;"));
        assert!(button.contains("gtk::Button::with_label(&words.confirm_button)"));
        let ask = body_of(s, "    fn ask_delete(");
        assert!(ask.contains(
            "adw::AlertDialog::new(Some(&words.confirm_title), Some(&words.confirm_body))"
        ));
        assert!(ask.contains(r#"ask.add_response("delete", &words.confirm_button)"#));
        assert!(ask.contains(r#"ask.set_close_response("cancel")"#));
        assert!(ask.contains("coach_send::delete_path(&setup, &session)"));
        assert!(ask.contains("Some(Ok(a)) if a.status == 401 => return p.signed_out()"));
        assert!(ask.contains("coach_send::delete_outcome(status, &body, &words)"));
        let gone = &ask[ask.find("coach_send::Deleted::Gone =>").unwrap()..];
        let gone = &gone[..gone.find("coach_send::Deleted::Stays").unwrap()];
        let clear = gone.find("crate::attach::clear_opened();").unwrap();
        assert!(clear < gone.find("gone(&session);").unwrap());
        assert!(gone.contains("p.conv.borrow_mut().deleted(&session)"));
        // Each list read keeps its words, or none: a list without them draws no Delete.
        let read = body_of(s, "    async fn read_chats(");
        assert!(read.contains("*self.delete_words.borrow_mut() = coach_send::delete_words(&body);"));
        // Previous conversations and Archived both offer it, and both lists' reads keep its words.
        assert_eq!(s.matches("p.delete_button(").count(), 2);
        assert!(s.contains("p.read_chats(coach::chats_path(&setup))"));
        assert!(s.contains("p.read_chats(coach_send::archived_path(&setup))"));
    }

    /// Coach's `ask_taf` button puts the words in that taf's box, opens the taf on its chat, and
    /// sends nothing: no path from it reaches a send.
    #[test]
    fn coachs_ask_taf_button_opens_the_tafs_chat_and_sends_nothing() {
        let src = include_str!("coach.rs");
        let start = src.find("fn ask_taf_card(").unwrap();
        let card = &src[start..start + src[start..].find("\n}\n").unwrap()];
        assert!(card.contains("crate::taf_chat::bring(&o.cloud, &words);"));
        assert!(card.contains("crate::taf::open_on_chat(&o.cloud);"));
        assert!(card.contains("open(Selection::Taf(o.key.clone()));"));
        for send in ["send", "deliver", "post(", "submit"] {
            assert!(!card.contains(send), "{send}");
        }
    }
}
