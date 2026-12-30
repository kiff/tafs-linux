//! The call screen (voice F, `design/voice-f-mockup`, §6.1 of work's voice button design): inside
//! the window, over the taf's chat, dark. The taf's name, the mascot Calling, the status right
//! under it (Connecting…, Listening…, Thinking…, Speaking…), the latest words under that, the
//! voice's note under its label, the lines on where the voice goes and the minutes, About voice,
//! and under it three round buttons, as the iPhone's `VoiceCallScreen`: Mute, End call and Audio.
//! A chevron at the top, on the start side, makes the call small (the call bar, `voice_bar`). Esc
//! is End call. The status and the words are announced as they change.
//!
//! Mute is the bar's, one state: muted, its name is Muted (Unmute to a screen reader) and the
//! status says the taf can't hear you. Audio is named for the output in use and lists the outputs
//! (`tafs_core::call_outputs`), read again every 2 s while the screen is up.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use tafs_core::call_outputs::{self, AudioOutput, AudioTap};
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
.tafs-call button.call-ctl { background: none; box-shadow: none; padding: 0; color: #e9ecf3; }
.tafs-call .ctl-circle { background: rgba(255,255,255,0.08); color: #e9ecf3; border-radius: 32px; min-width: 64px; min-height: 64px; }
.tafs-call button.call-ctl:hover .ctl-circle { background: rgba(255,255,255,0.14); }
.tafs-call button.call-ctl.on .ctl-circle { background: #e9ecf3; color: #11131A; }
.tafs-call button.call-end .ctl-circle { background: #d64545; color: #ffffff; }
.tafs-call button.call-end:hover .ctl-circle { background: #c23b3b; }
.tafs-call .ctl-label { color: #c9cede; }
";

/// One of the call's round buttons, with its name under it (the mockup's `.ctl`): the circle, its
/// icon, and the name, one line, ellipsized.
fn control(icon: &str, id: &str) -> (gtk::Button, gtk::Image, gtk::Label) {
    let button = gtk::Button::new();
    button.add_css_class("call-ctl");
    button.set_widget_name(id);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let circle = gtk::Box::new(gtk::Orientation::Vertical, 0);
    circle.add_css_class("ctl-circle");
    circle.set_halign(gtk::Align::Center);
    circle.set_valign(gtk::Align::Start);
    circle.set_size_request(64, 64);
    // Centred in the circle, without asking the call screen for height (expanding here would
    // reach up to the foot and squeeze the call above it).
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(22);
    image.set_size_request(64, 64);
    image.set_halign(gtk::Align::Center);
    image.set_valign(gtk::Align::Center);
    circle.append(&image);
    column.append(&circle);
    let label = text("", 12, 400, &["ctl-label"]);
    label.set_wrap(false);
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_max_width_chars(12);
    label.set_halign(gtk::Align::Center);
    column.append(&label);
    button.set_child(Some(&column));
    (button, image, label)
}

/// What Audio knows of this computer's outputs.
#[derive(Default)]
struct Outputs {
    all: Vec<AudioOutput>,
    default: Option<String>,
}

pub struct CallScreen {
    pub root: gtk::Box,
    w: Rc<WordBook>,
    face: Mascot,
    status: gtk::Label,
    words: gtk::Label,
    note: gtk::Label,
    ended: gtk::Label,
    end: gtk::Button,
    controls: gtk::Box,
    mute: gtk::Button,
    mute_icon: gtk::Image,
    mute_label: gtk::Label,
    audio: gtk::Button,
    audio_icon: gtk::Image,
    audio_label: gtk::Label,
    only_one: gtk::Label,
    only_one_shown: Cell<u32>,
    outputs: RefCell<Outputs>,
    reading: Cell<bool>,
    playing_on: Rc<dyn Fn() -> Option<String>>,
    on_output: Rc<dyn Fn(Option<String>)>,
    shown: RefCell<Call>,
}

impl CallScreen {
    /// `about`: consent A's full text, opened by About voice. `on_small`: the chevron, the call
    /// made small. `on_end`: End call, or Esc. `on_mute`: Mute or Unmute, with what it now is.
    /// `on_output`: Audio's pick (the default with none). `playing_on`: the output the voice
    /// plays on, none for the default.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        w: Rc<WordBook>,
        taf: &str,
        start: Option<&VoiceStart>,
        about: Option<ConsentWords>,
        on_small: Rc<dyn Fn()>,
        on_end: Rc<dyn Fn()>,
        on_mute: Rc<dyn Fn(bool)>,
        on_output: Rc<dyn Fn(Option<String>)>,
        playing_on: Rc<dyn Fn() -> Option<String>>,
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
        // Mute, End call and Audio, in that order, as the iPhone's.
        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 28);
        controls.set_halign(gtk::Align::Center);
        controls.set_margin_top(12);
        let (mute, mute_icon, mute_label) = control(
            "microphone-sensitivity-high-symbolic",
            "voice.call.screen_mute",
        );
        let end_name = w.line("voice.call.end_call").unwrap_or_default();
        let (end, _, end_label) = control("window-close-symbolic", "voice.call.end");
        end.add_css_class("call-end");
        end_label.set_label(&end_name);
        end.update_property(&[gtk::accessible::Property::Label(&end_name)]);
        {
            let on_end = on_end.clone();
            end.connect_clicked(move |_| on_end());
        }
        let (audio, audio_icon, audio_label) =
            control(call_outputs::icon(None), "voice.call.audio");
        controls.append(&mute);
        controls.append(&end);
        controls.append(&audio);
        // One output only: it says so under the buttons for a moment.
        let only_one = text("", 13, 400, &["call-words"]);
        only_one.set_justify(gtk::Justification::Center);
        only_one.set_halign(gtk::Align::Center);
        only_one.set_margin_top(6);
        only_one.set_margin_start(18);
        only_one.set_margin_end(18);
        only_one.set_visible(false);
        only_one.set_widget_name("voice.call.only_output_headphones");
        let foot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        foot.set_margin_bottom(22);
        foot.set_vexpand(false);
        foot.append(&controls);
        foot.append(&only_one);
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
        root.append(&foot);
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
            controls,
            mute,
            mute_icon,
            mute_label,
            audio,
            audio_icon,
            audio_label,
            only_one,
            only_one_shown: Cell::new(0),
            outputs: RefCell::new(Outputs::default()),
            reading: Cell::new(false),
            playing_on,
            on_output,
            shown: RefCell::new(Call::default()),
        });
        {
            let weak = Rc::downgrade(&screen);
            screen.mute.connect_clicked(move |_| {
                if let Some(screen) = weak.upgrade() {
                    let muted = !screen.shown.borrow().muted;
                    on_mute(muted);
                }
            });
        }
        {
            let weak = Rc::downgrade(&screen);
            screen.audio.connect_clicked(move |_| {
                if let Some(screen) = weak.upgrade() {
                    screen.on_audio();
                }
            });
        }
        // The outputs, now and every 2 s while the screen is up: a headset plugged in or taken
        // away shows, and a pick that's gone gives way to the default.
        screen.read_outputs();
        {
            let weak = Rc::downgrade(&screen);
            glib::timeout_add_local(call_outputs::READ_EVERY, move || match weak.upgrade() {
                Some(screen) => {
                    if screen.root.is_mapped() {
                        screen.read_outputs();
                    }
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            });
        }
        screen.show(&Call::default());
        screen
    }

    /// Reads the outputs off the main thread, one read at a time.
    fn read_outputs(self: &Rc<Self>) {
        if self.reading.replace(true) {
            return;
        }
        let weak = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let read = gtk::gio::spawn_blocking(crate::voice_audio::outputs).await;
            let Some(screen) = weak.upgrade() else { return };
            screen.reading.set(false);
            // A failed or empty read changes nothing: it isn't evidence an output went away.
            if let Ok(Some((all, default))) = read {
                screen.set_outputs(all, default);
            }
        });
    }

    /// The outputs as read: a pick a read lists others without goes back to the default, and the
    /// label and icon follow.
    fn set_outputs(&self, all: Vec<AudioOutput>, default: Option<String>) {
        let picked = (self.playing_on)();
        if call_outputs::pick_lost(&all, picked.as_deref()) {
            (self.on_output)(None);
        }
        *self.outputs.borrow_mut() = Outputs { all, default };
        self.draw_audio();
    }

    /// The output in use, as Audio names it.
    fn in_use(&self) -> Option<AudioOutput> {
        let o = self.outputs.borrow();
        let picked = (self.playing_on)();
        call_outputs::current(&o.all, picked.as_deref(), o.default.as_deref()).cloned()
    }

    fn draw_audio(&self) {
        let in_use = self.in_use();
        self.audio_icon
            .set_icon_name(Some(call_outputs::icon(in_use.as_ref())));
        let label = call_outputs::label(&self.w, in_use.as_ref());
        self.audio_label.set_label(&label);
        self.audio.set_tooltip_text(Some(&label));
        self.audio
            .update_property(&[gtk::accessible::Property::Label(&label)]);
    }

    /// A tap on Audio: nothing before the outputs are read; one output says so for a moment;
    /// more open the list, the one in use marked.
    fn on_audio(self: &Rc<Self>) {
        let w = &self.w;
        let current = self.in_use();
        let all = self.outputs.borrow().all.clone();
        match call_outputs::on_tap(&all) {
            AudioTap::Nothing => {}
            AudioTap::OnlyOne => {
                let line = call_outputs::only_one_line(w, current.as_ref());
                self.only_one.set_label(&line);
                self.only_one.set_visible(true);
                crate::reader::say(
                    &self.root,
                    &line,
                    gtk::AccessibleAnnouncementPriority::Medium,
                );
                let shown = self.only_one_shown.get() + 1;
                self.only_one_shown.set(shown);
                let weak = Rc::downgrade(self);
                glib::timeout_add_local_once(call_outputs::ONLY_ONE_SHOWN, move || {
                    if let Some(screen) = weak.upgrade() {
                        if screen.only_one_shown.get() == shown {
                            screen.only_one.set_visible(false);
                        }
                    }
                });
            }
            AudioTap::List => {
                let list = gtk::Box::new(gtk::Orientation::Vertical, 2);
                list.set_margin_top(6);
                list.set_margin_bottom(6);
                let popover = gtk::Popover::new();
                let mut group: Option<gtk::CheckButton> = None;
                for (output, name, in_use) in call_outputs::rows(w, &all, current.as_ref()) {
                    let row = gtk::CheckButton::with_label(&name);
                    row.set_active(in_use);
                    if let Some(first) = &group {
                        row.set_group(Some(first));
                    } else {
                        group = Some(row.clone());
                    }
                    let (weak, pop) = (Rc::downgrade(self), popover.clone());
                    row.connect_toggled(move |row| {
                        if !row.is_active() {
                            return;
                        }
                        pop.popdown();
                        if let Some(screen) = weak.upgrade() {
                            screen.pick(&output);
                        }
                    });
                    list.append(&row);
                }
                popover.set_child(Some(&list));
                popover.set_parent(&self.audio);
                popover.connect_closed(|p| {
                    let p = p.clone();
                    // Unparented once it's closed, after GTK is done with it.
                    glib::idle_add_local_once(move || p.unparent());
                });
                popover.popup();
            }
        }
    }

    /// A pick: the voice plays there, and Audio says it once it's open (a Bluetooth stream can take
    /// a moment, so it's drawn again after a second; the 2 s read draws it after that).
    fn pick(self: &Rc<Self>, output: &AudioOutput) {
        (self.on_output)(Some(output.id.clone()));
        for ms in [300, 1000] {
            let weak = Rc::downgrade(self);
            glib::timeout_add_local_once(std::time::Duration::from_millis(ms), move || {
                if let Some(screen) = weak.upgrade() {
                    screen.draw_audio();
                }
            });
        }
    }

    /// Draws the call as it is now; what changed in the status or the words is announced.
    pub fn show(&self, call: &Call) {
        let w = &self.w;
        // Muted, the full screen says the taf can't hear you, as the iPhone's.
        let status = if call.muted && call.ended.is_none() {
            w.line("voice.call.muted_cant_hear").unwrap_or_default()
        } else {
            call.status(w)
        };
        let before = self.shown.replace(call.clone());
        // Mute: Muted once muted, its name to a screen reader Unmute.
        let (icon, shown, named) = if call.muted {
            (
                "microphone-disabled-symbolic",
                "voice.call.muted",
                "voice.call.unmute",
            )
        } else {
            (
                "microphone-sensitivity-high-symbolic",
                "voice.call.mute",
                "voice.call.mute",
            )
        };
        self.mute_icon.set_icon_name(Some(icon));
        self.mute_label
            .set_label(&w.line(shown).unwrap_or_default());
        let named = w.line(named).unwrap_or_default();
        self.mute.set_tooltip_text(Some(&named));
        self.mute
            .update_property(&[gtk::accessible::Property::Label(&named)]);
        if call.muted {
            self.mute.add_css_class("on");
        } else {
            self.mute.remove_css_class("on");
        }
        // Over, the buttons go: the screen says why, and the chat comes back.
        self.controls.set_visible(call.ended.is_none());
        if call.ended.is_some() {
            self.only_one.set_visible(false);
        }
        if self.status.label() != status {
            self.status.set_label(&status);
            crate::reader::say(
                &self.root,
                &status,
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        }
        let words = call.words.clone().unwrap_or_default();
        self.words.set_label(&words);
        self.words.set_visible(!words.is_empty());
        if call.words != before.words && !words.is_empty() {
            crate::reader::say(&self.root, &words, gtk::AccessibleAnnouncementPriority::Low);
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
                    crate::reader::say(
                        &self.root,
                        &line,
                        gtk::AccessibleAnnouncementPriority::High,
                    );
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

    /// Under About voice, three round buttons in the iPhone's order: Mute, End call, Audio.
    #[test]
    fn mute_end_call_and_audio_in_that_order() {
        let src = include_str!("voice_call.rs");
        let at = |s: &str| src.find(s).expect(s);
        let (mute, end, audio) = (
            at("controls.append(&mute);"),
            at("controls.append(&end);"),
            at("controls.append(&audio);"),
        );
        assert!(mute < end && end < audio);
        assert!(at("column.append(&about_button);") < at("let controls = gtk::Box"));
        // End call is named End call, to the eye and to a screen reader.
        assert!(src.contains("end_label.set_label(&end_name);"));
        assert!(
            src.contains("end.update_property(&[gtk::accessible::Property::Label(&end_name)]);")
        );
    }

    /// Muted, the button reads Muted, a screen reader hears Unmute, and the status says the taf
    /// can't hear you, until the call is over; over, the buttons go.
    #[test]
    fn muted_reads_muted_and_the_status_says_the_taf_can_t_hear_you() {
        let src = include_str!("voice_call.rs");
        let muted = src.find("\"microphone-disabled-symbolic\",").unwrap();
        let rest = &src[muted..muted + 120];
        let (shown, named) = (
            rest.find("\"voice.call.muted\",").unwrap(),
            rest.find("\"voice.call.unmute\",").unwrap(),
        );
        assert!(shown < named);
        assert!(src.contains(
            "let status = if call.muted && call.ended.is_none() {\n            w.line(\"voice.call.muted_cant_hear\")"
        ));
        assert!(src.contains("self.controls.set_visible(call.ended.is_none());"));
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        for key in [
            "voice.call.mute",
            "voice.call.muted",
            "voice.call.unmute",
            "voice.call.muted_cant_hear",
            "voice.call.audio",
            "voice.call.end_call",
        ] {
            assert!(!w.line(key).unwrap().is_empty(), "{key}");
        }
    }

    /// Audio is named for the output in use, and its tap is the core's: nothing, the one-output
    /// line for 4 s, read out, or the list with the one in use marked.
    #[test]
    fn audio_draws_the_core_s_rules() {
        let src = include_str!("voice_call.rs");
        assert!(src.contains("let label = call_outputs::label(&self.w, in_use.as_ref());"));
        // The icon is the output's: headphones or the speakers.
        assert!(src.contains(".set_icon_name(Some(call_outputs::icon(in_use.as_ref())));"));
        assert!(
            src.contains("match call_outputs::on_tap(&all) {\n            AudioTap::Nothing => {}")
        );
        assert!(src.contains("glib::timeout_add_local_once(call_outputs::ONLY_ONE_SHOWN"));
        assert!(src.contains(
            "crate::reader::say(&self.root, &line, gtk::AccessibleAnnouncementPriority::Medium);"
        ));
        assert!(src.contains("row.set_active(in_use);"));
        // A pick a read lists others without goes back to the default; a failed or empty read
        // never reaches it.
        assert!(src.contains(
            "if call_outputs::pick_lost(&all, picked.as_deref()) {\n            (self.on_output)(None);"
        ));
        assert!(src.contains("if let Ok(Some((all, default))) = read {"));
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
