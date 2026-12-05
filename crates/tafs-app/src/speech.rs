//! Reading a result card aloud (▶), through speech-dispatcher, the desktop's own speech service
//! (Debian and Ubuntu's `libspeechd2`, Fedora's `speech-dispatcher-libs`). It's loaded when a card
//! is first drawn, so the app builds and runs without it, and a computer without it shows no ▶.
//!
//! What's read is plain text, sent as text, never as SSML: nothing in it is markup, and nothing
//! read is acted on. Only `spd_open`, `spd_set_language`, `spd_say`, `spd_cancel` and `spd_close`
//! are called.

use std::cell::RefCell;
use std::ffi::{c_char, c_int, c_void, CString};

type Connection = *mut c_void;

/// `SPD_MODE_SINGLE`: one connection, used from the app's main thread only.
const MODE_SINGLE: c_int = 0;
/// `SPD_TEXT`: queued after what's being read, in order.
const PRIORITY_TEXT: c_int = 3;

/// speech-dispatcher's calls this app makes, and no others.
struct Speech {
    _lib: libloading::Library,
    conn: Connection,
    set_language: unsafe extern "C" fn(Connection, *const c_char) -> c_int,
    say: unsafe extern "C" fn(Connection, c_int, *const c_char) -> c_int,
    cancel: unsafe extern "C" fn(Connection) -> c_int,
    close: unsafe extern "C" fn(Connection),
}

impl Speech {
    fn open() -> Option<Speech> {
        // SAFETY: the library is the system's speech-dispatcher client, and each symbol is taken
        // with the signature its header (`libspeechd.h`) declares.
        unsafe {
            let lib = libloading::Library::new("libspeechd.so.2").ok()?;
            let open: unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                *const c_char,
                c_int,
            ) -> Connection = *lib.get(b"spd_open\0").ok()?;
            let set_language = *lib.get(b"spd_set_language\0").ok()?;
            let say = *lib.get(b"spd_say\0").ok()?;
            let cancel = *lib.get(b"spd_cancel\0").ok()?;
            let close = *lib.get(b"spd_close\0").ok()?;
            let conn = open(
                c"tafs".as_ptr(),
                c"result".as_ptr(),
                std::ptr::null(),
                MODE_SINGLE,
            );
            if conn.is_null() {
                return None;
            }
            Some(Speech {
                _lib: lib,
                conn,
                set_language,
                say,
                cancel,
                close,
            })
        }
    }
}

impl Drop for Speech {
    fn drop(&mut self) {
        // SAFETY: `conn` came from `spd_open` and is closed once, here.
        unsafe { (self.close)(self.conn) }
    }
}

thread_local! {
    /// The connection, opened once on the main thread: `None` inside when there's no speech here.
    static SPEECH: RefCell<Option<Option<Speech>>> = const { RefCell::new(None) };
}

fn with<T>(f: impl FnOnce(&Speech) -> T) -> Option<T> {
    SPEECH.with(|s| {
        let mut s = s.borrow_mut();
        s.get_or_insert_with(Speech::open).as_ref().map(f)
    })
}

/// Whether this computer can read aloud: speech-dispatcher is there and answers.
pub fn available() -> bool {
    with(|_| ()).is_some()
}

/// Reads `lines` in order, in the app's `language`, after stopping anything read before.
pub fn say(lines: &[String], language: &str) {
    with(|s| {
        // SAFETY: `conn` is open; each string is a NUL-terminated copy that outlives its call.
        unsafe {
            (s.cancel)(s.conn);
            if let Ok(lang) = CString::new(language) {
                (s.set_language)(s.conn, lang.as_ptr());
            }
            for line in lines {
                // Plain text holds no NUL (core takes control characters out); one that did is skipped.
                if let Ok(text) = CString::new(line.as_str()) {
                    (s.say)(s.conn, PRIORITY_TEXT, text.as_ptr());
                }
            }
        }
    });
}

/// Stops what's being read: leaving the taf's chat, or opening another taf, ends it. Opens nothing
/// when nothing was ever read.
pub fn stop() {
    SPEECH.with(|s| {
        if let Some(Some(speech)) = s.borrow().as_ref() {
            // SAFETY: `conn` is open.
            unsafe {
                (speech.cancel)(speech.conn);
            }
        }
    });
}
