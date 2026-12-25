//! Whether tafs cloud can be reached, for the chats' one quiet line and what waits for it. The system alone isn't believed when
//! it says there's no internet, since some offices' networks look so to it and work: tafs cloud is tried too, and again until
//! it answers.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{gio, glib};

/// How long after no answer tafs cloud is tried again.
const AGAIN: Duration = Duration::from_secs(10);
/// The longest one try takes.
const TRY: Duration = Duration::from_secs(6);

/// When a page that couldn't be read is read again once it's back: at once, then further apart. One read alone could fail, or
/// find another still on its way, and the page would say it couldn't be read until somebody opened it anew.
const READ_AGAIN: [Duration; 5] = [
    Duration::ZERO,
    Duration::from_secs(5),
    Duration::from_secs(10),
    Duration::from_secs(20),
    Duration::from_secs(40),
];

type Told = Rc<dyn Fn() -> bool>;

thread_local! {
    static HERE: Cell<bool> = const { Cell::new(true) };
    /// One look at a time, which goes on while there's none.
    static LOOKING: Cell<bool> = const { Cell::new(false) };
    static TOLD: RefCell<Vec<Told>> = const { RefCell::new(Vec::new()) };
}

pub fn here() -> bool {
    HERE.get()
}

/// `tell` is called each time it goes or comes back, until it answers false: what it was for is gone.
pub fn on_change(tell: impl Fn() -> bool + 'static) {
    TOLD.with_borrow_mut(|t| t.push(Rc::new(tell)));
}

/// Looks from now on. `off`, for a picture or a try: there's none, and nobody looks before that long.
pub fn start(off: Option<Duration>) {
    if let Some(off) = off {
        say(false);
        glib::timeout_add_local_once(off, || start(None));
        return;
    }
    // The window is drawn anew for another language: one listener is enough.
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        gio::NetworkMonitor::default().connect_network_changed(|_, _| look());
        look();
    });
}

/// `read` again while what couldn't be read stands: `unread` is the line that says so, none once it was read or its page is gone.
/// It ends too when another line took its place, which is somebody's to read, and when there's no internet again.
pub async fn read_again<F: std::future::Future<Output = ()>>(
    unread: impl Fn() -> Option<String>,
    read: impl Fn() -> F,
) {
    read_after(&READ_AGAIN, unread, read).await
}

async fn read_after<F: std::future::Future<Output = ()>>(
    waits: &[Duration],
    unread: impl Fn() -> Option<String>,
    read: impl Fn() -> F,
) {
    let mut stood = unread();
    for wait in waits {
        if !wait.is_zero() {
            glib::timeout_future(*wait).await;
        }
        if !here() || stood.is_none() || unread() != stood {
            return;
        }
        read().await;
        stood = unread();
    }
}

/// `button` can be pressed only while there's internet, and only where it could be anyway (`wanted`).
pub fn only_with(button: &gtk::Button, wanted: bool) {
    button.set_sensitive(wanted && here());
    let button = button.downgrade();
    on_change(move || match button.upgrade() {
        Some(b) => {
            b.set_sensitive(wanted && here());
            true
        }
        None => false,
    });
}

/// Under an Approve: that it works again when the internet is back, while there's none. An approval never waits and never goes
/// by itself.
pub fn approve_line(w: &tafs_core::words::WordBook) -> gtk::Label {
    let words = tafs_core::waiting::approve_off(false).and_then(|key| w.line(key).ok());
    let line = crate::widgets::text(&words.unwrap_or_default(), 13, 400, &["tafs-soft"]);
    line.set_xalign(0.0);
    line.set_widget_name("approval.offline");
    line.set_visible(!here());
    let weak = line.downgrade();
    on_change(move || match weak.upgrade() {
        Some(l) => {
            l.set_visible(!here());
            true
        }
        None => false,
    });
    line
}

/// `button`, an Approve of any sheet, held while there's no internet, with the line under it. The box around it is what's held, so
/// the sheet's own say over its button stands.
pub fn held(w: &tafs_core::words::WordBook, button: &impl IsA<gtk::Widget>) -> gtk::Box {
    let both = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let around = gtk::Box::new(gtk::Orientation::Vertical, 0);
    around.append(button);
    around.set_sensitive(here());
    both.append(&around);
    both.append(&approve_line(w));
    let around = around.downgrade();
    on_change(move || match around.upgrade() {
        Some(a) => {
            a.set_sensitive(here());
            true
        }
        None => false,
    });
    both
}

fn look() {
    if LOOKING.replace(true) {
        return;
    }
    glib::spawn_future_local(async {
        loop {
            let here = system_says_so()
                || gio::spawn_blocking(answers).await.unwrap_or(false)
                || system_says_so();
            say(here);
            if here {
                break;
            }
            glib::timeout_future(AGAIN).await;
        }
        LOOKING.set(false);
    });
}

fn system_says_so() -> bool {
    gio::NetworkMonitor::default().connectivity() == gio::NetworkConnectivity::Full
}

/// Any answer is one, a refusal too. No session goes with it.
fn answers() -> bool {
    let asked = crate::app_build::builder_to_our_hosts()
        .timeout(TRY)
        .redirects(0)
        .user_agent("tafs-linux")
        .try_proxy_from_env(true)
        .build()
        .get(tafs_core::home::TAFS_CLOUD)
        .call();
    !matches!(asked, Err(ureq::Error::Transport(_)))
}

fn say(here: bool) {
    if HERE.replace(here) == here {
        return;
    }
    // Taken out while they're told: one of them may ask to be told of the next.
    let told = TOLD.with_borrow_mut(std::mem::take);
    let still: Vec<Told> = told.into_iter().filter(|t| t()).collect();
    TOLD.with_borrow_mut(|t| {
        let new = std::mem::replace(t, still);
        t.extend(new);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_asked_is_told_once_for_each_change_until_they_are_gone() {
        let (all, once) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (a, o) = (all.clone(), once.clone());
        on_change(move || {
            a.set(a.get() + 1);
            true
        });
        on_change(move || {
            o.set(o.get() + 1);
            false
        });
        say(true);
        assert_eq!((all.get(), once.get()), (0, 0), "it was here already");
        say(false);
        assert!(!here());
        say(false);
        say(true);
        assert!(here());
        assert_eq!((all.get(), once.get()), (2, 1));
    }

    /// Attack: the internet is back, the one read of the page fails or finds another on its way, and "couldn't be loaded"
    /// stands for good. Read again until it's read; never over another line, and not for ever.
    #[test]
    fn a_page_that_wasnt_read_is_read_until_it_is() {
        say(true);
        // What stands each time it's asked: before the first read, then before and after each.
        let reads_of = |stands: &[&str]| {
            let (asked, reads) = (Cell::new(0), Cell::new(0));
            let unread = || {
                let at = asked.replace(asked.get() + 1).min(stands.len() - 1);
                Some(stands[at].to_string()).filter(|line| !line.is_empty())
            };
            let read = || {
                reads.set(reads.get() + 1);
                async {}
            };
            glib::MainContext::new().block_on(read_after(&[Duration::ZERO; 5], unread, read));
            reads.get()
        };
        assert_eq!(reads_of(&[""]), 0, "nothing was unread");
        assert_eq!(reads_of(&["not loaded", "not loaded", ""]), 1);
        let twice = ["not loaded", "not loaded", "not loaded", "not loaded", ""];
        assert_eq!(reads_of(&twice), 2, "the first one failed");
        assert_eq!(reads_of(&["not loaded"]), 5, "not for ever");
        let other = ["not loaded", "not loaded", "not loaded", "refused"];
        assert_eq!(reads_of(&other), 1, "another line is somebody's to read");
    }
}
