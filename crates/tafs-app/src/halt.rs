//! A halt of one taf or of every taf (`HaltScreen`, `HaltRow`): its own screen beside the
//! sidebar. Halting is one tap with no signature, since it only takes authority away; it reads
//! Halted only once kiff/agents, KIFF and planque all hold it, and Halting… until then. Resuming is
//! signed by the device, which this computer can't: its button is there, dimmed, and says why.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use tafs_core::halt::{self, Action, Halt, State};
use tafs_core::sidebar::Selection;
use tafs_core::signin::KiffError;
use tafs_core::words::WordBook;

use crate::widgets::{eyebrow, outline, panel, symbol, text};

/// Where a halt is read and sent: tafs cloud, as the session. Copied into each read's thread.
#[derive(Clone)]
pub struct HaltSource {
    pub token: String,
    pub languages: Vec<&'static str>,
    /// `--halt`'s answer, for the screenshots: every read is it, and nothing is ever sent.
    pub canned: Option<Halt>,
}

/// Draws a halt on its row, as read or as an answer gave it (a payment reported halts its taf).
pub type Shows = Rc<dyn Fn(&Halt)>;

/// A taf's halt by tafs cloud's id and its name, or with none every taf's.
#[derive(Clone)]
pub struct Whose {
    pub id: Option<String>,
    pub name: Option<String>,
    /// Its KIFF agent, which resuming names.
    pub agent: Option<String>,
}

/// One read (`refreshHalt`), or why it didn't come back readable: the screen keeps what it had read before.
fn read(source: &HaltSource, id: Option<&str>) -> Result<Halt, KiffError> {
    if let Some(h) = &source.canned {
        return Ok(h.clone());
    }
    let a = crate::kiff::halt(&source.token, &source.languages, id, false)?;
    if a.status != 200 {
        return Err(tafs_core::signin::refusal(&a, None));
    }
    halt::read(&a.body).ok_or(KiffError::Unreadable)
}

/// What's known of where it stands. "Running" is said only of a halt that was read: somebody looks here to be sure that a taf
/// stopped. Halt itself can be pressed whatever is known.
#[derive(Debug, Clone, PartialEq)]
enum Known {
    Yet,
    Failed(String),
    Read,
}

impl Known {
    /// After a read that failed: what was read before stands.
    fn failed(&self, w: &WordBook, e: &KiffError) -> Known {
        match self {
            Known::Read => Known::Read,
            _ => Known::Failed(e.words(w).unwrap_or_default()),
        }
    }
}

/// "Couldn't load from KIFF", in place of where it stands.
fn not_loaded(w: &WordBook) -> String {
    w.line("home.couldnt_load_from_kiff").unwrap_or_default()
}

/// The halt (`halt`): what tafs cloud answers, or why it didn't.
fn send(w: &WordBook, source: &HaltSource, id: Option<&str>) -> Result<Halt, String> {
    let all = id.is_none();
    if let Some(h) = &source.canned {
        return Ok(h.clone());
    }
    let why = |e: tafs_core::signin::KiffError| e.words(w).unwrap_or_default();
    let answer = crate::kiff::halt(&source.token, &source.languages, id, true)
        .map_err(|e| halt::not_halted(w, all, &why(e)).unwrap_or_default())?;
    if !(200..300).contains(&answer.status) {
        let e = tafs_core::signin::refusal(&answer, Some(w));
        return Err(halt::not_halted(w, all, &why(e)).unwrap_or_default());
    }
    halt::read(&answer.body).ok_or_else(|| {
        halt::not_halted(
            w,
            all,
            &tafs_core::signin::plain_words(w, 200).unwrap_or_default(),
        )
        .unwrap_or_default()
    })
}

/// The screen's redraw, set once it's made: the reads and the halt call it.
type Redraw = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

thread_local! {
    /// `--page halt-resume:<id>`: Resume, tapped.
    pub static RESUME: Cell<bool> = const { Cell::new(false) };
}

/// The screen (`HaltScreen`).
pub fn page(w: Rc<WordBook>, source: Rc<HaltSource>, whose: Whose) -> gtk::Widget {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 16);
    column.append(&body);
    let problem = text("", 14, 400, &["tafs-no"]);
    problem.set_visible(false);
    column.append(&problem);

    let state: Rc<RefCell<Halt>> = Rc::new(RefCell::new(Halt::running()));
    let known = Rc::new(RefCell::new(Known::Yet));
    let busy = Rc::new(Cell::new(false));
    // A new screen stops the last one's reads (`.task(id:)`).
    let alive = Rc::new(Cell::new(true));
    column.connect_destroy({
        let alive = alive.clone();
        move |_| alive.set(false)
    });

    let draw: Redraw = Rc::new(RefCell::new(None));
    let poll: Rc<dyn Fn()> = {
        let (w, source, whose, state, known, draw, alive) = (
            w.clone(),
            source.clone(),
            whose.clone(),
            state.clone(),
            known.clone(),
            draw.clone(),
            alive.clone(),
        );
        Rc::new(move || {
            // Read now, then again every 2 seconds while it's halting, at most 60 times.
            let (w, source, whose, state, known, draw, alive) = (
                w.clone(),
                source.clone(),
                whose.clone(),
                state.clone(),
                known.clone(),
                draw.clone(),
                alive.clone(),
            );
            glib::spawn_future_local(async move {
                for n in 0..=halt::POLLS {
                    if n > 0 {
                        if state.borrow().state != State::Halting {
                            break;
                        }
                        glib::timeout_future(halt::POLL).await;
                    }
                    if !alive.get() {
                        return;
                    }
                    let (s, id) = ((*source).clone(), whose.id.clone());
                    let got = gio::spawn_blocking(move || read(&s, id.as_deref()))
                        .await
                        .unwrap_or(Err(KiffError::Unreadable));
                    if !alive.get() {
                        return;
                    }
                    let before = known.borrow().clone();
                    let now = match &got {
                        Ok(_) => Known::Read,
                        Err(e) => before.failed(&w, e),
                    };
                    let changed = got.is_ok() || now != before;
                    *known.borrow_mut() = now;
                    if let Ok(h) = got {
                        *state.borrow_mut() = h;
                    }
                    if changed {
                        if let Some(d) = draw.borrow().clone() {
                            d();
                        }
                    }
                }
            });
        })
    };

    let redraw: Rc<dyn Fn()> = {
        let (w, body, state, known, busy, whose, source, problem, poll, draw2) = (
            w.clone(),
            body.clone(),
            state.clone(),
            known.clone(),
            busy.clone(),
            whose.clone(),
            source.clone(),
            problem.clone(),
            poll.clone(),
            draw.clone(),
        );
        Rc::new(move || {
            while let Some(c) = body.first_child() {
                body.remove(&c);
            }
            let h = state.borrow().clone();
            let Ok(l) = halt::lines(&w, &h, whose.name.as_deref()) else {
                return;
            };
            // Board 4, every taf halted (`Illustration.allHalted`): Halt all, once it holds.
            if whose.id.is_none() && h.state == State::Halted {
                body.append(&crate::illustrations::all_halted());
            }
            let head = panel(false);
            let name = eyebrow(&l.name, false);
            name.add_css_class(if l.stopped { "tafs-no" } else { "tafs-dim" });
            // Halt all's ⓘ, only with tafs cloud's whole sheet: what it does, what waits, when
            // to use it. A taf's own halt has none.
            match h.sheet.as_ref().filter(|_| whose.id.is_none()) {
                Some(sheet) => {
                    let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                    name.set_hexpand(true);
                    line.append(&name);
                    line.append(&crate::doors::sheet_button(sheet, "halt.sheet"));
                    head.append(&line);
                }
                None => head.append(&name),
            }
            match &*known.borrow() {
                Known::Read => {
                    head.append(&text(&l.headline, 26, 700, &["tafs-ink"]));
                    head.append(&text(&l.explanation, 15, 400, &["tafs-soft"]));
                }
                Known::Yet => head.append(&crate::widgets::reading()),
                Known::Failed(why) => {
                    head.append(&text(&not_loaded(&w), 26, 700, &["tafs-ink"]));
                    head.append(&text(why, 15, 400, &["tafs-soft"]));
                }
            }
            body.append(&head);
            if let Some((who, parts)) = &l.parts {
                let p = panel(false);
                p.append(&eyebrow(who, false));
                for part in parts {
                    let r = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                    let mark = symbol(
                        if part.held {
                            "emblem-ok-symbolic"
                        } else {
                            "content-loading-symbolic"
                        },
                        16,
                    );
                    mark.add_css_class(if part.held { "tafs-ok" } else { "tafs-dim" });
                    r.append(&mark);
                    let t = text(&part.text, 15, 400, &["tafs-ink"]);
                    t.set_hexpand(true);
                    r.append(&t);
                    r.append(&text(&part.status, 13, 400, &["tafs-dim"]));
                    p.append(&r);
                }
                if let Some(with_all) = &l.with_all {
                    p.append(&text(with_all, 13, 400, &["tafs-dim"]));
                }
                body.append(&p);
            }
            let halt_button = |label: &str| {
                let b = outline(label);
                b.add_css_class("tafs-no");
                b.set_sensitive(!busy.get());
                let (w, source, whose, state, known, busy, problem, poll, draw2) = (
                    w.clone(),
                    source.clone(),
                    whose.clone(),
                    state.clone(),
                    known.clone(),
                    busy.clone(),
                    problem.clone(),
                    poll.clone(),
                    draw2.clone(),
                );
                b.connect_clicked(move |b| {
                    busy.set(true);
                    b.set_sensitive(false);
                    problem.set_visible(false);
                    let (w, source, whose, state, known, busy, problem, poll, draw2) = (
                        w.clone(),
                        source.clone(),
                        whose.clone(),
                        state.clone(),
                        known.clone(),
                        busy.clone(),
                        problem.clone(),
                        poll.clone(),
                        draw2.clone(),
                    );
                    glib::spawn_future_local(async move {
                        let words: WordBook = (*w).clone();
                        let id = whose.id.clone();
                        let source: HaltSource = (*source).clone();
                        let sent =
                            gio::spawn_blocking(move || send(&words, &source, id.as_deref()))
                                .await
                                .unwrap_or_else(|_| Err(String::new()));
                        busy.set(false);
                        match sent {
                            Ok(h) => {
                                *state.borrow_mut() = h;
                                *known.borrow_mut() = Known::Read;
                                // The list reads it halted at once, not at its next read
                                // (`refresh()`, kiff/tafs#236 item 13).
                                crate::shell::reread_home();
                            }
                            Err(why) => {
                                problem.set_label(&why);
                                problem.set_visible(!why.is_empty());
                            }
                        }
                        if let Some(d) = draw2.borrow().clone() {
                            d();
                        }
                        // While it's halting, read it every 2 seconds until every part holds it.
                        poll();
                    });
                });
                b
            };
            match &l.action {
                Action::Halt(label) => {
                    let label = if busy.get() {
                        w.line("taf.halt.halting").unwrap_or_default()
                    } else {
                        label.clone()
                    };
                    body.append(&halt_button(&label));
                }
                Action::Halting { wait, again } => {
                    let r = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                    let spinner = gtk::Spinner::new();
                    spinner.start();
                    r.append(&spinner);
                    r.append(&text(wait, 14, 400, &["tafs-dim"]));
                    body.append(&r);
                    // Halt again: a part that didn't take it the first time is asked again.
                    body.append(&halt_button(again));
                }
                // Resuming is confirmed and signed by the device: with a security key, the key
                // approves it, then the halt and Home are read again (`refresh()`); without one,
                // its tap says this computer can't approve, under it, and nothing is sent.
                Action::Resume { button, .. } => {
                    // What runs first once it's resumed, in tafs cloud's words, when anything
                    // waits: the doors' mail and app events kept meanwhile.
                    if let Some(held) = h.held_line.as_ref().filter(|_| whose.id.is_none()) {
                        body.append(&text(held, 14, 400, &["tafs-soft"]));
                    }
                    let b = outline(button);
                    b.set_widget_name("halt.resume");
                    let slot = crate::approval::refusal_slot();
                    let act = tafs_core::signed::Act::Resume {
                        agent: whose.agent.clone(),
                    };
                    // "Resume Support replies", or with no taf "Resume all your tafs" (the act's own).
                    let what = whose
                        .name
                        .as_ref()
                        .and_then(|n| w.get("taf.halt.resume_prompt", &[("taf", n)]).ok());
                    let (w, slot2) = (w.clone(), slot.clone());
                    let reread: Rc<dyn Fn()> = {
                        let poll = poll.clone();
                        Rc::new(move || {
                            poll();
                            crate::shell::reread_home();
                        })
                    };
                    b.connect_clicked(move |_| {
                        crate::approval::refuse_then(
                            &w,
                            tafs_core::sidebar::Mode::Kiff,
                            &act,
                            what.clone(),
                            vec![],
                            &slot2,
                            reread.clone(),
                        )
                    });
                    body.append(&b);
                    body.append(&slot);
                    if RESUME.with(|r| r.replace(false)) {
                        gtk::glib::timeout_add_local_once(
                            std::time::Duration::from_millis(400),
                            move || b.emit_clicked(),
                        );
                    }
                }
                Action::None => {}
            }
            // A screenshot's ⓘ (`--page halt-all:halt.sheet`), once it shows.
            crate::doors::press_for_screenshot(body.upcast_ref());
        })
    };
    *draw.borrow_mut() = Some(redraw.clone());
    redraw();
    poll();

    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_child(Some(&column));
    scroller.set_vexpand(true);
    crate::widgets::ground(&scroller);
    scroller.upcast()
}

/// `HaltRow`, framed: a hand in red, "Halt", and "Stop it until you resume" or where the halt
/// stands in red, and a chevron; the whole panel opens its screen. Its state is read when it's
/// drawn.
pub fn row(
    w: Rc<WordBook>,
    source: Rc<HaltSource>,
    whose: Whose,
    open: Rc<dyn Fn(Selection)>,
) -> (gtk::Button, Shows) {
    let p = panel(false);
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    // The iPad's hand: open while it runs, filled once it's halted.
    let hand = symbol(crate::widgets::icon_for("hand.raised"), 16);
    hand.add_css_class("tafs-no");
    h.append(&hand);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_hexpand(true);
    let all = whose.id.is_none();
    // No line before it's read.
    let (title, _, stopped) = halt::row(&w, &Halt::running(), all).unwrap_or_default();
    v.append(&text(&title, 15, 600, &["tafs-ink"]));
    let state = text("", 13, 400, &["tafs-dim"]);
    let (words, unread) = (w.clone(), state.clone());
    v.append(&state);
    h.append(&v);
    let chevron = symbol("go-next-symbolic", 13);
    chevron.add_css_class("tafs-dim");
    h.append(&chevron);
    p.append(&h);
    if stopped {
        hand.set_icon_name(Some(crate::widgets::icon_for("hand.raised.fill")));
    }
    let b = gtk::Button::new();
    b.set_child(Some(&p));
    b.add_css_class("tafs-plain");
    b.set_widget_name("taf.halt");
    {
        let id = whose.id.clone();
        b.connect_clicked(move |_| {
            open(match &id {
                Some(id) => Selection::Halt(id.clone()),
                None => Selection::HaltAll,
            })
        });
    }
    // Where it stands, drawn on the row: its line, red and the hand filled once it stops.
    let shows: Shows = {
        let (w, alive) = (w.clone(), Rc::new(Cell::new(true)));
        b.connect_destroy({
            let alive = alive.clone();
            move |_| alive.set(false)
        });
        Rc::new(move |h: &Halt| {
            if !alive.get() {
                return;
            }
            if let Ok((_, line, stopped)) = halt::row(&w, h, all) {
                state.set_label(&line);
                state.remove_css_class("tafs-dim");
                state.add_css_class(if stopped { "tafs-no" } else { "tafs-dim" });
                hand.set_icon_name(Some(crate::widgets::icon_for(if stopped {
                    "hand.raised.fill"
                } else {
                    "hand.raised"
                })));
            }
        })
    };
    {
        let shows = shows.clone();
        glib::spawn_future_local(async move {
            let id = whose.id.clone();
            let source: HaltSource = (*source).clone();
            let got = gio::spawn_blocking(move || read(&source, id.as_deref()))
                .await
                .unwrap_or(Err(KiffError::Unreadable));
            match got {
                Ok(h) => shows(&h),
                // Nothing else wrote there meanwhile, such as a payment reported.
                Err(_) if unread.text().is_empty() => unread.set_label(&not_loaded(&words)),
                Err(_) => {}
            }
        });
    }
    (b, shows)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: every taf is halted, KIFF doesn't answer, and the screen says "Running", or nothing can be halted from it.
    #[test]
    fn a_halt_that_wasnt_read_is_never_running() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let failed = Known::Yet.failed(&w, &KiffError::Offline);
        assert_eq!(failed, Known::Failed(w.line("error.offline").unwrap()));
        // Read once, it stands over a later read that fails.
        assert_eq!(Known::Read.failed(&w, &KiffError::Offline), Known::Read);
        let this = include_str!("halt.rs");
        let code = &this[..this.find("#[cfg(test)]").unwrap()];
        let head = code.find("match &*known.borrow() {").unwrap();
        assert_eq!(code.matches("&l.headline").count(), 1);
        assert!(head < code.find("&l.headline").unwrap());
        // The button isn't asked what's known.
        let action = &code[code.find("match &l.action {").unwrap()..];
        assert!(!action[..action.find("Action::Resume").unwrap()].contains("known"));
    }
}
