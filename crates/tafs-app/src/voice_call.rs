//! The call screen (voice F, `design/voice-f-mockup`, §6.1 of work's voice button design): inside
//! the window, over the taf's chat, dark. The taf's name, the mascot Calling, the status right
//! under it (Connecting…, Listening…, Thinking…, Speaking…), the latest words under that, the
//! voice's note under its label, the lines on where the voice goes and the minutes, About voice,
//! and one End call. A chevron at the top, on the start side, makes the call small (the call bar,
//! `voice_bar`). Esc is End call. The status and the words are announced as they change.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use tafs_core::mascot_motion::{self, State};
use tafs_core::voice::{ConsentWords, VoiceStart};
use tafs_core::voice_socket::Call;
use tafs_core::words::WordBook;

use crate::mascot::Mascot;
use crate::widgets::text;

const CSS: &str = "
.tafs-call { background: #11131A; color: #e9ecf3; }
.tafs-call .call-name { color: #e9ecf3; }
.tafs-call .call-status { color: #cfe9ff; }
.tafs-call .call-words, .tafs-call .call-soft { color: #c9cede; }
.tafs-call .call-note { color: #9aa3b8; }
.tafs-call button.call-small { background: rgba(255,255,255,0.08); color: #e9ecf3; border-radius: 18px; min-width: 36px; min-height: 36px; padding: 0; }
.tafs-call button.call-about { color: #c9cede; background: none; box-shadow: none; min-height: 44px; }
.tafs-call button.call-about label { text-decoration: underline; }
.tafs-call button.call-end { background: #d64545; color: #ffffff; border-radius: 26px; min-height: 52px; font-weight: 600; }
.tafs-call button.call-end:hover { background: #c23b3b; }
";

pub struct CallScreen {
    pub root: gtk::Box,
    w: Rc<WordBook>,
    face: Mascot,
    status: gtk::Label,
    words: gtk::Label,
    note: gtk::Label,
    ended: gtk::Label,
    end: gtk::Button,
    shown: RefCell<Call>,
}

impl CallScreen {
    /// `about`: consent A's full text, opened by About voice. `on_small`: the chevron, the call
    /// made small. `on_end`: End call, or Esc.
    pub fn new(
        w: Rc<WordBook>,
        taf: &str,
        start: Option<&VoiceStart>,
        about: Option<ConsentWords>,
        on_small: Rc<dyn Fn()>,
        on_end: Rc<dyn Fn()>,
    ) -> Rc<CallScreen> {
        // The call's look, added to the display once, however many calls there are.
        thread_local! {
            static STYLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
        }
        if !STYLED.with(|s| s.replace(true)) {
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
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("tafs-call");
        root.set_widget_name("voice.call");
        root.set_hexpand(true);
        root.set_vexpand(true);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
        column.set_halign(gtk::Align::Center);
        column.set_vexpand(true);
        column.set_margin_top(28);
        column.set_margin_bottom(4);
        column.set_margin_start(18);
        column.set_margin_end(18);
        column.set_size_request(320, -1);
        let name = text(taf, 18, 600, &["call-name"]);
        name.set_halign(gtk::Align::Center);
        name.set_accessible_role(gtk::AccessibleRole::Heading);
        column.append(&name);
        let t = mascot_motion::timing();
        let face = Mascot::new(t.call_drawn_pt, t.call_frame_pt, State::Calling);
        // The rings reach 1.25 × the face: room for them above and below (the mockup's 26 and 10,
        // plus the rings' overflow of the frame).
        face.set_margin_top(26);
        face.set_margin_bottom(26);
        column.append(&face);
        let status = text("", 15, 600, &["call-status"]);
        status.set_halign(gtk::Align::Center);
        status.set_widget_name("voice.call.status");
        column.append(&status);
        let words = text("", 13, 400, &["call-words"]);
        words.set_justify(gtk::Justification::Center);
        words.set_halign(gtk::Align::Center);
        words.set_margin_top(6);
        words.set_widget_name("voice.call.words");
        column.append(&words);
        let note = text("", 13, 400, &["call-note"]);
        note.set_justify(gtk::Justification::Center);
        note.set_halign(gtk::Align::Center);
        note.set_margin_top(8);
        column.append(&note);
        let ended = text("", 14, 600, &["call-status"]);
        ended.set_justify(gtk::Justification::Center);
        ended.set_halign(gtk::Align::Center);
        ended.set_margin_top(12);
        ended.set_visible(false);
        column.append(&ended);
        // Where the voice goes, the minutes, and a language that may go badly: as tafs cloud wrote.
        let lines = gtk::Box::new(gtk::Orientation::Vertical, 6);
        lines.set_margin_top(18);
        let mut soft = vec![w.line("voice.call.line").unwrap_or_default()];
        if let Some(s) = start {
            soft.extend(s.minutes_line(&w));
            soft.extend(s.language_line.clone());
        }
        for line in soft.into_iter().filter(|l| !l.is_empty()) {
            let l = text(&line, 12, 400, &["call-soft"]);
            l.set_justify(gtk::Justification::Center);
            l.set_halign(gtk::Align::Center);
            lines.append(&l);
        }
        column.append(&lines);
        let spacer = gtk::Box::new(gtk::Orientation::Vertical, 0);
        spacer.set_vexpand(true);
        column.append(&spacer);
        let about_button = gtk::Button::with_label(&w.line("voice.call.about").unwrap_or_default());
        about_button.add_css_class("call-about");
        about_button.set_halign(gtk::Align::Center);
        about_button.set_widget_name("voice.call.about");
        about_button.set_visible(about.is_some());
        if let Some(words) = about {
            let (w2, b) = (w.clone(), about_button.clone());
            about_button.connect_clicked(move |_| {
                crate::voice_consent::about(b.upcast_ref(), &w2, &words);
            });
        }
        column.append(&about_button);
        let end = gtk::Button::with_label(&w.line("voice.call.end_call").unwrap_or_default());
        end.add_css_class("call-end");
        end.set_margin_top(12);
        end.set_margin_bottom(22);
        end.set_size_request(220, -1);
        end.set_halign(gtk::Align::Center);
        end.set_widget_name("voice.call.end");
        {
            let on_end = on_end.clone();
            end.connect_clicked(move |_| on_end());
        }
        // Everything above scrolls in a short window; End call stays in reach under it.
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
        scroller.set_vexpand(true);
        scroller.set_child(Some(&column));
        // The chevron over the top of the screen, on the start side of the taf's name (GTK puts
        // `Start` on the right in a right-to-left language). Drawn only with its name.
        let top = gtk::Overlay::new();
        top.set_child(Some(&scroller));
        top.set_vexpand(true);
        if let Some(name) = w.line("voice.call.minimize").ok().filter(|n| !n.is_empty()) {
            let small = gtk::Button::from_icon_name("go-down-symbolic");
            small.add_css_class("call-small");
            small.set_halign(gtk::Align::Start);
            small.set_valign(gtk::Align::Start);
            small.set_margin_top(22);
            small.set_margin_start(12);
            small.set_tooltip_text(Some(&name));
            small.update_property(&[gtk::accessible::Property::Label(&name)]);
            small.set_widget_name("voice.call.small");
            small.connect_clicked(move |_| on_small());
            top.add_overlay(&small);
        }
        root.append(&top);
        root.append(&end);
        // Esc is End call, as on the Mac.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::Escape {
                on_end();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        root.add_controller(keys);
        let screen = Rc::new(CallScreen {
            root,
            w,
            face,
            status,
            words,
            note,
            ended,
            end,
            shown: RefCell::new(Call::default()),
        });
        screen.show(&Call::default());
        screen
    }

    /// Draws the call as it is now; what changed in the status or the words is announced.
    pub fn show(&self, call: &Call) {
        let w = &self.w;
        let status = call.status(w);
        let before = self.shown.replace(call.clone());
        if self.status.label() != status {
            self.status.set_label(&status);
            self.root
                .announce(&status, gtk::AccessibleAnnouncementPriority::Medium);
        }
        let words = call.words.clone().unwrap_or_default();
        self.words.set_label(&words);
        self.words.set_visible(!words.is_empty());
        if call.words != before.words && !words.is_empty() {
            self.root
                .announce(&words, gtk::AccessibleAnnouncementPriority::Low);
        }
        // The voice's note under its label, so it's never read as the person's or the taf's: the
        // label upright, then the note in italics (the mockup's `.vnote`).
        let note = call.note.clone().unwrap_or_default();
        self.note.set_markup(&note_markup(w, &note));
        self.note.set_visible(!note.is_empty());
        match call.ended_line(w) {
            Some(line) => {
                self.ended.set_label(&line);
                self.ended.set_visible(true);
                // Ended, it says why in the status's place.
                self.status.set_visible(false);
                if before.ended.is_none() {
                    self.root
                        .announce(&line, gtk::AccessibleAnnouncementPriority::High);
                }
                self.face.set_state(State::Idle);
            }
            None => {
                self.ended.set_visible(false);
                self.status.set_visible(true);
                self.face.set_state(State::Calling);
            }
        }
    }

    /// How loud the voice or the person is, 0 to 1: Calling's rings follow it.
    pub fn set_level(&self, level: f64) {
        self.face.set_voice_level(level);
    }

    pub fn focus_end(&self) {
        self.end.grab_focus();
    }
}

/// The voice's note as drawn: its label, upright and brighter, then the note in italics.
pub fn note_markup(w: &WordBook, note: &str) -> String {
    let label = w.line("voice.call.note_label").unwrap_or_default();
    format!(
        "<span weight=\"600\" foreground=\"#c9cede\">{}</span> <i>{}</i>",
        glib::markup_escape_text(&label),
        glib::markup_escape_text(note)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The voice's note is drawn under its label, the label first and upright, the note in
    /// italics, and neither can be read as markup.
    #[test]
    fn the_voice_s_note_is_drawn_under_its_label() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let m = note_markup(&w, "checking <your> inbox & more");
        // Read as markup, it's the label then the note, as written: nothing in the note is markup.
        let (_, drawn, _) = gtk::pango::parse_markup(&m, '\0').expect("markup");
        assert_eq!(
            drawn.as_str(),
            "The voice's note · not sent to your taf checking <your> inbox & more"
        );
        // The note alone is in italics, after the label's span.
        let label_end = m.find("</span>").unwrap();
        let italic = m.find("<i>").unwrap();
        assert!(label_end < italic && m.ends_with("</i>"));
        assert!(m.starts_with("<span weight=\"600\""));
    }

    /// The chevron is named with the line that says what it does, and drawn only with it.
    #[test]
    fn the_chevron_is_drawn_only_with_its_name() {
        let src = include_str!("voice_call.rs");
        let at = src
            .find("w.line(\"voice.call.minimize\")")
            .expect("its line");
        let rest = &src[at..];
        let button = rest.find("from_icon_name(\"go-down-symbolic\")").unwrap();
        let named = rest.find("Property::Label(&name)").unwrap();
        assert!(rest[..button].contains(".filter(|n| !n.is_empty())"));
        assert!(button < named);
    }
}
