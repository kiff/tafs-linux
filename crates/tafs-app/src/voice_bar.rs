//! The call made small (voice F, `design/voice-f-mockup`, "During the call, made small"): a bar
//! over the taf's chat while the call goes on, so the person sees the conversation as it's said.
//! The mascot, the status as on the call screen (Muted while muted), the call's time, Mute and End
//! call. The bar itself opens the full call screen again, named "Open the call with {taf}".

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::glib;
use tafs_core::mascot_motion::State;
use tafs_core::voice_socket::{self, Call};
use tafs_core::words::WordBook;

use crate::mascot::Mascot;
use crate::widgets::text;

const CSS: &str = "
.tafs-callbar { background: #11131A; color: #e9ecf3; min-height: 54px; padding: 0 12px; border-radius: 14px; }
.tafs-callbar button.callbar-open { background: none; box-shadow: none; color: #e9ecf3; padding: 0; min-height: 54px; }
.tafs-callbar .callbar-status { color: #e9ecf3; }
.tafs-callbar .callbar-time { color: #a9b0bf; font-feature-settings: \"tnum\"; }
.tafs-callbar button.callbar-mute { background: #2a2e3a; color: #e9ecf3; border-radius: 17px; min-width: 34px; min-height: 34px; padding: 0; }
.tafs-callbar button.callbar-mute.on { background: #e9ecf3; color: #11131A; }
.tafs-callbar button.callbar-end { background: #d64545; color: #ffffff; border-radius: 17px; min-height: 34px; padding: 0 12px; font-weight: 600; }
.tafs-callbar button.callbar-end:hover { background: #c23b3b; }
";

pub struct CallBar {
    pub root: gtk::Box,
    w: Rc<WordBook>,
    status: gtk::Label,
    time: gtk::Label,
    mute: gtk::Button,
    since: Instant,
    shown: RefCell<Call>,
}

impl CallBar {
    /// `since`: when the call began, for its time. `on_open`: the bar tapped, the full call
    /// screen again. `on_mute`: Mute or Unmute, with what it now is. `on_end`: End call.
    pub fn new(
        w: Rc<WordBook>,
        taf: &str,
        since: Instant,
        on_open: Rc<dyn Fn()>,
        on_mute: Rc<dyn Fn(bool)>,
        on_end: Rc<dyn Fn()>,
    ) -> Rc<CallBar> {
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
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        root.add_css_class("tafs-callbar");
        root.set_widget_name("voice.bar");
        // Over the chat, under the taf's name: inset like the thread under it.
        root.set_margin_top(8);
        root.set_margin_start(12);
        root.set_margin_end(12);
        // The mascot and the status: one button, the bar's own name, opening the call again.
        let inside = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let face = Mascot::new(26.0, 30.0, State::Calling);
        face.set_valign(gtk::Align::Center);
        inside.append(&face);
        let lines = gtk::Box::new(gtk::Orientation::Vertical, 0);
        lines.set_valign(gtk::Align::Center);
        lines.set_hexpand(true);
        let status = text("", 13, 600, &["callbar-status"]);
        status.set_halign(gtk::Align::Start);
        status.set_wrap(false);
        status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        status.set_widget_name("voice.bar.status");
        let time = text(&voice_socket::call_time(0), 13, 400, &["callbar-time"]);
        time.set_halign(gtk::Align::Start);
        time.set_wrap(false);
        time.set_widget_name("voice.bar.time");
        lines.append(&status);
        lines.append(&time);
        inside.append(&lines);
        let open = gtk::Button::new();
        open.set_child(Some(&inside));
        open.add_css_class("callbar-open");
        open.set_hexpand(true);
        open.set_widget_name("voice.bar.open");
        open.update_property(&[gtk::accessible::Property::Label(
            &w.get("voice.call.bar_label", &[("taf", taf)])
                .unwrap_or_default(),
        )]);
        open.connect_clicked(move |_| on_open());
        root.append(&open);
        let mute = gtk::Button::new();
        mute.add_css_class("callbar-mute");
        mute.set_valign(gtk::Align::Center);
        mute.set_widget_name("voice.bar.mute");
        root.append(&mute);
        let end = gtk::Button::with_label(&w.line("voice.call.end_call").unwrap_or_default());
        end.add_css_class("callbar-end");
        end.set_valign(gtk::Align::Center);
        end.set_widget_name("voice.bar.end");
        end.connect_clicked(move |_| on_end());
        root.append(&end);
        let bar = Rc::new(CallBar {
            root,
            w,
            status,
            time,
            mute,
            since,
            shown: RefCell::new(Call::default()),
        });
        {
            let weak = Rc::downgrade(&bar);
            bar.mute.connect_clicked(move |_| {
                if let Some(bar) = weak.upgrade() {
                    let muted = !bar.shown.borrow().muted;
                    on_mute(muted);
                }
            });
        }
        // The time, each second while the bar is up.
        {
            let weak = Rc::downgrade(&bar);
            glib::timeout_add_seconds_local(1, move || match weak.upgrade() {
                Some(bar) if bar.root.parent().is_some() => {
                    bar.tick();
                    glib::ControlFlow::Continue
                }
                Some(_) => glib::ControlFlow::Continue,
                None => glib::ControlFlow::Break,
            });
        }
        bar.tick();
        bar.show(&Call::default());
        bar
    }

    fn tick(&self) {
        self.time
            .set_label(&voice_socket::call_time(self.since.elapsed().as_secs()));
    }

    /// Draws the call as it is now: the status (Muted while muted), and Mute or Unmute.
    pub fn show(&self, call: &Call) {
        let w = &self.w;
        let status = call.ended_line(w).unwrap_or_else(|| call.status(w));
        if self.status.label() != status {
            self.status.set_label(&status);
        }
        let (icon, name) = if call.muted {
            ("microphone-disabled-symbolic", "voice.call.unmute")
        } else {
            ("microphone-sensitivity-high-symbolic", "voice.call.mute")
        };
        self.mute.set_icon_name(icon);
        self.mute.set_tooltip_text(w.line(name).ok().as_deref());
        self.mute
            .update_property(&[gtk::accessible::Property::Label(
                &w.line(name).unwrap_or_default(),
            )]);
        if call.muted {
            self.mute.add_css_class("on");
        } else {
            self.mute.remove_css_class("on");
        }
        if call.muted != self.shown.borrow().muted {
            crate::reader::say(
                &self.root,
                &status,
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        }
        *self.shown.borrow_mut() = call.clone();
    }

    pub fn focus_open(&self) {
        if let Some(open) = self.root.first_child() {
            open.grab_focus();
        }
    }
}
