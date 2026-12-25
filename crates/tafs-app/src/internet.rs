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

/// Looks from now on. `off`, for a picture: there's none, and nobody looks.
pub fn start(off: bool) {
    if off {
        return say(false);
    }
    // The window is drawn anew for another language: one listener is enough.
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        gio::NetworkMonitor::default().connect_network_changed(|_, _| look());
        look();
    });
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
}
