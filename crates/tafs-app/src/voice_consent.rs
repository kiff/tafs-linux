//! Consent A before the microphone first opens on this computer (voice F, `design/voice-f-mockup`,
//! tafs `docs/voice.md`): tafs cloud's words as served (`GET /v1/me/voice`), word for word, drawn
//! only whole, with their own title and buttons, in a dialog of their own. Allow sends the yes
//! naming exactly those words (`POST /v1/me/voice/consent`); Not now, or closing it, sends nothing.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use tafs_core::voice::{self, ConsentWords, VoiceAccount};
use tafs_core::words::WordBook;

use crate::ai_consent::Source;
use crate::widgets::text;

thread_local! {
    /// `--voice answers.json`: the account's voice as tafs cloud answers it (`voice-call.json`'s
    /// `consent_read` or `consent_given`), for a chat read from a file. Nothing is sent.
    static FILE: RefCell<Option<(PathBuf, String)>> = const { RefCell::new(None) };
    /// `--page taf-talk:<id>`: Talk is tapped once it's drawn, for a screenshot.
    static TAP_ON_DRAW: Cell<bool> = const { Cell::new(false) };
    /// `--voice-call voice-call-socket.json[:<n>]`: a call played from the relay's messages in a
    /// file, the first n (all but the last unless named), for a screenshot. Nothing is sent.
    static CALL_FILE: RefCell<Option<(PathBuf, Option<usize>)>> = const { RefCell::new(None) };
    /// `--call-small[=muted]`: the call from files is made small at once, its bar over the chat,
    /// muted if named. `--call-muted`: muted on the full call screen.
    static SMALL: Cell<(bool, bool)> = const { Cell::new((false, false)) };
    /// The account's voice as last read this session: a yes given here stands at once.
    static ACCOUNT: RefCell<Option<VoiceAccount>> = const { RefCell::new(None) };
}

/// `--voice answers.json[:<case>]`, the case `consent_read` unless named.
pub fn use_file(arg: &str) {
    let (path, case) = match arg.rsplit_once(':') {
        Some((p, c)) if !c.contains('/') => (p, c),
        _ => (arg, "consent_read"),
    };
    FILE.with(|f| *f.borrow_mut() = Some((PathBuf::from(path), case.to_string())));
}

pub fn make_small(muted: bool) {
    SMALL.with(|s| s.set((true, muted)));
}

/// `--call-muted`: the call from files stays full and is muted.
pub fn mute_on_screen() {
    SMALL.with(|s| s.set((false, true)));
}

/// Taken once: whether the call from files opens made small, and muted.
pub fn take_small() -> (bool, bool) {
    SMALL.with(|s| s.replace((false, false)))
}

pub fn use_call_file(arg: &str) {
    let (path, n) = match arg.rsplit_once(':') {
        Some((p, n)) if n.parse::<usize>().is_ok() => (p, n.parse().ok()),
        _ => (arg, None),
    };
    CALL_FILE.with(|f| *f.borrow_mut() = Some((PathBuf::from(path), n)));
}

/// A call from files: `--voice`'s start (`voice-call.json`'s), and `--voice-call`'s messages.
pub fn call_from_files() -> Option<(Option<tafs_core::voice::VoiceStart>, Vec<String>)> {
    let (path, n) = CALL_FILE.with(|f| f.borrow().clone())?;
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let all = v
        .get("answer")
        .unwrap_or(&v)
        .get("from_relay")?
        .as_array()?
        .clone();
    let take = n.unwrap_or(all.len().saturating_sub(1)).min(all.len());
    let messages = all[..take].iter().map(|m| m.to_string()).collect();
    let start = FILE.with(|f| f.borrow().clone()).and_then(|(p, _)| {
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
        let s = v.get("answer").unwrap_or(&v).get("start")?.get("answer")?;
        tafs_core::voice::VoiceStart::read(&serde_json::to_vec(s).ok()?)
    });
    Some((start, messages))
}

pub fn tap_on_draw() {
    TAP_ON_DRAW.with(|t| t.set(true));
}

/// Taken once: Talk is tapped as it's first drawn.
pub fn take_tap_on_draw() -> bool {
    TAP_ON_DRAW.with(|t| t.replace(false))
}

/// Signed out: nothing of the last account's voice stays.
pub fn forget() {
    ACCOUNT.with(|a| a.borrow_mut().take());
}

/// Where a chat's voice is read: tafs cloud as the session, or `--voice`'s file for a chat read
/// from one. None elsewhere (the sample's chat, a trial's): Talk isn't drawn there.
pub fn source(token_languages: Option<(String, Vec<&'static str>)>) -> Option<Source> {
    match token_languages {
        Some((token, languages)) => Some(Source::Cloud { token, languages }),
        None => FILE.with(|f| f.borrow().as_ref().map(|(p, _)| Source::File(p.clone()))),
    }
}

fn file_case(path: &std::path::Path) -> Option<Vec<u8>> {
    let case = FILE.with(|f| f.borrow().as_ref().map(|(_, c)| c.clone()))?;
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    let answers = v.get("answer").unwrap_or(&v);
    serde_json::to_vec(answers.get(&case)?).ok()
}

/// The account's voice: as read this session, else read now.
pub async fn account(source: &Source) -> Option<VoiceAccount> {
    if let Some(a) = ACCOUNT.with(|a| a.borrow().clone()) {
        return Some(a);
    }
    let body = match source {
        Source::Cloud { .. } => crate::ai_consent::get(source, voice::ME_VOICE, "voice").await?,
        Source::File(p) => file_case(p)?,
    };
    let read = VoiceAccount::read(&body)?;
    ACCOUNT.with(|a| *a.borrow_mut() = Some(read.clone()));
    Some(read)
}

/// Told once the dialog closes.
type Done = Box<dyn FnOnce(Option<VoiceAccount>)>;

struct Ask {
    w: Rc<WordBook>,
    source: Source,
    words: RefCell<ConsentWords>,
    busy: Cell<bool>,
    error: RefCell<Option<String>>,
    given: Cell<bool>,
    /// Told once the dialog closes: the account after a yes, or none (Not now).
    done: RefCell<Option<Done>>,
    answer: RefCell<Option<VoiceAccount>>,
}

/// Consent A over `parent`: its title, its whole body, Allow and Not now, each as served.
pub fn ask(
    parent: &gtk::Widget,
    w: Rc<WordBook>,
    source: Source,
    words: ConsentWords,
    done: impl FnOnce(Option<VoiceAccount>) + 'static,
) {
    let a = Rc::new(Ask {
        w,
        source,
        words: RefCell::new(words),
        busy: Cell::new(false),
        error: RefCell::new(None),
        given: Cell::new(false),
        done: RefCell::new(Some(Box::new(done))),
        answer: RefCell::new(None),
    });
    let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    column.set_margin_start(24);
    column.set_margin_end(24);
    column.set_margin_top(12);
    column.set_margin_bottom(24);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_propagate_natural_height(true);
    scroller.set_child(Some(&column));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&scroller));
    crate::widgets::ground(&toolbar);
    style();
    let dialog = adw::Dialog::new();
    dialog.set_child(Some(&toolbar));
    dialog.set_content_width(560);
    dialog.set_widget_name("voice.consent");
    let fill: Fill = Rc::new(RefCell::new(None));
    let fill_now: Rc<dyn Fn()> = {
        let (a, column, dialog, fill) = (a.clone(), column.clone(), dialog.clone(), fill.clone());
        Rc::new(move || {
            while let Some(child) = column.first_child() {
                column.remove(&child);
            }
            let words = a.words.borrow().clone();
            let title = text(&words.title, 24, 700, &["tafs-ink"]);
            title.set_widget_name("voice.consent.title");
            title.set_accessible_role(gtk::AccessibleRole::Heading);
            column.append(&title);
            // The body word for word: one label, as served, never split or shortened.
            let body = text(&words.body, 16, 400, &["tafs-ink"]);
            body.set_widget_name("voice.consent.body");
            column.append(&body);
            if let Some(why) = a.error.borrow().clone() {
                column.append(&text(&why, 14, 400, &["tafs-no"]));
            }
            // As the frame draws them: Allow a pill in the ink, Not now its words alone.
            let allow = gtk::Button::with_label(&words.allow);
            allow.add_css_class("voice-allow");
            allow.set_hexpand(true);
            allow.set_widget_name("voice.consent.allow");
            allow.set_sensitive(!a.busy.get());
            {
                let (a, dialog, fill) = (a.clone(), dialog.clone(), fill.clone());
                allow.connect_clicked(move |_| give(&a, &dialog, &fill));
            }
            column.append(&allow);
            let not_now = gtk::Button::with_label(&words.not_now);
            not_now.add_css_class("flat");
            not_now.add_css_class("voice-not-now");
            not_now.set_widget_name("voice.consent.not-now");
            not_now.set_sensitive(!a.busy.get());
            {
                let dialog = dialog.clone();
                not_now.connect_clicked(move |_| {
                    dialog.close();
                });
            }
            column.append(&not_now);
        })
    };
    *fill.borrow_mut() = Some(fill_now.clone());
    fill_now();
    {
        let (a, fill) = (a.clone(), fill.clone());
        dialog.connect_closed(move |_| {
            fill.borrow_mut().take();
            let answer = a
                .given
                .get()
                .then(|| a.answer.borrow_mut().take())
                .flatten();
            if let Some(done) = a.done.borrow_mut().take() {
                done(answer);
            }
        });
    }
    dialog.present(Some(parent));
}

type Fill = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

const CSS: &str = "
button.voice-allow { background: @window_fg_color; color: @window_bg_color; border-radius: 23px; min-height: 46px; font-weight: 600; }
button.voice-allow:hover { background: alpha(@window_fg_color, 0.85); }
button.voice-allow:disabled { background: alpha(@window_fg_color, 0.4); color: alpha(@window_bg_color, 0.8); }
button.voice-not-now { color: alpha(@window_fg_color, 0.65); min-height: 44px; }
";

/// The dialog's look, added once.
fn style() {
    thread_local!(static ADDED: Cell<bool> = const { Cell::new(false) });
    if ADDED.with(|a| a.replace(true)) {
        return;
    }
    let css = gtk::CssProvider::new();
    css.load_from_string(CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn refill(fill: &Fill) {
    let f = fill.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

/// Allow: the yes for the words on the screen. A 409 shows the words now in force, to be read
/// again; nothing is taken for words the person didn't see.
fn give(a: &Rc<Ask>, dialog: &adw::Dialog, fill: &Fill) {
    a.busy.set(true);
    refill(fill);
    let yes = a.words.borrow().yes();
    let (a, dialog, fill) = (a.clone(), dialog.clone(), fill.clone());
    glib::spawn_future_local(async move {
        let sent =
            crate::ai_consent::send(&a.w, &a.source, "POST", voice::CONSENT, Some(yes)).await;
        a.busy.set(false);
        match sent {
            Ok(Some(r)) if r.status == 200 => match VoiceAccount::read(&r.body) {
                Some(account) => {
                    ACCOUNT.with(|s| *s.borrow_mut() = Some(account.clone()));
                    *a.answer.borrow_mut() = Some(account);
                    a.given.set(true);
                    dialog.close();
                    return;
                }
                None => {
                    *a.error.borrow_mut() =
                        Some(a.w.line("voice.call.unavailable").unwrap_or_default())
                }
            },
            Ok(Some(r)) if r.status == 409 => {
                // The session's account holds the old words either way: the next tap reads them
                // afresh, so Not now here never leads to the same 409.
                ACCOUNT.with(|s| s.borrow_mut().take());
                let newer = match voice::consent_changed(&r.body) {
                    Some(n) => Some(n),
                    None => account(&a.source).await.and_then(|acc| acc.words),
                };
                match newer {
                    Some(n) => {
                        *a.error.borrow_mut() = Some(crate::ai_consent::why(&a.w, &r));
                        *a.words.borrow_mut() = n;
                    }
                    // No words in force to draw: closed, as a tap with none to draw does.
                    None => {
                        dialog.close();
                        return;
                    }
                }
            }
            Ok(Some(r)) => *a.error.borrow_mut() = Some(crate::ai_consent::why(&a.w, &r)),
            // A screenshot's Allow sends nothing and leaves the dialog as it is.
            Ok(None) => {}
            Err(e) => *a.error.borrow_mut() = Some(e),
        }
        refill(&fill);
    });
}

/// About voice: consent A's full text, as served, with nothing to answer.
pub fn about(parent: &gtk::Widget, _w: &WordBook, words: &ConsentWords) {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    column.set_margin_start(24);
    column.set_margin_end(24);
    column.set_margin_top(12);
    column.set_margin_bottom(24);
    let title = text(&words.title, 24, 700, &["tafs-ink"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    column.append(&title);
    column.append(&text(&words.body, 16, 400, &["tafs-ink"]));
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_propagate_natural_height(true);
    scroller.set_child(Some(&column));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&scroller));
    crate::widgets::ground(&toolbar);
    let dialog = adw::Dialog::new();
    dialog.set_child(Some(&toolbar));
    dialog.set_content_width(560);
    dialog.set_widget_name("voice.about");
    dialog.present(Some(parent));
}
