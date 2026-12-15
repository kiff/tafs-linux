//! A call ends when the screen locks, as on the Mac and on Windows, or when this session leaves
//! the screen: a person away from the computer can't hear the voice or reach End call. Coming back
//! starts nothing: a new call is a new tap on Talk. What a Linux desktop says, and where: logind on
//! the system bus (the session's `Lock`, and its `LockedHint` and `Active`), and the desktop's
//! screen saver on the session bus (`ActiveChanged`). Going to sleep ends it too (logind's
//! `PrepareForSleep`). A desktop that says neither keeps the call. The window put away or
//! minimised ends it too, as on the Mac and on Windows (`out_of_view`).

/// logind on the system bus.
pub const LOGIND: &str = "org.freedesktop.login1";
/// The manager, where `GetSession("auto")` gives this session's object, and where
/// `PrepareForSleep(b)` is said.
pub const LOGIND_MANAGER_PATH: &str = "/org/freedesktop/login1";
pub const LOGIND_MANAGER: &str = "org.freedesktop.login1.Manager";
/// A session: `Lock` is sent on it, and its properties change on it.
pub const LOGIND_SESSION: &str = "org.freedesktop.login1.Session";
pub const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// The screen savers that say `ActiveChanged(b)` on the session bus, each under its own name and
/// interface: the freedesktop one (KDE and others), GNOME's, Cinnamon's and MATE's.
pub const SCREEN_SAVERS: [&str; 4] = [
    "org.freedesktop.ScreenSaver",
    "org.gnome.ScreenSaver",
    "org.cinnamon.ScreenSaver",
    "org.mate.ScreenSaver",
];

/// What one of them said while a call was on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockSignal {
    /// logind asks the session to lock (`loginctl lock-session`, or the desktop's own lock).
    SessionLock,
    /// The session's properties changed: `LockedHint` and `Active`, when the change names them.
    SessionChanged {
        locked_hint: Option<bool>,
        active: Option<bool>,
    },
    /// The screen saver came on (true) or went off (false).
    ScreenSaver(bool),
    /// logind: the computer is about to sleep (true), or has woken (false).
    Sleep(bool),
}

/// Whether it ends the call: a lock, a lock hint set, the session no longer the active one on its
/// seat (another person's session took the screen), the screen saver on, or the computer going to
/// sleep, as on the Mac. Unlocking, the session active again, the screen saver off or waking end
/// nothing, and start nothing.
pub fn ends(signal: LockSignal) -> bool {
    match signal {
        LockSignal::SessionLock => true,
        LockSignal::SessionChanged {
            locked_hint,
            active,
        } => locked_hint == Some(true) || active == Some(false),
        LockSignal::ScreenSaver(on) => on,
        LockSignal::Sleep(going) => going,
    }
}

/// Whether the app's window is out of view, which ends the call as a lock does: minimised, or
/// not shown at all (put away). Behind another app, on another workspace or made small in the app,
/// it's still in view, and the call goes on.
pub fn out_of_view(minimised: bool, shown: bool) -> bool {
    minimised || !shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_ends_the_call() {
        assert!(ends(LockSignal::SessionLock));
        assert!(ends(LockSignal::ScreenSaver(true)));
        assert!(ends(LockSignal::Sleep(true)));
        assert!(ends(LockSignal::SessionChanged {
            locked_hint: Some(true),
            active: None
        }));
    }

    #[test]
    fn the_session_leaving_the_screen_ends_the_call() {
        assert!(ends(LockSignal::SessionChanged {
            locked_hint: None,
            active: Some(false)
        }));
        assert!(ends(LockSignal::SessionChanged {
            locked_hint: Some(false),
            active: Some(false)
        }));
    }

    #[test]
    fn coming_back_ends_nothing() {
        assert!(!ends(LockSignal::ScreenSaver(false)));
        assert!(!ends(LockSignal::Sleep(false)));
        for (locked_hint, active) in [
            (Some(false), None),
            (None, Some(true)),
            (Some(false), Some(true)),
            (None, None),
        ] {
            assert!(!ends(LockSignal::SessionChanged {
                locked_hint,
                active
            }));
        }
    }

    #[test]
    fn a_lock_hint_set_ends_it_even_on_the_active_session() {
        assert!(ends(LockSignal::SessionChanged {
            locked_hint: Some(true),
            active: Some(true)
        }));
    }

    #[test]
    fn the_names_are_the_services_own() {
        assert_eq!(LOGIND, "org.freedesktop.login1");
        assert_eq!(LOGIND_SESSION, "org.freedesktop.login1.Session");
        assert_eq!(LOGIND_MANAGER, "org.freedesktop.login1.Manager");
        assert!(SCREEN_SAVERS.contains(&"org.freedesktop.ScreenSaver"));
        assert!(SCREEN_SAVERS.contains(&"org.gnome.ScreenSaver"));
    }

    #[test]
    fn a_minimised_or_put_away_window_is_out_of_view() {
        assert!(out_of_view(true, true));
        assert!(out_of_view(false, false));
        assert!(out_of_view(true, false));
        assert!(!out_of_view(false, true));
    }
}
