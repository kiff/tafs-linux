//! What Coach's conversation and a taf's chat draw alike (`ChatBubble`, `WorkSummary`,
//! `StepList`, `TypingBubble`, the message bar's `composer`), and how either sends to tafs cloud:
//! as the session, unsigned (`kiff::cloud_send`, which reaches tafs cloud only).

use adw::prelude::*;
use gtk::glib;
use tafs_core::chat_links::{LinkFrom, LinkStep};
use tafs_core::coach_lines::{AnswerPart, StepStatus, WorkLines};
use tafs_core::signin::Answer;
use tafs_core::words::WordBook;

use crate::widgets::{symbol, text};

/// What a send to tafs cloud answered: its status and body, or why it didn't get there.
pub type Sent = Result<Answer, String>;

/// A send to tafs cloud as the session, off the main thread.
pub async fn post(
    w: &WordBook,
    token: &str,
    languages: &[&'static str],
    path: String,
    body: Vec<u8>,
) -> Sent {
    let (words, token, languages) = (w.clone(), token.to_string(), languages.to_vec());
    gtk::gio::spawn_blocking(move || {
        crate::kiff::cloud_send(&token, &languages, "POST", &path, Some(&body))
            .map_err(|e| e.words(&words).unwrap_or_default())
    })
    .await
    .unwrap_or_else(|_| Err(String::new()))
}

/// A delete at tafs cloud as the session, off the main thread, with no body.
pub async fn delete(w: &WordBook, token: &str, languages: &[&'static str], path: String) -> Sent {
    let (words, token, languages) = (w.clone(), token.to_string(), languages.to_vec());
    gtk::gio::spawn_blocking(move || {
        crate::kiff::cloud_send(&token, &languages, "DELETE", &path, None)
            .map_err(|e| e.words(&words).unwrap_or_default())
    })
    .await
    .unwrap_or_else(|_| Err(String::new()))
}

/// The steps of a chat's pin check: send the message, take one of its stream's events, and end
/// the run as tafs cloud's reload does (its copy of the message, and the answer recorded).
pub struct PinSteps {
    pub send: Box<dyn Fn()>,
    pub event: Box<dyn Fn(&tafs_core::stream::Event)>,
    pub finish: Box<dyn Fn()>,
    pub root: gtk::Widget,
}

/// `ChatPinUITests`, in the window as drawn: the sent message is at the top in the first frame
/// painted a second after Send, before any answer; stays there while the taf works (its work
/// block under it) and writes; and when tafs cloud's copy takes its place at the end of the run,
/// nothing moves (the 845 and 859 tests). Each check reads the first frame painted after its
/// moment. Prints what it saw and quits once every check has run: 0 when every one held, 1 when
/// one didn't or one never ran.
pub fn pin_check(jump: std::rc::Rc<Jump>, events: Vec<tafs_core::stream::Event>, steps: PinSteps) {
    use std::cell::RefCell;
    use std::rc::Rc;
    const AT_TOP: f64 = 90.0;
    let failures: Rc<RefCell<Vec<String>>> = Rc::default();
    let check = {
        let (jump, failures) = (jump.clone(), failures.clone());
        move |what: &str, ok: bool| {
            let seen = format!(
                "{what}: pinned {:?}, {:?} px down",
                jump.pinned(),
                jump.pinned_offset().map(|o| o.round())
            );
            println!("pin-check {} {seen}", if ok { "ok" } else { "FAILED" });
            if !ok {
                failures.borrow_mut().push(seen);
            }
        }
    };
    let steps = Rc::new(steps);
    let at = |ms: u64, f: Box<dyn FnOnce()>| {
        glib::timeout_add_local_once(std::time::Duration::from_millis(ms), f);
    };
    // The looks scheduled and not yet made: the verdict waits for every one.
    let waiting: Rc<std::cell::Cell<usize>> = Rc::default();
    // A look at the window: at the first frame painted from then on, so what's read is what the
    // owner sees, not a layout the window hasn't made yet (a busy computer draws later).
    /// What a look does once its frame is painted; and a look, `ms` from now.
    type Then = Box<dyn FnOnce()>;
    let look: Rc<dyn Fn(u64, Then)> = {
        let (scroller, waiting) = (jump.scroller.clone(), waiting.clone());
        Rc::new(move |ms: u64, f: Box<dyn FnOnce()>| {
            let scroller = scroller.clone();
            waiting.set(waiting.get() + 1);
            let waiting = waiting.clone();
            let f: Box<dyn FnOnce()> = Box::new(move || {
                f();
                waiting.set(waiting.get() - 1);
            });
            glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
                let Some(clock) = scroller.frame_clock() else {
                    return f();
                };
                let f = RefCell::new(Some(f));
                let id: Rc<RefCell<Option<glib::SignalHandlerId>>> = Rc::default();
                let (id2, clock2) = (id.clone(), clock.clone());
                *id.borrow_mut() = Some(clock.connect_after_paint(move |_| {
                    if let Some(h) = id2.borrow_mut().take() {
                        clock2.disconnect(h);
                    }
                    if let Some(f) = f.borrow_mut().take() {
                        f();
                    }
                }));
                scroller.queue_draw();
            });
        })
    };
    // Send, once the chat has drawn and landed.
    let mut t = 2000;
    {
        let s = steps.clone();
        at(t, Box::new(move || (s.send)()));
    }
    t += 1000;
    {
        let (j, c) = (jump.clone(), check.clone());
        look(
            t,
            Box::new(move || {
                c(
                    "at the top in the first frame a second after Send",
                    j.pinned_offset().is_some_and(|o| o < AT_TOP),
                )
            }),
        );
    }
    for e in events {
        t += 300;
        let is_activity = matches!(e, tafs_core::stream::Event::Activity { .. });
        let is_text = matches!(e, tafs_core::stream::Event::Text(_));
        let s = steps.clone();
        at(t, Box::new(move || (s.event)(&e)));
        if is_activity || is_text {
            let (j, c, root) = (jump.clone(), check.clone(), steps.root.clone());
            let what = if is_activity {
                "at the top while it works, its work block under it"
            } else {
                "at the top while the answer streams"
            };
            look(
                t + 250,
                Box::new(move || {
                    let top = j.pinned_offset().is_some_and(|o| o < AT_TOP);
                    let under = !is_activity
                        || crate::coach::named(&root, "work-block")
                            .and_then(|w| {
                                w.compute_point(&j.scroller, &gtk::graphene::Point::new(0.0, 0.0))
                            })
                            .zip(j.pinned_foot())
                            .is_some_and(|(w, foot)| f64::from(w.y()) >= foot - 1.0);
                    c(what, top && under)
                }),
            );
        }
    }
    // The run's end: tafs cloud's copy takes the message's place, under another id.
    /// The pinned message and where it was, before the run's end.
    type Seen = Option<(Option<String>, Option<f64>)>;
    let before: Rc<RefCell<Seen>> = Rc::default();
    t += 600;
    {
        let (j, b, s, c, l) = (
            jump.clone(),
            before.clone(),
            steps.clone(),
            check.clone(),
            look.clone(),
        );
        look(
            t,
            Box::new(move || {
                *b.borrow_mut() = Some((j.pinned(), j.pinned_offset()));
                (s.finish)();
                let (s2, l2) = (s.clone(), l.clone());
                // 1.5 s after the run's end as drawn, not as scheduled: a late frame can't put
                // this look ahead of the one it compares with.
                l(
                    1500,
                    Box::new(move || {
                        let (id, offset) = b.borrow().clone().unwrap_or_default();
                        let moved = j.pinned().is_some() && j.pinned() != id;
                        let still = offset
                            .zip(j.pinned_offset())
                            .is_some_and(|(a, b)| (a - b).abs() < 2.0);
                        c(
                            "the stored copy took the pin and nothing moved (859)",
                            moved && still,
                        );
                        // The owner scrolls, then the thread is drawn twice before either draw is laid out, as at a
                        // run's end: one room, still only what the turn leaves of the view, never an empty screen.
                        j.pin.borrow_mut().touched = true;
                        (s2.finish)();
                        (s2.finish)();
                        l2(
                            1500,
                            Box::new(move || {
                                c("the room fits under the turn after a scroll", j.room_fits());
                                c(
                                    "one room under it, however often it's drawn",
                                    j.rooms() == 1,
                                )
                            }),
                        );
                    }),
                );
            }),
        );
    }
    t += 3000;
    t += 300;
    // The verdict, once every look has been made; a look not made 10 s after its time is a
    // failure of its own, never a pass.
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(t + 10_000);
    at(
        t,
        Box::new(move || {
            glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
                if waiting.get() > 0 && std::time::Instant::now() < deadline {
                    return glib::ControlFlow::Continue;
                }
                if waiting.get() > 0 {
                    let seen = format!("a check never ran ({} waiting)", waiting.get());
                    println!("pin-check FAILED {seen}");
                    failures.borrow_mut().push(seen);
                }
                verdict(&failures)
            });
        }),
    );
    fn verdict(failures: &RefCell<Vec<String>>) -> glib::ControlFlow {
        {
            let failed = failures.borrow().len();
            println!(
                "pin-check: {}",
                if failed == 0 {
                    "every check held"
                } else {
                    "failed"
                }
            );
            std::process::exit(if failed == 0 { 0 } else { 1 });
        }
    }
}

/// A stream's events from a file of `event:` and `data:` lines.
/// Whether the person can see `widget`'s window: shown, and neither minimised nor suspended (a
/// hidden workspace, a locked screen). A thread's reads wait while it isn't (docs/scale.md).
pub fn seen(widget: &gtk::Widget) -> bool {
    let Some(native) = widget.native() else {
        return false;
    };
    if !native.is_visible() {
        return false;
    }
    native
        .surface()
        .and_then(|s| s.downcast::<gtk::gdk::Toplevel>().ok())
        .is_none_or(|t| {
            !t.state()
                .intersects(gtk::gdk::ToplevelState::MINIMIZED | gtk::gdk::ToplevelState::SUSPENDED)
        })
}

pub fn events_from(path: &std::path::Path) -> Vec<tafs_core::stream::Event> {
    let Ok(lines) = std::fs::read_to_string(path) else {
        eprintln!("{} isn't a stream's events", path.display());
        std::process::exit(2);
    };
    let mut reader = tafs_core::stream::Reader::default();
    lines.lines().filter_map(|l| reader.line(l)).collect()
}

/// What the pin can hold in a chat's draw, in its order: the owner's messages in the thread, then
/// what was written to the run (`steer|`) and what tafs cloud holds (`queued`), each with the words
/// as sent; and what wasn't sent (`u|`), which lets the pin go.
pub fn pin_candidates(
    pins: &[(usize, tafs_core::pin::Candidate)],
    unsent: impl IntoIterator<Item = (u64, String)>,
    steering: &[(String, String)],
    queued: Option<&(String, String)>,
) -> Vec<tafs_core::pin::Candidate> {
    use tafs_core::pin::Candidate;
    let bubble = |id: String, words: &str| Candidate {
        unsent: id.starts_with("u|"),
        id,
        words: words.to_string(),
        message: false,
    };
    pins.iter()
        .map(|(_, c)| c.clone())
        .chain(
            unsent
                .into_iter()
                .map(|(id, w)| bubble(format!("u|{id}"), &w)),
        )
        .chain(
            steering
                .iter()
                .enumerate()
                .map(|(i, (w, _))| bubble(format!("steer|{i}"), w)),
        )
        .chain(queued.map(|(w, _)| bubble("queued".into(), w)))
        .collect()
}

/// How a message went out (`openStream`): streamed, refused, or to send plainly.
pub enum Streamed {
    Opened(async_channel::Receiver<tafs_core::stream::Event>),
    Refused(Answer),
    Plain,
}

/// `openStream`: the message to the taf `taf` at tafs cloud with its run streamed, as the session,
/// off the main thread. Plain when it can't open (no network to it, the route missing or
/// failing); a refusal tafs cloud means (a 4xx but 404 or 408) is the send's answer.
pub async fn open_stream(
    token: &str,
    languages: &[&'static str],
    taf: &str,
    body: Vec<u8>,
) -> Streamed {
    let (token, languages) = (token.to_string(), languages.to_vec());
    let path = tafs_core::stream::message_path(taf);
    let opened = gtk::gio::spawn_blocking(move || {
        crate::kiff::cloud_stream(&token, &languages, "POST", &path, Some(&body))
    })
    .await;
    match opened {
        Ok(Ok(crate::kiff::Opened::Events(events))) => Streamed::Opened(events),
        Ok(Ok(crate::kiff::Opened::Refused(a)))
            if (400..500).contains(&a.status) && a.status != 404 && a.status != 408 =>
        {
            Streamed::Refused(a)
        }
        _ => Streamed::Plain,
    }
}

/// The message box (`composer`) and its button, Send or Stop.
pub struct Composer {
    pub bar: gtk::Box,
    /// The one quiet line above the words while there's no internet.
    offline: gtk::Box,
    offline_words: gtk::Label,
    /// The row under the words: the paperclip at its start, Send or Stop at its end.
    pub row: gtk::Box,
    pub view: gtk::TextView,
    pub placeholder: gtk::Label,
    pub send: gtk::Button,
    pub stop: gtk::Button,
}

/// Which chat's box: its widgets' names, and Send's colour (Coach's own, or the brand sweep).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Coach,
    Taf,
}

/// Where the words are taller than their box, it follows the caret: as they're written, and once they have their new height.
fn follow_the_caret(view: &gtk::TextView, at: &gtk::Adjustment) {
    let show = {
        let (view, at) = (view.downgrade(), at.downgrade());
        move || {
            let (Some(view), Some(at)) = (view.upgrade(), at.upgrade()) else {
                return;
            };
            let caret =
                view.iter_location(&view.buffer().iter_at_mark(&view.buffer().get_insert()));
            let top = f64::from(caret.y());
            let below = f64::from(view.top_margin() + view.bottom_margin() + caret.height());
            at.clamp_page(top, top + below);
        }
    };
    view.buffer().connect_cursor_position_notify({
        let show = show.clone();
        move |_| show()
    });
    at.connect_changed({
        let show = show.clone();
        move |_| show()
    });
    // The new height comes while the window is being laid out for the letter, and nothing then lays it out once more: until the next
    // letter, the words stood too high in a box that had grown. So it's looked at again, a moment after each change.
    let (view, waits) = (view.clone(), std::rc::Rc::new(std::cell::Cell::new(false)));
    view.buffer().connect_changed({
        let view = view.downgrade();
        move |_| {
            if waits.replace(true) {
                return;
            }
            let (view, waits, show) = (view.clone(), waits.clone(), show.clone());
            gtk::glib::timeout_add_local_once(AGAIN_AFTER, move || {
                waits.set(false);
                if let Some(view) = view.upgrade() {
                    view.queue_resize();
                }
                // And to the caret once the new height stands: before it, there's nothing below to go to.
                gtk::glib::timeout_add_local_once(AGAIN_AFTER, show);
            });
        }
    });
}

/// How long after a letter the message box is laid out once more.
const AGAIN_AFTER: std::time::Duration = std::time::Duration::from_millis(40);

/// The message box: the words, what it says while empty, and Send, or Stop while the chat's agent
/// works.
pub fn composer(whose: Whose) -> Composer {
    let name = match whose {
        Whose::Coach => "coach",
        Whose::Taf => "chat",
    };
    let bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bar.add_css_class("tafs-composer-bar");
    let offline = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    offline.add_css_class("tafs-offline");
    offline.set_margin_start(12);
    offline.set_margin_end(12);
    offline.set_margin_top(10);
    offline.set_visible(false);
    offline.set_widget_name(&format!("{name}.offline"));
    let mark = symbol("tafs-no-internet-symbolic", 16);
    mark.set_accessible_role(gtk::AccessibleRole::Presentation);
    offline.append(&mark);
    let offline_words = text("", 13, 400, &[]);
    offline_words.set_hexpand(true);
    offline.append(&offline_words);
    // The line and the box are one piece of the bar: a taf's chat holds that piece to the chat's width.
    let both = gtk::Box::new(gtk::Orientation::Vertical, 0);
    both.append(&offline);
    let field = gtk::Box::new(gtk::Orientation::Vertical, 4);
    field.add_css_class("tafs-composer");
    field.set_margin_start(12);
    field.set_margin_end(12);
    field.set_margin_top(10);
    field.set_margin_bottom(10);
    let view = gtk::TextView::new();
    view.add_css_class("tafs-composer-text");
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_accepts_tab(false);
    view.set_top_margin(10);
    view.set_bottom_margin(4);
    view.set_left_margin(14);
    view.set_right_margin(14);
    view.set_widget_name(&format!("{name}.composer"));
    let placeholder = text("", 16, 400, &["tafs-dim"]);
    placeholder.set_can_target(false);
    placeholder.set_halign(gtk::Align::Start);
    placeholder.set_valign(gtk::Align::Start);
    placeholder.set_margin_start(14);
    placeholder.set_margin_top(10);
    placeholder.set_accessible_role(gtk::AccessibleRole::Presentation);
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_hscrollbar_policy(gtk::PolicyType::Never);
    // One line high, growing with the words up to about six lines, then scrolling.
    scroll.set_propagate_natural_height(true);
    scroll.set_min_content_height(30);
    scroll.set_max_content_height(160);
    scroll.set_vscrollbar_policy(gtk::PolicyType::External);
    // The words in a frame of their own, which gives them the height they need. Straight in the scroller, the text scrolled itself
    // as its second line was written, before the box had grown for it, and its first line stayed out of sight.
    let frame = gtk::Viewport::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
    frame.set_child(Some(&view));
    scroll.set_child(Some(&frame));
    follow_the_caret(&view, &scroll.vadjustment());
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&scroll));
    overlay.add_overlay(&placeholder);
    field.append(&overlay);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.set_margin_start(8);
    row.set_margin_end(8);
    row.set_margin_bottom(8);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    row.append(&spacer);
    let send = gtk::Button::new();
    send.add_css_class("tafs-send");
    if whose == Whose::Taf {
        send.add_css_class("brand");
    }
    // `arrow.up`, as the iPad's send.
    send.set_child(Some(&symbol("tafs-arrow-up-symbolic", 16)));
    send.set_widget_name(&format!("{name}.send"));
    let stop = gtk::Button::new();
    stop.add_css_class("tafs-stop");
    stop.set_child(Some(&symbol("media-playback-stop-symbolic", 14)));
    stop.set_widget_name(&format!("{name}.stop"));
    row.append(&send);
    row.append(&stop);
    field.append(&row);
    both.append(&field);
    bar.append(&both);
    Composer {
        bar,
        offline,
        offline_words,
        row,
        view,
        placeholder,
        send,
        stop,
    }
}

impl Composer {
    /// The line while there's no internet, with `waiting` messages that go once it's back; gone when it is.
    pub fn internet(&self, w: &tafs_core::words::WordBook, waiting: usize) {
        let words = tafs_core::waiting::line(crate::internet::here(), waiting)
            .and_then(|key| w.line(key).ok());
        self.offline.set_visible(words.is_some());
        self.offline_words.set_label(&words.unwrap_or_default());
    }

    pub fn draft(&self) -> String {
        let b = self.view.buffer();
        b.text(&b.start_iter(), &b.end_iter(), false).to_string()
    }

    pub fn set_draft(&self, words: &str) {
        self.view.buffer().set_text(words);
    }

    /// Its words and its button: Stop while the agent works and nothing is written, else Send,
    /// dimmed while there's nothing to send. With the chat's files (`FileTray`): files ready to go
    /// make Send sendable without words; while one is still going up, or files wait for the agent
    /// to finish, Send waits, its words `held`.
    pub fn show_with(
        &self,
        placeholder: &str,
        send: &str,
        stop: &str,
        thinking: bool,
        files: Option<(bool, Option<&str>)>,
    ) {
        let draft = self.draft();
        let (ready, held) = files.unwrap_or((false, None));
        let empty = draft.trim().is_empty() && !ready;
        self.placeholder.set_label(placeholder);
        self.placeholder.set_visible(draft.is_empty());
        self.view
            .update_property(&[gtk::accessible::Property::Placeholder(placeholder)]);
        self.stop.set_visible(thinking && empty);
        self.stop
            .update_property(&[gtk::accessible::Property::Label(stop)]);
        self.send.set_visible(!(thinking && empty));
        self.send.set_sensitive(!empty && held.is_none());
        self.send
            .update_property(&[gtk::accessible::Property::Label(held.unwrap_or(send))]);
    }

    /// ⌘↩ sends and ⌘. stops, as on the iPad's keyboard: Ctrl here.
    pub fn keys(&self, send: impl Fn() + 'static, stop: impl Fn() + 'static) {
        let keys = gtk::EventControllerKey::new();
        let (send_button, stop_button) = (self.send.clone(), self.stop.clone());
        keys.connect_key_pressed(move |_, key, _, state| {
            if !state.contains(gtk::gdk::ModifierType::CONTROL_MASK) {
                return glib::Propagation::Proceed;
            }
            match key {
                gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => {
                    if send_button.is_visible() && send_button.is_sensitive() {
                        send();
                    }
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::period => {
                    if stop_button.is_visible() {
                        stop();
                    }
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        self.view.add_controller(keys);
    }
}

/// The owner's words on the right, on the brand sweep (`ChatBubble`), and under them that they
/// answered the card above.
pub fn owner(words: &str, answered: Option<&str>, steered: bool) -> gtk::Widget {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
    let bubble = text(words, 15, 400, &["tafs-owner-bubble"]);
    if steered {
        bubble.add_css_class("steered");
    }
    bubble.set_halign(gtk::Align::End);
    bubble.set_margin_start(48);
    bubble.set_selectable(true);
    bubble.set_max_width_chars(60);
    v.append(&bubble);
    if let Some(a) = answered {
        let l = text(a, 12, 400, &["tafs-dim"]);
        l.set_xalign(1.0);
        v.append(&l);
    }
    v.upcast()
}

/// The agent's words full width, with no bubble, its Markdown as formatting, under its work
/// folded to "Worked for".
/// `MessageFiles`: the files sent with a message, under it at the end: its photos as pictures (`photos::grid`), then any
/// other, each its icon and name on the panel colour, opened by the desktop at a tap.
pub fn message_files(
    w: &std::rc::Rc<tafs_core::words::WordBook>,
    files: &[tafs_core::coach::Attachment],
    at: &chrono::DateTime<chrono::Utc>,
    attach: &std::rc::Rc<crate::attach::Attach>,
) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    v.set_halign(gtk::Align::End);
    let (photos, files) = tafs_core::photos::apart(files);
    if !photos.is_empty() {
        let sent = tafs_core::photos::sent(w, at, &chrono::Utc::now()).unwrap_or_default();
        v.append(&crate::photos::grid(w, &sent, &photos, &attach.reader()));
    }
    for f in &files {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.append(&crate::attach::file_icon(&f.media_type, None));
        // Its whole name up to 32 characters, then cut with "…".
        let name = crate::widgets::one_line(&f.name, 14, 500, &["tafs-ink"]);
        let shown = f.name.chars().count().min(32) as i32;
        name.set_width_chars(shown);
        name.set_max_width_chars(shown);
        row.append(&name);
        let b = gtk::Button::new();
        b.set_child(Some(&row));
        b.add_css_class("tafs-message-file");
        b.set_widget_name("chat.message-file");
        let label = w
            .get("chat.file.open", &[("name", &f.name)])
            .unwrap_or_default();
        b.update_property(&[gtk::accessible::Property::Label(&label)]);
        b.set_tooltip_text(Some(&label));
        let (attach, f) = (attach.clone(), f.clone());
        b.connect_clicked(move |b| attach.open_sent(&f, b));
        v.append(&b);
    }
    v
}

pub fn answer(w: &WordBook, work: Option<&WorkLines>, words: &str, from: LinkFrom) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if let Some(work) = work {
        v.append(&work_summary(work));
    }
    v.append(&answer_body(w, words, from));
    v
}

/// An answer that's whole, Coach's or a taf's: its words, and its tables as tables.
pub fn answer_body(w: &WordBook, words: &str, from: LinkFrom) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    for part in tafs_core::coach_lines::answer_parts(words) {
        match part {
            AnswerPart::Words(words) => v.append(&answer_words(w, &words, from)),
            AnswerPart::Table(rows) => v.append(&answer_table(w, &rows, from)),
        }
    }
    v
}

/// A table in an answer (`MarkdownTable`): its header in bold with a line under it, each cell's words wrapping in their
/// column; wider than the chat, it scrolls sideways by itself.
fn answer_table(w: &WordBook, rows: &[Vec<String>], from: LinkFrom) -> gtk::Widget {
    let grid = gtk::Grid::new();
    grid.set_column_spacing(16);
    grid.set_row_spacing(6);
    // The columns share a chat's usual width, so the last one is in sight: three of them wrap sooner than two.
    let widest = (54 / rows[0].len().max(1) as i32).clamp(12, 28);
    for (y, row) in rows.iter().enumerate() {
        // The header, the line under it, then the rows.
        let y = if y == 0 { 0 } else { y as i32 + 1 };
        for (x, cell) in row.iter().enumerate() {
            let words = if y == 0 {
                format!("**{}**", cell.replace("**", ""))
            } else {
                cell.clone()
            };
            let l = answer_words(w, if cell.is_empty() { "" } else { &words }, from);
            l.set_valign(gtk::Align::Start);
            l.set_hexpand(false);
            l.set_max_width_chars(widest);
            l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            l.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
            // Its natural width is its least: a scrolled area takes its height from the least width, where each word
            // stood on a line of its own, and a screen of nothing followed the table.
            let (_, width, ..) = l.measure(gtk::Orientation::Horizontal, -1);
            l.set_size_request(width, -1);
            grid.attach(&l, x as i32, y, 1, 1);
        }
    }
    let line = gtk::Separator::new(gtk::Orientation::Horizontal);
    grid.attach(&line, 0, 1, rows[0].len() as i32, 1);
    let s = gtk::ScrolledWindow::new();
    s.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    s.set_propagate_natural_height(true);
    s.set_child(Some(&grid));
    s.set_widget_name("chat.answer-table");
    s.upcast()
}

/// The answer's words alone: Markdown as Pango markup, 16, selectable. Its links are links, each
/// click answered here (`follow`), never by GTK's own opening.
pub fn answer_words(w: &WordBook, words: &str, from: LinkFrom) -> gtk::Label {
    let l = text("", 16, 400, &["tafs-ink"]);
    let w = w.clone();
    l.connect_activate_link(move |label, address| {
        follow(&w, label.upcast_ref(), address, from);
        glib::Propagation::Stop
    });
    // Its size alone: a weight over the whole would undo the words' own bold.
    let attrs = gtk::pango::AttrList::new();
    attrs.insert(gtk::pango::AttrSize::new_size_absolute(
        16 * gtk::pango::SCALE,
    ));
    l.set_attributes(Some(&attrs));
    l.set_markup(&tafs_core::coach_lines::linked_markup(words));
    l.set_selectable(true);
    l.set_margin_top(2);
    l.set_margin_bottom(2);
    l
}

/// How much of an answer being written shows: none until it streams, then the characters shown so
/// far, kept across redraws so each new piece goes on from where the last stopped.
pub type Shown = std::rc::Rc<std::cell::Cell<Option<usize>>>;

/// `SteadyMarkdown`: an answer streaming in, shown at an even pace rather than in the bursts it
/// arrives in, catching up within a few frames, with what it's in the middle of closed so no
/// Markdown symbol shows on the way. With animations off, all of it at once.
pub fn steady_answer_words(w: &WordBook, words: &str, shown: &Shown, from: LinkFrom) -> gtk::Label {
    let l = answer_words(w, "", from);
    let healed = tafs_core::coach_lines::healed(words);
    // Paced over what was written, each step healed: the last step is the whole answer, healed.
    let target = words.chars().count();
    let animates = gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations());
    let draw = |l: &gtk::Label, n: usize| {
        l.set_markup(&tafs_core::coach_lines::revealed_markup(words, n));
    };
    if !animates {
        shown.set(Some(target));
        l.set_markup(&tafs_core::coach_lines::linked_markup(&healed));
        return l;
    }
    // The first words show at once; what comes after, paced.
    let mut at = shown.get().unwrap_or(target).min(target);
    shown.set(Some(at));
    draw(&l, at);
    if at < target {
        let (weak, shown, words) = (l.downgrade(), shown.clone(), words.to_string());
        glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
            let Some(l) = weak.upgrade() else {
                return glib::ControlFlow::Break;
            };
            // The iPad's step: at least two, else a sixth of what's left, rounded up.
            at = target.min(at + 2.max((target - at).div_ceil(6)));
            shown.set(Some(at));
            l.set_markup(&tafs_core::coach_lines::revealed_markup(&words, at));
            if at >= target {
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }
    l
}

/// `RevealingBubble`'s words: an answer that came with no stream, shown letter by letter as it
/// arrives, about 400 characters a second and two seconds at most, from where `shown` stands (kept
/// across redraws); what it's in the middle of closed on the way. With animations off, at once.
/// `whole` hears once it has all been shown by this reveal.
pub fn revealed_answer_words(
    w: &WordBook,
    words: &str,
    shown: &Shown,
    whole: std::rc::Rc<dyn Fn()>,
    from: LinkFrom,
) -> gtk::Label {
    let l = answer_words(w, "", from);
    let target = words.chars().count();
    let animates = gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations());
    if !animates || shown.get().is_some_and(|n| n >= target) {
        shown.set(Some(target));
        l.set_markup(&tafs_core::coach_lines::linked_markup(
            &tafs_core::coach_lines::healed(words),
        ));
        return l;
    }
    let step = 8.max(target / 120);
    let at = shown.get().unwrap_or(0).min(target);
    shown.set(Some(at));
    l.set_markup(&tafs_core::coach_lines::revealed_markup(words, at));
    let (weak, shown, words) = (l.downgrade(), shown.clone(), words.to_string());
    glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        let Some(l) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let at = target.min(shown.get().unwrap_or(0) + step);
        shown.set(Some(at));
        l.set_markup(&tafs_core::coach_lines::revealed_markup(&words, at));
        if at >= target {
            whole();
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
    l
}

/// The dots where the agent's words will be (`TypingBubble`, full width).
pub fn dots(answering: &str) -> gtk::Box {
    let dots = gtk::Box::new(gtk::Orientation::Horizontal, 5);
    dots.set_margin_top(8);
    dots.set_margin_bottom(8);
    for _ in 0..3 {
        let d = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        d.add_css_class("tafs-typing");
        d.set_valign(gtk::Align::Center);
        dots.append(&d);
    }
    dots.set_accessible_role(gtk::AccessibleRole::Img);
    dots.update_property(&[gtk::accessible::Property::Label(answering)]);
    dots
}

/// A run's first message, its job's instruction with its time, as a small centred note.
pub fn kickoff(note: &str) -> gtk::Widget {
    let l = text(note, 12, 400, &["tafs-dim"]);
    l.set_xalign(0.5);
    l.set_justify(gtk::Justification::Center);
    l.set_lines(2);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_margin_top(4);
    l.set_margin_bottom(4);
    l.upcast()
}

/// The header where a day starts (`ChatDayHeader`): Today, Yesterday or the date, small, dim and
/// centred, read out as a heading.
pub fn day(said: &str) -> gtk::Widget {
    let l = text(said, 12, 600, &["tafs-dim"]);
    l.set_xalign(0.5);
    l.set_justify(gtk::Justification::Center);
    l.set_margin_top(8);
    l.set_accessible_role(gtk::AccessibleRole::Heading);
    l.upcast()
}

thread_local! {
    /// GNOME's interface settings, kept while the app follows their clock.
    static CLOCK: std::cell::RefCell<Option<gtk::gio::Settings>> = const { std::cell::RefCell::new(None) };
}

/// This computer's 12- or 24-hour clock for the chat's times, as GNOME's Date & Time sets it
/// (`clock-format`), read now and each time it changes. A desktop without that setting keeps 24
/// hours.
pub fn follow_clock() {
    const SCHEMA: &str = "org.gnome.desktop.interface";
    let known = gtk::gio::SettingsSchemaSource::default()
        .and_then(|source| source.lookup(SCHEMA, true))
        .is_some_and(|schema| schema.has_key("clock-format"));
    if !known {
        return;
    }
    let settings = gtk::gio::Settings::new(SCHEMA);
    let read = |s: &gtk::gio::Settings| {
        tafs_core::chat_time::use_clock(tafs_core::chat_time::twenty_four_from(
            &s.string("clock-format"),
        ))
    };
    read(&settings);
    settings.connect_changed(Some("clock-format"), move |s, _| read(s));
    CLOCK.with(|c| c.replace(Some(settings)));
}

/// A call's turn in the chat (`Line::Said`): the person's words in their own bubble, the voice's
/// full width under its own name, never the taf's, each with the mark that it was said in a call
/// over it, small and dim. Plain text both: nothing in a turn is a link, and it has no menu.
pub fn said(voice: bool, by: Option<&str>, words: &str, mark: &str) -> gtk::Widget {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
    v.set_widget_name(if voice { "said.voice" } else { "said.owner" });
    let head = match by {
        Some(name) => format!("{name} · {mark}"),
        None => mark.to_string(),
    };
    let h = text(&head, 11, 600, &["tafs-dim"]);
    h.set_halign(if voice {
        gtk::Align::Start
    } else {
        gtk::Align::End
    });
    v.append(&h);
    if voice {
        let l = crate::widgets::written(words, 15, 400, &["tafs-ink"]);
        l.set_selectable(true);
        v.append(&l);
    } else {
        v.append(&owner(words, None, false));
    }
    v.upcast()
}

/// A message's row with when it was sent under it.
pub fn with_sent_time(row: gtk::Widget, at: &str, own: bool) -> gtk::Widget {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.append(&row);
    v.append(&sent_time(at, own));
    v.upcast()
}

/// When a message was sent (`ChatSentTime`), small and dim under it: under the person's own words
/// at their side, under the taf's or Coach's at theirs.
pub fn sent_time(at: &str, own: bool) -> gtk::Label {
    let l = text(at, 11, 400, &["tafs-dim"]);
    l.set_wrap(false);
    l.set_halign(if own {
        gtk::Align::End
    } else {
        gtk::Align::Start
    });
    l
}

/// `WorkSummary`: "Worked for 12 s ›", which opens its steps (`StepList`).
pub fn work_summary(work: &WorkLines) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let b = gtk::Button::new();
    b.add_css_class("tafs-work");
    b.set_halign(gtk::Align::Start);
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    h.append(&text(&work.summary, 13, 400, &["tafs-dim"]));
    let chevron = symbol("go-next-symbolic", 11);
    chevron.add_css_class("tafs-dim");
    h.append(&chevron);
    b.set_child(Some(&h));
    b.update_property(&[
        gtk::accessible::Property::Label(&work.accessible),
        gtk::accessible::Property::Description(&work.shows),
    ]);
    v.append(&b);
    let steps = step_list(&work.steps);
    steps.set_visible(false);
    v.append(&steps);
    let (shows, hides) = (work.shows.clone(), work.hides.clone());
    b.connect_clicked(move |b| {
        let open = !steps.is_visible();
        steps.set_visible(open);
        chevron.set_icon_name(Some(if open {
            "go-down-symbolic"
        } else {
            "go-next-symbolic"
        }));
        b.update_property(&[gtk::accessible::Property::Description(if open {
            &hides
        } else {
            &shows
        })]);
    });
    v
}

thread_local! {
    /// The work line a screen reader was last told.
    static LIVE_SAID: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// What to say of the work line now: the line when it isn't the one said last, and then it's the
/// one said; nothing for a line said already, or one with no words.
fn to_say(last: &mut String, now: &str) -> Option<String> {
    (now.trim() != last.as_str() && !now.trim().is_empty()).then(|| {
        *last = now.trim().to_owned();
        last.clone()
    })
}

/// The work of the answer streaming now (`LiveWork`): a spinner and the live line, then the steps
/// done so far.
pub fn live_work(work: &tafs_core::coach_lines::LiveWorkLines) -> gtk::Box {
    let v = gtk::Box::new(gtk::Orientation::Vertical, 6);
    v.set_widget_name("work-block");
    let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let spinner = gtk::Spinner::new();
    spinner.start();
    spinner.add_css_class("tafs-dim");
    spinner.set_size_request(12, 12);
    h.append(&spinner);
    let line = text(&work.line, 13, 400, &["tafs-dim"]);
    // A screen reader hears each new step as it comes, once: the block is drawn again at every
    // redraw, so only a line that changed is said. It's said through the window, which a screen
    // reader already knows: a label just made isn't known to it yet, and what it says is lost (the
    // voice lines say theirs through a widget that stays, for the same reason).
    if let Some(say) = LIVE_SAID.with(|l| to_say(&mut l.borrow_mut(), &work.line)) {
        line.connect_map(move |l| {
            if let Some(window) = l.root() {
                crate::reader::say(
                    window.upcast_ref::<gtk::Widget>(),
                    &say,
                    gtk::AccessibleAnnouncementPriority::Medium,
                );
            }
        });
    }
    h.append(&line);
    h.set_accessible_role(gtk::AccessibleRole::Status);
    v.append(&h);
    if !work.steps.is_empty() {
        v.append(&step_list(&work.steps));
    }
    v
}

/// `StepList`: each step with its mark, in its past words, and its note.
fn step_list(rows: &[tafs_core::coach_lines::StepRow]) -> gtk::Box {
    let steps = gtk::Box::new(gtk::Orientation::Vertical, 4);
    steps.add_css_class("tafs-step-list");
    for row in rows {
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let (icon, class) = match row.status {
            StepStatus::Done => ("tafs-checkmark-symbolic", "tafs-dim"),
            StepStatus::Error => ("dialog-error-symbolic", "tafs-no"),
            StepStatus::NotMade => ("edit-undo-symbolic", "tafs-dim"),
            StepStatus::Held => (crate::widgets::icon_for("hand.raised"), "tafs-amber"),
            StepStatus::Running => ("content-loading-symbolic", "tafs-dim"),
        };
        let mark = symbol(icon, 11);
        mark.add_css_class(class);
        mark.set_size_request(14, -1);
        h.append(&mark);
        h.append(&text(&row.words, 13, 400, &["tafs-soft"]));
        if let Some(note) = &row.note {
            h.append(&text(note, 12, 400, &["tafs-dim"]));
        }
        steps.append(&h);
    }
    steps
}

/// A message's menu, on a right click or a long press: each item's words and what it does.
pub fn menu_on(widget: &impl IsA<gtk::Widget>, items: Vec<(String, std::rc::Rc<dyn Fn()>)>) {
    let widget = widget.as_ref().clone();
    let open = std::rc::Rc::new(move |x: f64, y: f64, at: &gtk::Widget| {
        let list = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let popover = gtk::Popover::new();
        for (words, act) in &items {
            let b = gtk::Button::with_label(words);
            b.add_css_class("flat");
            let (act, p) = (act.clone(), popover.clone());
            b.connect_clicked(move |_| {
                p.popdown();
                act();
            });
            list.append(&b);
        }
        popover.set_child(Some(&list));
        popover.set_parent(at);
        popover.set_has_arrow(true);
        popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        popover.connect_closed(|p| {
            let p = p.clone();
            glib::idle_add_local_once(move || p.unparent());
        });
        popover.popup();
    });
    // Before a selectable label's own menu: this is the message's.
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_SECONDARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let (open, at) = (open.clone(), widget.clone());
        click.connect_pressed(move |g, _, x, y| {
            g.set_state(gtk::EventSequenceState::Claimed);
            open(x, y, &at);
        });
    }
    widget.add_controller(click);
    let press = gtk::GestureLongPress::new();
    press.set_propagation_phase(gtk::PropagationPhase::Capture);
    {
        let at = widget.clone();
        press.connect_pressed(move |_, x, y| open(x, y, &at));
    }
    widget.add_controller(press);
}

thread_local! {
    /// For a screenshot (`--page coach-read-back`): once landed, the thread is read back to its
    /// top, so ↓ and the bar show.
    pub static READ_BACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// `--pin-check`: the chat sends a message and plays its stream's events, checking the pin
    /// as the iPad's `ChatPinUITests` does, then quits with the outcome.
    pub static PIN_CHECK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Over a thread, at its foot: the pill for what waits for the owner while it's out of view
/// (`NeedsYouPill`), and ↓ back to the latest while the thread doesn't follow, with a dot when
/// something arrived below (`unseen`). The thread follows what arrives while its latest is in
/// view (`following`); scrolling up stops that, and reaching the foot again or ↓ starts it.
pub struct Jump {
    pub overlay: gtk::Overlay,
    scroller: gtk::ScrolledWindow,
    down: gtk::Button,
    dot: gtk::Box,
    pill: gtk::Button,
    pill_words: gtk::Label,
    /// The thread follows what arrives (`following`).
    pub following: std::cell::Cell<bool>,
    unseen: std::cell::Cell<bool>,
    /// Opened, it has landed: on what waits, or at the latest.
    landed: std::cell::Cell<bool>,
    /// A draw is putting the thread back: the scroll it makes isn't the owner's.
    held: std::cell::Cell<bool>,
    waiting: std::cell::RefCell<Option<gtk::Widget>>,
    latest: (String, String),
    /// The chat pin (`pinNext`, `pinned`): a sent message at the top while the answer grows.
    pin: std::cell::RefCell<tafs_core::pin::Pin>,
    /// What the pin can hold in this draw, by id; and the ids of the last draw's.
    rows: std::cell::RefCell<Vec<(String, gtk::Widget)>>,
    last_ids: std::cell::RefCell<Vec<String>>,
    /// The room under the pinned message's turn, at the thread's foot.
    room: std::cell::RefCell<Option<gtk::Box>>,
    /// Where the pin puts the view when its room wasn't laid out yet (the view can't scroll that
    /// far until it is): set once the thread is long enough, unless the owner scrolls first.
    wanted: std::cell::Cell<Option<f64>>,
}

impl Jump {
    pub fn new(w: &WordBook, scroller: &gtk::ScrolledWindow) -> std::rc::Rc<Jump> {
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(scroller));
        overlay.set_vexpand(true);
        let foot = gtk::Box::new(gtk::Orientation::Vertical, 8);
        // As wide as what it shows, so the rest of the thread under it still takes a click.
        foot.set_valign(gtk::Align::End);
        foot.set_halign(gtk::Align::Center);
        foot.set_margin_bottom(10);
        let pill = gtk::Button::new();
        pill.add_css_class("tafs-needs-pill");
        pill.set_margin_start(16);
        pill.set_margin_end(16);
        pill.set_halign(gtk::Align::Center);
        pill.set_widget_name("needs-you-pill");
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        mark.add_css_class("tafs-dot");
        mark.set_valign(gtk::Align::Center);
        row.append(&mark);
        let pill_words = text("", 14, 600, &["tafs-ink"]);
        pill_words.set_ellipsize(gtk::pango::EllipsizeMode::End);
        pill_words.set_hexpand(true);
        row.append(&pill_words);
        let up = symbol("go-up-symbolic", 13);
        up.add_css_class("tafs-dim");
        row.append(&up);
        pill.set_child(Some(&row));
        if let Ok(hint) = w.line("coach.shows_it") {
            pill.update_property(&[gtk::accessible::Property::Description(&hint)]);
        }
        pill.set_visible(false);
        foot.append(&pill);
        let down = gtk::Button::new();
        down.add_css_class("tafs-jump");
        down.set_halign(gtk::Align::Center);
        down.set_widget_name("jump-latest");
        let over = gtk::Overlay::new();
        let arrow = symbol("go-down-symbolic", 15);
        arrow.add_css_class("tafs-ink");
        over.set_child(Some(&arrow));
        let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        dot.add_css_class("tafs-jump-dot");
        dot.set_halign(gtk::Align::End);
        dot.set_valign(gtk::Align::Start);
        dot.set_visible(false);
        over.add_overlay(&dot);
        down.set_child(Some(&over));
        down.set_visible(false);
        foot.append(&down);
        overlay.add_overlay(&foot);
        let j = std::rc::Rc::new(Jump {
            overlay,
            scroller: scroller.clone(),
            down,
            dot,
            pill,
            pill_words,
            following: std::cell::Cell::new(true),
            unseen: std::cell::Cell::new(false),
            landed: std::cell::Cell::new(false),
            held: std::cell::Cell::new(false),
            waiting: std::cell::RefCell::new(None),
            latest: (
                w.line("chat.jump_to_latest").unwrap_or_default(),
                w.line("chat.jump_latest_something_new").unwrap_or_default(),
            ),
            pin: Default::default(),
            rows: Default::default(),
            last_ids: Default::default(),
            room: Default::default(),
            wanted: Default::default(),
        });
        // The owner scrolling, by wheel, touchpad or the scrollbar: the view is theirs, and a
        // pinned message stays where they leave it.
        {
            let jw = std::rc::Rc::downgrade(&j);
            let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
            wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
            wheel.connect_scroll(move |_, _, _| {
                if let Some(j) = jw.upgrade() {
                    j.touched();
                }
                glib::Propagation::Proceed
            });
            scroller.add_controller(wheel);
            let jw = std::rc::Rc::downgrade(&j);
            let bar = gtk::GestureClick::new();
            bar.set_propagation_phase(gtk::PropagationPhase::Capture);
            bar.connect_pressed(move |_, _, _, _| {
                if let Some(j) = jw.upgrade() {
                    j.touched();
                }
            });
            scroller.vscrollbar().add_controller(bar);
        }
        {
            let jw = std::rc::Rc::downgrade(&j);
            j.down.connect_clicked(move |_| {
                if let Some(j) = jw.upgrade() {
                    j.to_latest();
                }
            });
        }
        {
            let jw = std::rc::Rc::downgrade(&j);
            j.pill.connect_clicked(move |_| {
                if let Some(j) = jw.upgrade() {
                    let target = j.waiting.borrow().clone();
                    if let Some(t) = target {
                        j.to(&t);
                    }
                }
            });
        }
        // Scrolled, by the owner or by the thread: it follows while its latest is in view.
        {
            let jw = std::rc::Rc::downgrade(&j);
            scroller.vadjustment().connect_value_changed(move |_| {
                if let Some(j) = jw.upgrade() {
                    if !j.held.get() {
                        let bottom = j.at_bottom();
                        // A pinned message stays at the top: seeing the foot under it doesn't
                        // make the thread follow what arrives.
                        j.following.set(bottom && j.pin.borrow().pinned().is_none());
                        if bottom {
                            j.unseen.set(false);
                        }
                    }
                    j.refresh();
                }
            });
        }
        {
            let jw = std::rc::Rc::downgrade(&j);
            scroller.vadjustment().connect_changed(move |adj| {
                if let Some(j) = jw.upgrade() {
                    j.place_wanted(adj);
                    j.keep_room();
                    j.keep_following();
                    j.refresh();
                }
            });
        }
        j.refresh();
        j
    }

    /// The thread's latest is in view: its foot, above the room under a pinned turn.
    pub fn at_bottom(&self) -> bool {
        let adj = self.scroller.vadjustment();
        let room = self
            .room
            .borrow()
            .as_ref()
            .map_or(0.0, |r| f64::from(r.height()));
        adj.value() + adj.page_size() >= adj.upper() - room - 24.0
    }

    /// A call ended: the chat at its latest, following, and nothing sent before it takes the top
    /// (`Pin::call_ended`), as Android and the iPhone land after End call.
    pub fn call_ended(&self) {
        self.pin.borrow_mut().call_ended();
        self.to_latest();
    }

    /// ↓: to the latest, following again; a pinned message is let go.
    pub fn to_latest(&self) {
        self.pin.borrow_mut().release();
        if let Some(room) = self.room.borrow_mut().take() {
            room.set_size_request(-1, 0);
        }
        self.following.set(true);
        self.unseen.set(false);
        let adj = self.scroller.vadjustment();
        adj.set_value(adj.upper() - adj.page_size());
        self.refresh();
    }

    /// The pill: what waits, in the middle of the view, the thread no longer following.
    pub fn to(&self, target: &gtk::Widget) {
        let Some(child) = content(&self.scroller) else {
            return;
        };
        let Some(at) = target.compute_point(&child, &gtk::graphene::Point::new(0.0, 0.0)) else {
            return;
        };
        let adj = self.scroller.vadjustment();
        let middle = f64::from(at.y()) + f64::from(target.height()) / 2.0;
        let value = (middle - adj.page_size() / 2.0).clamp(0.0, adj.upper() - adj.page_size());
        adj.set_value(value);
        self.following.set(self.at_bottom());
        self.refresh();
    }

    /// What waits for the owner now, and the pill's words for it; none takes the pill away.
    pub fn waiting(&self, waits: Option<(&str, gtk::Widget)>) {
        match waits {
            Some((words, widget)) => {
                self.pill_words.set_label(words);
                self.pill
                    .update_property(&[gtk::accessible::Property::Label(words)]);
                *self.waiting.borrow_mut() = Some(widget);
            }
            None => *self.waiting.borrow_mut() = None,
        }
        self.refresh();
    }

    /// Something new arrived below while the thread didn't follow.
    pub fn arrived(&self) {
        if !self.following.get() {
            self.unseen.set(true);
            self.refresh();
        }
    }

    /// A draw is about to take the thread down and put it back: until `place`, a scroll isn't the
    /// owner's.
    pub fn hold(&self) {
        self.held.set(true);
    }

    /// Where a draw puts the view: opened, it lands once the thread is in (`ready`) on what waits
    /// (in the middle, unless it's among the last few items, which the latest shows) or at the
    /// latest; then the latest while following, else where it was.
    pub fn put(&self, keep: f64, ready: bool, near_end: bool) {
        let value = self.place(keep, ready, near_end);
        self.scroller.vadjustment().set_value(value);
        self.refresh();
    }

    fn place(&self, keep: f64, ready: bool, near_end: bool) -> f64 {
        self.held.set(false);
        let adj = self.scroller.vadjustment();
        let latest = adj.upper() - adj.page_size();
        if !self.landed.get() && !ready {
            self.following.set(true);
            return latest;
        }
        if !self.landed.replace(true) {
            if READ_BACK.with(|r| r.replace(false)) {
                self.following.set(false);
                return 0.0;
            }
            if let (Some(target), false) = (self.waiting.borrow().clone(), near_end) {
                if let Some(child) = content(&self.scroller) {
                    if let Some(at) =
                        target.compute_point(&child, &gtk::graphene::Point::new(0.0, 0.0))
                    {
                        let middle = f64::from(at.y()) + f64::from(target.height()) / 2.0;
                        self.following.set(false);
                        return (middle - adj.page_size() / 2.0).clamp(0.0, latest.max(0.0));
                    }
                }
            }
            self.following.set(true);
            return latest;
        }
        if self.following.get() {
            latest
        } else {
            keep
        }
    }

    /// The owner scrolled.
    fn touched(&self) {
        self.wanted.set(None);
        self.pin.borrow_mut().touch();
        if self.pin.borrow().pinned().is_none() {
            return;
        }
        self.following.set(false);
    }

    /// Send: the next message the owner sends goes to the top and stays (`pinNext`).
    pub fn sent(&self, words: &str) {
        let before = self.last_ids.borrow().clone();
        self.pin.borrow_mut().sent(words, before);
    }

    /// A draw is under way: what the pin can hold is registered again as it's drawn.
    pub fn begin(&self) {
        self.rows.borrow_mut().clear();
        self.room.borrow_mut().take();
    }

    /// A row the pin can hold, as drawn: the owner's message, one not sent, or one written to the
    /// run or held by tafs cloud.
    pub fn row(&self, id: &str, widget: &impl IsA<gtk::Widget>) {
        self.rows
            .borrow_mut()
            .push((id.to_string(), widget.clone().upcast()));
    }

    /// After a draw of `column` (the thread's rows, in order) with these candidates: the pin's
    /// move (`onChange(of: items)`), then where the view goes (`put`). A pinned message has the
    /// room under its turn at the column's foot, so it sits at the top and the answer grows into
    /// the room without anything moving.
    pub fn drawn(
        self: &std::rc::Rc<Self>,
        column: &gtk::Box,
        candidates: &[tafs_core::pin::Candidate],
        keep: f64,
        ready: bool,
        near_end: bool,
    ) {
        use tafs_core::pin::Move;
        *self.last_ids.borrow_mut() = candidates.iter().map(|c| c.id.clone()).collect();
        let mv = self.pin.borrow_mut().drawn(candidates);
        let pinned = self.pin.borrow().pinned().map(str::to_string);
        let widget = pinned.as_ref().and_then(|id| {
            self.rows
                .borrow()
                .iter()
                .find(|(r, _)| r == id)
                .map(|(_, w)| w.clone())
        });
        // The room, while something is pinned: a whole view until the turn is laid out. Only ever one: this runs once for
        // each draw, after it, so two draws in one turn (a run's end) come here twice, and a room left in the thread is one
        // that nothing sizes again: a whole empty screen under the last line.
        if let Some(left) = self.room.borrow_mut().take() {
            if let Some(thread) = left.parent().and_downcast::<gtk::Box>() {
                thread.remove(&left);
            }
        }
        if pinned.is_some() {
            let room = gtk::Box::new(gtk::Orientation::Vertical, 0);
            room.set_widget_name("pin-room");
            room.set_size_request(-1, self.scroller.height().max(1));
            column.append(&room);
            *self.room.borrow_mut() = Some(room);
        }
        match (mv, widget) {
            (Move::ToLatest, _) => {
                self.held.set(false);
                self.landed.set(true);
                self.to_latest();
            }
            (Move::Pin { .. } | Move::Repin { .. }, Some(w)) => {
                self.held.set(false);
                self.landed.set(true);
                self.following.set(false);
                self.pin_to_top(w);
            }
            _ => {
                if pinned.is_some() {
                    self.following.set(false);
                }
                self.put(keep, ready, near_end);
                // Not pinned to the top again (the owner has scrolled), so nothing else sizes the room once
                // the rows are laid out: left at a whole view, the thread scrolls away to an empty screen.
                if let Some(w) = self.pinned_widget() {
                    let j = std::rc::Rc::downgrade(self);
                    Self::as_rows_settle(move || {
                        if let Some(j) = j.upgrade() {
                            j.held.set(true);
                            j.size_room(&w);
                            j.held.set(false);
                        }
                    });
                }
            }
        }
    }

    /// `f` once the layout is done, and again as the rows settle.
    fn as_rows_settle(f: impl Fn() + Clone + 'static) {
        glib::idle_add_local_once(f.clone());
        for ms in [100, 350, 700] {
            glib::timeout_add_local_once(std::time::Duration::from_millis(ms), f.clone());
        }
    }

    fn pinned_widget(&self) -> Option<gtk::Widget> {
        let pin = self.pin.borrow();
        let id = pin.pinned()?;
        self.rows
            .borrow()
            .iter()
            .find(|(r, _)| r == id)
            .map(|(_, w)| w.clone())
    }

    /// The room under the pinned turn: the view less the turn (`PinnedTurn.room`).
    fn size_room(&self, pinned: &gtk::Widget) -> Option<f64> {
        let room = self.room.borrow().clone()?;
        let column = room.parent()?;
        let top = pinned.compute_point(&column, &gtk::graphene::Point::new(0.0, 0.0))?;
        let foot = room.compute_point(&column, &gtk::graphene::Point::new(0.0, 0.0))?;
        let view = self.scroller.vadjustment().page_size();
        let height =
            tafs_core::pin::room(view, Some(f64::from(top.y())), Some(f64::from(foot.y())));
        room.set_size_request(-1, height.round() as i32);
        Some(f64::from(top.y()))
    }

    /// Whether the room is what the pinned turn, as laid out, leaves of the view (the pin's check).
    fn room_fits(&self) -> bool {
        let (Some(pinned), Some(room)) = (self.pinned_widget(), self.room.borrow().clone()) else {
            return false;
        };
        let top = |w: &gtk::Widget| {
            let p = w.compute_point(&room.parent()?, &gtk::graphene::Point::new(0.0, 0.0))?;
            Some(f64::from(p.y()))
        };
        let view = self.scroller.vadjustment().page_size();
        let want = tafs_core::pin::room(view, top(&pinned), top(room.upcast_ref()));
        (f64::from(room.height()) - want).abs() < 2.0
    }

    /// How many rooms stand in the thread (the pin's check): one, while something is pinned.
    fn rooms(&self) -> usize {
        let mut next = self
            .room
            .borrow()
            .as_ref()
            .and_then(|r| r.parent()?.first_child());
        std::iter::from_fn(|| {
            let at = next.take()?;
            next = at.next_sibling();
            Some(at)
        })
        .filter(|w| w.widget_name() == "pin-room")
        .count()
    }

    /// The thread's length changed: the room is what the pinned turn leaves of the view again, whenever the layout that changed
    /// it came. Sized only at set moments after a draw, one laid out later stayed a whole view, and a short chat scrolled away
    /// to an empty screen.
    fn keep_room(self: &std::rc::Rc<Self>) {
        let j = std::rc::Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            let Some(j) = j.upgrade() else { return };
            let Some(pinned) = j.pinned_widget() else {
                return;
            };
            if j.room.borrow().is_none() || j.room_fits() {
                return;
            }
            let held = j.held.replace(true);
            j.size_room(&pinned);
            j.held.set(held);
        });
    }

    /// `pinToTop`: the pinned message at the top of the view, once its room is laid out, and
    /// again as the rows settle, unless the owner has scrolled meanwhile.
    fn pin_to_top(self: &std::rc::Rc<Self>, widget: gtk::Widget) {
        let place = {
            let j = std::rc::Rc::downgrade(self);
            move || {
                let Some(j) = j.upgrade() else { return };
                if j.pin.borrow().touched || j.pin.borrow().pinned().is_none() {
                    return;
                }
                if let Some(top) = j.size_room(&widget) {
                    let adj = j.scroller.vadjustment();
                    // A margin above it, as the thread's own top.
                    let want = (top - 12.0).max(0.0);
                    let end = (adj.upper() - adj.page_size()).max(0.0);
                    // Past the end while the room isn't laid out yet: there once it is.
                    j.wanted.set((want > end + 0.5).then_some(want));
                    j.held.set(true);
                    adj.set_value(want.min(end));
                    j.held.set(false);
                    j.refresh();
                }
            }
        };
        Self::as_rows_settle(place);
    }

    /// The thread grew while following, with no pin waiting for its place: back to its foot. Its
    /// length changes without a scroll when something under the last line takes room after the
    /// view landed (Talk's room, once the voice read is in), and the latest would then sit under it.
    /// It runs once the layout that changed the length is done: a value set during that layout
    /// moves the adjustment but not the thread, which stays drawn where it was until the next one.
    fn keep_following(self: &std::rc::Rc<Self>) {
        let j = std::rc::Rc::downgrade(self);
        glib::idle_add_local_once(move || {
            let Some(j) = j.upgrade() else { return };
            if j.held.get() || !j.following.get() || j.wanted.get().is_some() {
                return;
            }
            if j.pin.borrow().pinned().is_some() {
                return;
            }
            let adj = j.scroller.vadjustment();
            let end = (adj.upper() - adj.page_size()).max(0.0);
            j.held.set(true);
            adj.set_value(end);
            j.held.set(false);
            if let Some(view) = j.scroller.child() {
                view.queue_allocate();
            }
        });
    }

    /// The pin's place, once the thread is long enough for it (`wanted`).
    fn place_wanted(&self, adj: &gtk::Adjustment) {
        let Some(want) = self.wanted.get() else {
            return;
        };
        let pin = self.pin.borrow();
        if pin.touched || pin.pinned().is_none() {
            self.wanted.set(None);
            return;
        }
        drop(pin);
        let end = (adj.upper() - adj.page_size()).max(0.0);
        if want <= end + 0.5 {
            self.wanted.set(None);
            self.held.set(true);
            adj.set_value(want.min(end));
            self.held.set(false);
            // Set while the view is being laid out (its length just changed), which doesn't lay
            // it out again by itself: once that's done, it's laid out at the new place.
            if let Some(view) = self.scroller.child() {
                glib::idle_add_local_full(glib::Priority::HIGH, move || {
                    view.queue_allocate();
                    glib::ControlFlow::Break
                });
            }
        }
    }

    /// What the pin is doing, for the pin's check: its message, if any.
    pub fn pinned(&self) -> Option<String> {
        self.pin.borrow().pinned().map(str::to_string)
    }

    /// How far the pinned message is from the top of the view, as laid out.
    pub fn pinned_offset(&self) -> Option<f64> {
        let w = self.pinned_widget()?;
        let at = w.compute_point(&self.scroller, &gtk::graphene::Point::new(0.0, 0.0))?;
        Some(f64::from(at.y()))
    }

    /// Where the pinned message's foot is in the view.
    fn pinned_foot(&self) -> Option<f64> {
        let w = self.pinned_widget()?;
        let at = w.compute_point(&self.scroller, &gtk::graphene::Point::new(0.0, 0.0))?;
        Some(f64::from(at.y()) + f64::from(w.height()))
    }

    /// Opened again (another conversation): it lands again.
    pub fn reland(&self) {
        self.landed.set(false);
        self.following.set(true);
        self.unseen.set(false);
    }

    /// The pill while what waits is out of view; ↓ while the latest is out of view and the thread
    /// doesn't follow, with its dot for something new.
    fn refresh(&self) {
        let adj = self.scroller.vadjustment();
        let waits_out_of_view = self.waiting.borrow().as_ref().is_some_and(|t| {
            let Some(child) = content(&self.scroller) else {
                return false;
            };
            let Some(at) = t.compute_point(&child, &gtk::graphene::Point::new(0.0, 0.0)) else {
                return false;
            };
            let (top, h) = (f64::from(at.y()), f64::from(t.height()));
            out_of_view(top, h, adj.value(), adj.page_size())
        });
        self.pill.set_visible(waits_out_of_view);
        let down = !self.at_bottom() && !self.following.get();
        self.down.set_visible(down);
        self.dot.set_visible(down && self.unseen.get());
        let label = if self.unseen.get() {
            &self.latest.1
        } else {
            &self.latest.0
        };
        self.down
            .update_property(&[gtk::accessible::Property::Label(label)]);
        self.down.set_tooltip_text(Some(label));
    }
}

/// What a scroller scrolls: the thread, whose places are the scroll's own. The scroller's child is the viewport GTK puts
/// around it, and a place in that moves with the scroll: read there, a card in view was called out of view, and its pill
/// lay over the button it points to.
fn content(scroller: &gtk::ScrolledWindow) -> Option<gtk::Widget> {
    let child = scroller.child()?;
    match child.downcast_ref::<gtk::Viewport>() {
        Some(view) => view.child(),
        None => Some(child),
    }
}

/// What floats over a chat's foot, the round arrow and the pill for what waits, with a margin over it.
const FLOATING: f64 = 116.0;

/// Where to scroll so that something whose top is in view stands clear of what floats over the chat's foot: none when it
/// does already, or when the owner is reading somewhere else. Its top never leaves the view for it.
fn lift(top: f64, h: f64, value: f64, page: f64) -> Option<f64> {
    let seen = h > 0.0 && top >= value && top < value + page;
    let to = (top + h + FLOATING - page).min(top);
    (seen && to > value + 0.5).then_some(to)
}

/// `widget`, grown under the person's own press, brought clear of what floats over its chat (`lift`), once it's laid out.
pub fn bring_clear(widget: &impl IsA<gtk::Widget>) {
    let w = widget.clone().upcast::<gtk::Widget>().downgrade();
    glib::timeout_add_local_once(std::time::Duration::from_millis(100), move || {
        let Some(w) = w.upgrade() else { return };
        let Some(scroller) = w
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        else {
            return;
        };
        let at = content(&scroller)
            .and_then(|c| w.compute_point(&c, &gtk::graphene::Point::new(0.0, 0.0)));
        let adj = scroller.vadjustment();
        if let Some(to) = at.and_then(|at| {
            lift(
                f64::from(at.y()),
                f64::from(w.height()),
                adj.value(),
                adj.page_size(),
            )
        }) {
            adj.set_value(to.min(adj.upper() - adj.page_size()));
        }
    });
}

/// Whether a card at `top` in the thread, `h` high, has no part in the view.
fn out_of_view(top: f64, h: f64, value: f64, page: f64) -> bool {
    h > 0.0 && (top + h <= value || top >= value + page)
}

/// A click on a link in an answer, as the iPad's `PageLinkGuard`: what `chat_links` refuses says
/// it won't open, with the site, the whole address and Cancel alone; one that asks names the site
/// on its own line, then the whole address, with Open and Cancel; Coach's plain answer opens it at
/// once. What opens is the address as serialized, the one the question showed, checked again just
/// before it opens.
fn follow(w: &WordBook, over: &gtk::Widget, address: &str, from: LinkFrom) {
    use adw::prelude::{AdwDialogExt, AlertDialogExt};
    let step = tafs_core::chat_links::step(address, from);
    if step == LinkStep::Open {
        launch(over, address);
        return;
    }
    let l = |k: &str| w.line(k).unwrap_or_default();
    let title = if step == LinkStep::Blocked {
        tafs_core::chat_links::blocked_title(w)
    } else {
        tafs_core::chat_links::title(w)
    };
    let ask = adw::AlertDialog::new(
        title.ok().as_deref(),
        tafs_core::chat_links::message(w, address, from)
            .ok()
            .as_deref(),
    );
    ask.add_response("cancel", &l("common.cancel"));
    if let Some(open) = tafs_core::chat_links::open(w, address).ok().flatten() {
        ask.add_response("open", &open);
        ask.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    }
    ask.set_default_response(Some("cancel"));
    ask.set_close_response("cancel");
    let (address, at) = (address.to_string(), over.downgrade());
    ask.connect_response(None, move |_, answer| {
        if let (true, Some(at)) = (answer == "open", at.upgrade()) {
            launch(&at, &address);
        }
    });
    ask.present(Some(over));
}

/// Opens `address` in the browser, only when `chat_links` lets it open, as serialized.
fn launch(over: &gtk::Widget, address: &str) {
    let Some(opens) = tafs_core::chat_links::opening(address) else {
        return;
    };
    let window = over.root().and_downcast::<gtk::Window>();
    gtk::UriLauncher::new(&opens).launch(window.as_ref(), gtk::gio::Cancellable::NONE, |_| {});
}

#[cfg(test)]
mod tests {
    use super::{lift, out_of_view};

    /// A card 1,000 high at 400 in a thread, the view 700 high: any part of it in view is in view.
    #[test]
    fn a_card_with_a_part_in_view_has_no_pill() {
        for (value, out) in [
            (0.0, false),
            (700.0, false),
            (1399.0, false),
            (1400.0, true),
        ] {
            assert_eq!(out_of_view(400.0, 1000.0, value, 700.0), out, "{value}");
        }
        assert!(out_of_view(700.0, 100.0, 0.0, 700.0), "just below");
        assert!(!out_of_view(0.0, 0.0, 500.0, 700.0), "not laid out yet");
        // An ask that opened at the view's foot is lifted clear of what floats there, and no further.
        assert_eq!(lift(600.0, 100.0, 0.0, 700.0), Some(116.0));
        assert_eq!(lift(400.0, 100.0, 0.0, 700.0), None, "clear already");
        assert_eq!(
            lift(900.0, 100.0, 0.0, 700.0),
            None,
            "they're reading above it"
        );
        assert_eq!(
            lift(100.0, 100.0, 500.0, 700.0),
            None,
            "they're reading below it"
        );
        assert_eq!(
            lift(300.0, 900.0, 0.0, 700.0),
            Some(300.0),
            "its top stays in view"
        );
        assert_eq!(lift(0.0, 0.0, 0.0, 700.0), None, "not laid out yet");
    }

    /// The places compared with the scroll are the thread's own, everywhere here: in the scroller's child they move with it.
    #[test]
    fn no_place_is_read_in_the_scrollers_own_child() {
        let this = include_str!("chat.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        for (at, _) in this.match_indices("compute_point(&child") {
            let before = &this[..at];
            let from = before.rfind("let Some(child) = ").unwrap();
            assert!(
                before[from..].starts_with("let Some(child) = content(&self.scroller)"),
                "{}",
                &before[from..from + 60]
            );
        }
        assert_eq!(this.matches("= content(&self.scroller)").count(), 3);
    }

    /// The text in the scroller by itself moved before its box had grown, and the first line of a longer message stood out of
    /// sight until the next letter. Seen by hand at two lines, at eight and past the box's height.
    #[test]
    fn the_message_box_is_laid_out_once_more_after_each_change() {
        let page = include_str!("chat.rs").split("mod tests").next().unwrap();
        let made = page.split("pub fn composer(").nth(1).unwrap();
        assert!(made.contains("frame.set_child(Some(&view));"));
        assert!(made.contains("scroll.set_child(Some(&frame));"));
        let after = page.split("fn follow_the_caret(").nth(1).unwrap();
        // First the new height, and to the caret only once it stands.
        let height = after.find("view.queue_resize();").unwrap();
        let caret = after
            .find("timeout_add_local_once(AGAIN_AFTER, show)")
            .unwrap();
        assert!(height < caret);
    }

    /// Attack: a table of two short rows, and under it a screen of nothing: the scrolled area took the height it would have
    /// with each word on a line of its own. Seen by hand in a taf's first answer.
    /// Alone, with a display: GTK takes the main loop that other tests wait on.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn a_table_is_as_tall_as_its_rows() {
        use gtk::prelude::*;
        use tafs_core::words::WordBook;
        crate::style::install(&gtk::gdk::Display::default().unwrap());
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let row = |c: [&str; 3]| c.map(String::from).to_vec();
        let height = |rows: &[Vec<String>]| {
            let t = super::answer_table(&w, rows, tafs_core::chat_links::LinkFrom::TafAnswer);
            t.measure(gtk::Orientation::Vertical, -1).1
        };
        let short = [
            row(["A", "B", "C"]),
            row(["a", "b", "c"]),
            row(["a", "b", "c"]),
        ];
        let words = [
            row(["Sender", "Subject", "File"]),
            row(["Paper Ltd", "Invoice 117", "a file.pdf"]),
            row(["Carta Srl", "Fattura 58", "un file.pdf"]),
        ];
        // Two words in each cell, and fewer letters than a column may have in any font.
        assert_eq!(height(&words), height(&short));
        // Longer than a column may be wide, it wraps, and has the room for it.
        let long = [
            short[0].clone(),
            row([&"word ".repeat(20), "b", "c"]),
            short[2].clone(),
        ];
        assert!(height(&long) > height(&short));
        // A taf's own table, as seen in its chat: its last column ran out of sight at the window's usual size.
        let seen = [
            row(["Who wrote", "Day", "What they want"]),
            row([
                "Oliver Demo, Demo Cycles (somebody@writer.example.com)",
                "Wed 23 Dec",
                "Move the website launch from 18 January to 1 February, in the plan and on the landing page",
            ]),
        ];
        let t = super::answer_table(&w, &seen, tafs_core::chat_links::LinkFrom::TafAnswer);
        let grid = t.first_child().and_then(|v| v.first_child()).unwrap();
        let wide = grid.measure(gtk::Orientation::Horizontal, -1).1;
        // In letters, since a font is wider on one computer than on the next: the three columns' 54, and the room between them.
        let letters = super::answer_words(&w, "", tafs_core::chat_links::LinkFrom::TafAnswer);
        letters.set_width_chars(54);
        let room = letters.measure(gtk::Orientation::Horizontal, -1).0 + 2 * 16;
        assert!(wide <= room, "{wide} in {room}");
    }

    /// Coach's work line is said to a screen reader as it changes, once each: drawn again at every
    /// redraw, the same line isn't said again, and a line with no words is never said.
    #[test]
    fn the_work_line_is_said_once_each_time_it_changes() {
        use super::to_say;
        let mut last = String::new();
        assert_eq!(
            to_say(&mut last, "Reading your mail"),
            Some("Reading your mail".into())
        );
        assert_eq!(
            to_say(&mut last, "Reading your mail"),
            None,
            "a redraw says nothing"
        );
        assert_eq!(to_say(&mut last, " Reading your mail "), None);
        assert_eq!(to_say(&mut last, "   "), None, "no words, nothing said");
        assert_eq!(
            to_say(&mut last, "Writing the list"),
            Some("Writing the list".into())
        );
        assert_eq!(
            to_say(&mut last, "Reading your mail"),
            Some("Reading your mail".into())
        );
        // The live block says it only through that rule, once its line is on screen.
        let page = include_str!("chat.rs").split("mod tests").next().unwrap();
        let block = &page[page.find("pub fn live_work(").unwrap()..];
        let block = &block[..block.find("\n}\n").unwrap()];
        assert!(block.contains("LIVE_SAID.with(|l| to_say(&mut l.borrow_mut(), &work.line))"));
        // Through the window, never the label just made, which a screen reader doesn't know yet.
        assert!(block.contains("if let Some(window) = l.root() {"));
        assert!(block.contains(
            "crate::reader::say(\n                    window.upcast_ref::<gtk::Widget>(),"
        ));
        assert!(!block.contains("l.announce("));
        assert_eq!(block.matches("crate::reader::say(").count(), 1);
    }
}
