//! "First you understand. Then you're asked.": the page on the yes, before the first one this
//! person gives with a key, on any device (`contracts/flows/welcome.json`, `yes`). Every yes signed
//! here passes [`before`]. "Why?", on the key's sheet, opens the same page alone.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};
use tafs_core::first_pages::{self, Signer, When};
use tafs_core::first_welcome::yes_shows;
use tafs_core::words::WordBook;

use crate::widgets::primary;

/// How long a yes waits for tafs cloud to say whether the page was read. Past it, it shows.
const WAIT: Duration = Duration::from_millis(1500);

thread_local! {
    /// The session tafs cloud has said has read the page: not asked again at its next yes.
    static READ: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// `go`, the key's own sheet, at once when this person has read the page; else after its button.
/// Not now, or closing it, runs `not_now`: nothing is recorded, and nothing was asked of the key.
pub fn before(
    w: &Rc<WordBook>,
    parent: &impl IsA<gtk::Widget>,
    token: &str,
    languages: &[&'static str],
    not_now: impl FnOnce() + 'static,
    go: impl FnOnce() + 'static,
) {
    if READ.with(|r| r.borrow().as_deref() == Some(token)) {
        return go();
    }
    let (w, parent) = (w.clone(), parent.clone().upcast::<gtk::Widget>());
    let (token, languages) = (token.to_string(), languages.to_vec());
    let asked = {
        let (token, languages) = (token.clone(), languages.clone());
        gio::spawn_blocking(move || crate::kiff::welcome(&token, &languages))
    };
    glib::spawn_future_local(async move {
        let read = glib::future_with_timeout(WAIT, asked)
            .await
            .ok()
            .and_then(Result::ok);
        if !yes_shows(read.as_ref()) {
            READ.with(|r| *r.borrow_mut() = Some(token));
            return go();
        }
        // The window it was asked over has gone: nothing is asked.
        if parent.root().is_none() {
            return not_now();
        }
        present(&w, &parent, not_now, move || {
            READ.with(|r| *r.borrow_mut() = Some(token.clone()));
            drop(gio::spawn_blocking(move || {
                crate::kiff::yes_read(&token, &languages)
            }));
            go();
        });
    });
}

/// The page, with its button on to the key and Not now.
pub fn present(
    w: &Rc<WordBook>,
    parent: &impl IsA<gtk::Widget>,
    not_now: impl FnOnce() + 'static,
    go: impl FnOnce() + 'static,
) {
    let (dialog, root) = sheet(w, "common.not_now");
    let on = primary(&w.line("common.continue").unwrap_or_default());
    on.set_widget_name("first-yes.go");
    root.append(&on);
    dialog.set_default_widget(Some(&on));
    let gone_on = Rc::new(Cell::new(false));
    {
        let (dialog, gone_on) = (dialog.clone(), gone_on.clone());
        on.connect_clicked(move |_| {
            gone_on.set(true);
            dialog.close();
        });
    }
    // Heard once, as the page closes: the button, or any other way out.
    let after = RefCell::new(Some((not_now, go)));
    dialog.connect_closed(move |_| {
        if let Some((not_now, go)) = after.borrow_mut().take() {
            if gone_on.get() {
                go()
            } else {
                not_now()
            }
        }
    });
    dialog.present(Some(parent));
}

/// "Why?": the page alone, over what they were doing. A way back, no button that approves, and
/// nothing recorded.
pub fn why(w: &Rc<WordBook>, parent: &impl IsA<gtk::Widget>) {
    sheet(w, "common.back").0.present(Some(parent));
}

/// The page's own words for a security key, which is what signs here, under its one way out.
fn sheet(w: &Rc<WordBook>, leave: &str) -> (adw::Dialog, gtk::Box) {
    let dialog = adw::Dialog::new();
    dialog.set_content_width(520);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 20);
    root.set_margin_start(24);
    root.set_margin_end(24);
    root.set_margin_top(16);
    root.set_margin_bottom(24);
    let out = gtk::Button::with_label(&w.line(leave).unwrap_or_default());
    out.add_css_class("tafs-link");
    out.set_halign(gtk::Align::End);
    root.append(&out);
    {
        let dialog = dialog.clone();
        out.connect_clicked(move |_| {
            dialog.close();
        });
    }
    for page in first_pages::at(When::FirstYes) {
        root.append(&crate::onboarding::drawn(w, page, Signer::Key));
    }
    let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    frame.append(&root);
    crate::widgets::ground(&frame);
    dialog.set_child(Some(&frame));
    (dialog, root)
}

#[cfg(test)]
mod tests {
    /// Attack: a yes asked of the key with no word of what it does. Each of the three ways a yes is
    /// signed here opens the key's sheet only from inside `before`.
    #[test]
    fn no_yes_is_asked_of_the_key_before_the_page() {
        let this = include_str!("key_approval.rs");
        let code = &this[..this.find("#[cfg(test)]").unwrap()];
        let sheets: Vec<usize> = code
            .match_indices("crate::pin_sheet::present")
            .map(|(i, _)| i)
            .collect();
        assert_eq!(sheets.len(), 3);
        for at in sheets {
            let before = code[..at].rfind("crate::first_yes::before(").unwrap();
            assert!(
                !code[before..at].contains("\npub fn "),
                "a sheet opened with no page before it"
            );
        }
    }
}
