//! Continue on the welcome (K5, `AppModel.signInInApp`): KIFF's sign-in in the person's browser,
//! the way back at `dev.kiff.tafs:/oauth` (the desktop hands it to the running app, `open`), then
//! the token with the terms version the tick agreed to, kept in the keyring (`keep`).
//!
//! One attempt at a time: a new Continue replaces the last one, whose link back is then never
//! used. A code KIFF gave before saying the terms changed is kept for 50 of its 60 seconds, so the
//! new tick sends it again without opening KIFF's page twice (as on Android); past that, nothing is
//! kept.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gtk::{gio, glib};
pub use tafs_core::app_signin::Outcome;
use tafs_core::app_signin::{self, Attempt, Back};
use tafs_core::keys::DeviceKey;
use tafs_core::session::KeptSession;
use tafs_core::signin::{self, KiffError};
use tafs_core::words::WordBook;

use crate::kiff::Kiff;

/// How long a code is kept after KIFF said the terms changed: 50 of its 60 seconds.
const KEPT_CODE: Duration = Duration::from_secs(50);

/// What the welcome hears back.
pub struct Ends {
    /// Signed in: the session, kept.
    pub signed_in: Rc<dyn Fn(KeptSession)>,
    /// Didn't sign in: how it ended.
    pub ended: Rc<dyn Fn(Outcome)>,
}

struct Waiting {
    attempt: Attempt,
    /// KIFF's page for this attempt, to open again.
    link: String,
    terms: String,
    words: Rc<WordBook>,
    languages: Vec<&'static str>,
    ends: Rc<Ends>,
}

thread_local! {
    static WAITING: RefCell<Option<Waiting>> = const { RefCell::new(None) };
    /// A code from an attempt KIFF answered `terms_outdated`, with the attempt it belongs to.
    static KEPT: RefCell<Option<(Attempt, String, Instant)>> = const { RefCell::new(None) };
}

/// Continue: opens KIFF's page for a fresh attempt, or, when KIFF just said the terms changed and
/// the code is still good, sends that code again with the new version.
pub fn begin(
    window: &gtk::Window,
    w: Rc<WordBook>,
    languages: Vec<&'static str>,
    terms: String,
    ends: Rc<Ends>,
) {
    let kept = KEPT.with(|k| k.borrow_mut().take());
    if let Some((attempt, code, at)) = kept {
        if at.elapsed() < KEPT_CODE {
            redeem(attempt, code, terms, w, languages, ends);
            return;
        }
    }
    let attempt = Attempt::new();
    let link = attempt.authorize_link(w.language(), None);
    WAITING.with(|wt| {
        *wt.borrow_mut() = Some(Waiting {
            attempt,
            link: link.clone(),
            terms,
            words: w,
            languages,
            ends,
        })
    });
    gtk::UriLauncher::new(&link).launch(Some(window), gio::Cancellable::NONE, |_| {});
}

/// "Open the browser again": the same attempt's page, for a browser that opened it out of sight or
/// was closed. Nothing opens when no attempt waits.
pub fn open_again(window: &gtk::Window) {
    let link = WAITING.with(|w| w.borrow().as_ref().map(|w| w.link.clone()));
    if let Some(link) = link {
        gtk::UriLauncher::new(&link).launch(Some(window), gio::Cancellable::NONE, |_| {});
    }
}

/// The welcome is gone, or the person started over: the attempt's link back is never used.
pub fn forget() {
    WAITING.with(|w| *w.borrow_mut() = None);
    KEPT.with(|k| *k.borrow_mut() = None);
}

/// A link the desktop handed the app. Only this attempt's is taken, once; any other is dropped,
/// not even read as a refusal.
pub fn link(uri: &str) {
    let back = WAITING.with(|w| w.borrow().as_ref().and_then(|w| w.attempt.answer(uri)));
    let Some(back) = back else {
        return;
    };
    let Some(waiting) = WAITING.with(|w| w.borrow_mut().take()) else {
        return;
    };
    match back {
        Back::Refused(error) => (waiting.ends.ended)(app_signin::back_refused(&error)),
        Back::Code(code) => redeem(
            waiting.attempt,
            code,
            waiting.terms,
            waiting.words,
            waiting.languages,
            waiting.ends,
        ),
    }
}

/// The code, with this attempt's verifier and the ticked terms, for a session kept here.
fn redeem(
    attempt: Attempt,
    code: String,
    terms: String,
    w: Rc<WordBook>,
    languages: Vec<&'static str>,
    ends: Rc<Ends>,
) {
    glib::spawn_future_local(async move {
        let name = signin::device_name(&w).unwrap_or_else(|e| panic!("{e}"));
        let words: WordBook = (*w).clone();
        let (a, c) = (attempt.clone(), code.clone());
        let done = gio::spawn_blocking(move || {
            // This computer's device key, made the first time: the same device to KIFF each time.
            let key = Arc::new(crate::store::device_key().unwrap_or_else(DeviceKey::generate));
            let device = signin::start_body(&key.public_spki_b64(), &name);
            let body = a.token_body(&c, &terms, &device);
            let token = app_signin::token(&Kiff::new(languages), &body, Some(&words))?;
            keep(&token, &key).map_err(Outcome::Failed)
        })
        .await
        .unwrap_or(Err(Outcome::Failed(KiffError::Unreadable)));
        match done {
            Ok(kept) => (ends.signed_in)(kept),
            Err(Outcome::TermsChanged) => {
                KEPT.with(|k| *k.borrow_mut() = Some((attempt, code, Instant::now())));
                (ends.ended)(Outcome::TermsChanged)
            }
            Err(other) => (ends.ended)(other),
        }
    });
}

/// A session KIFF just handed over, kept (on a worker thread): a session it replaces signs itself
/// out at KIFF first, best effort, so its device doesn't stay there out of the app's reach; then
/// the new one is kept before the window moves on, so a relaunch opens signed in. A keyring that
/// refuses ends the new session at KIFF at once: it would be gone at the next launch while its
/// device stayed at KIFF.
fn keep(token: &signin::DeviceToken, key: &DeviceKey) -> Result<KeptSession, KiffError> {
    let now = chrono::Utc::now().timestamp();
    if let Some(old) = crate::store::load(now) {
        if old.token != token.access_token {
            let _ = Kiff::new(vec![]).sign_out(&old.token);
        }
    }
    let kept = KeptSession::from_token(token, key, now);
    if let Err(refused) = crate::store::save(&kept, now) {
        eprintln!("the keyring refused the session: {}", refused.0);
        let _ = Kiff::new(vec![]).sign_out(&token.access_token);
        return Err(KiffError::Unreadable);
    }
    // The key that signed in stays as this computer's device key, apart from the session, so a
    // sign-out keeps it; kept already, it isn't written again. A keyring that refuses only means
    // the next sign-in makes a new one.
    let kept_already =
        crate::store::device_key().is_some_and(|k| k.public_spki_der() == key.public_spki_der());
    if !kept_already {
        if let Err(refused) = crate::store::keep_device_key(key) {
            eprintln!("the keyring didn't keep the device key: {}", refused.0);
        }
    }
    Ok(kept)
}

/// The terms version in force, read off the main loop; None when KIFF couldn't be read.
pub async fn terms_version(languages: Vec<&'static str>) -> Option<String> {
    gio::spawn_blocking(move || {
        crate::kiff::app_terms(&languages)
            .ok()
            .and_then(|a| app_signin::terms_version(&a))
    })
    .await
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use gtk::gio;
    use gtk::prelude::FileExt;
    use tafs_core::app_signin::{Attempt, Back};

    /// The way back as GTK hands it to `open`: the browser runs `tafs <link>`, GApplication makes
    /// the argument a `GFile` (`g_file_new_for_commandline_arg`), and `open` reads its URI. Where
    /// gvfs is installed, as on most desktops, that URI is written `scheme:///path`: the same link,
    /// which the attempt answers either way. Its query must come through byte for byte.
    #[test]
    fn gio_hands_the_link_back_as_it_came() {
        let link = "dev.kiff.tafs:/oauth?code=c1-_Z9&state=st8_x-Y";
        let file = gio::File::for_commandline_arg(link);
        let uri = file.uri();
        assert!(
            uri == link || uri == link.replacen(":/", ":///", 1),
            "{uri}"
        );
        assert_eq!(
            uri.split_once('?').map(|(_, query)| query),
            Some("code=c1-_Z9&state=st8_x-Y")
        );
        let a = Attempt::with("v", "st8_x-Y");
        assert_eq!(a.answer(&file.uri()), Some(Back::Code("c1-_Z9".into())));
        // Both forms, whichever this machine's GIO writes.
        for back in [link.to_string(), link.replacen(":/", ":///", 1)] {
            assert_eq!(a.answer(&back), Some(Back::Code("c1-_Z9".into())), "{back}");
        }
        // A refusal, with percent-escaped words, comes through too.
        let refused = "dev.kiff.tafs:/oauth?error=access_denied&error_description=The%20person%20declined&state=st8_x-Y";
        let file = gio::File::for_commandline_arg(refused);
        assert_eq!(
            a.answer(&file.uri()),
            Some(Back::Refused("access_denied".into()))
        );
    }
}
