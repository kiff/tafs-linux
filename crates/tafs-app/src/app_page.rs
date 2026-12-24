//! An app's own sign-in page, opened from Coach's card by a tap (`tafs_core::sign_in_tap`): tafs cloud says that this one is a
//! tap, planque gives the page, the browser opens it, and its link back finishes it in the window that waits for it. Nothing is
//! signed here and nobody is sent to their phone. Where planque or tafs cloud wants a signature after all, the card goes on as
//! it does for any other connection.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::{gio, glib};
use tafs_core::session::KeptSession;
use tafs_core::sign_in_tap::{self, Opened, Said, Tap, Waiting};
use tafs_core::signin::KiffError;
use tafs_core::words::WordBook;

use crate::ask_phone::Decline;
use crate::widgets::{outline, primary, text};

/// The card a sign-in is opened from.
#[derive(Clone)]
pub struct At {
    pub tap: Tap,
    pub taf: String,
    pub component: String,
    pub session: String,
    pub kept: KeptSession,
    pub device: Option<String>,
    pub languages: Vec<&'static str>,
}

impl At {
    /// Where its state is kept: for the account, the card in its chat, and the very request, so a new one starts with nothing.
    fn key(&self) -> String {
        [
            self.kept.tenant.as_deref().unwrap_or(""),
            &self.session,
            &self.component,
            &self.tap.grant,
            &self.tap.digest,
        ]
        .join("/")
    }

    fn tenant(&self) -> &str {
        self.kept.tenant.as_deref().unwrap_or("")
    }
}

/// How far a sign-in is.
#[derive(Clone, PartialEq)]
enum Now {
    Opening,
    /// Its page is in the browser.
    Away,
    Checking,
    /// It didn't go through: why, in words.
    Failed(String),
    /// It takes a signature: the card's own way for any other connection.
    Signature,
}

/// What the card does around it: told once planque or tafs cloud has something new to say, and drawn when a signature is wanted.
#[derive(Clone)]
pub struct Around {
    pub decline: Decline,
    pub changed: Rc<dyn Fn()>,
    pub signed: Rc<dyn Fn(&gtk::Box)>,
    pub signed_out: Rc<dyn Fn()>,
}

/// A sign-in whose page is in the browser: `ask` is tafs cloud's, to report on.
struct Away {
    waiting: Waiting,
    at: At,
    ask: Option<String>,
    w: Rc<WordBook>,
    around: Around,
}

thread_local! {
    static STATE: RefCell<BTreeMap<String, Now>> = const { RefCell::new(BTreeMap::new()) };
    static DRAWN: RefCell<BTreeMap<String, glib::WeakRef<gtk::Box>>> = const { RefCell::new(BTreeMap::new()) };
    static AWAY: RefCell<Option<Away>> = const { RefCell::new(None) };
}

fn now_of(at: &At) -> Option<Now> {
    STATE.with(|s| s.borrow().get(&at.key()).cloned())
}

fn set(w: &Rc<WordBook>, at: &At, around: &Around, now: Option<Now>) {
    STATE.with(|s| match now {
        Some(n) => s.borrow_mut().insert(at.key(), n),
        None => s.borrow_mut().remove(&at.key()),
    });
    let drawn = DRAWN.with(|d| d.borrow().get(&at.key()).and_then(glib::WeakRef::upgrade));
    if let Some(b) = drawn {
        draw(&b, w, at, around);
        crate::chat::bring_clear(&b);
    }
}

/// The sign-in's place on its card.
pub fn page_box(w: &Rc<WordBook>, at: At, around: Around) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.set_widget_name("coach.app-page");
    DRAWN.with(|d| d.borrow_mut().insert(at.key(), b.downgrade()));
    draw(&b, w, &at, &around);
    b
}

fn draw(b: &gtk::Box, w: &Rc<WordBook>, at: &At, around: &Around) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
    let line = |words: Option<String>| {
        if let Some(words) = words {
            let l = text(&words, 14, 400, &["tafs-soft"]);
            l.set_accessible_role(gtk::AccessibleRole::Status);
            b.append(&l);
        }
    };
    let now = now_of(at);
    let open = match &now {
        Some(Now::Signature) => return (around.signed)(b),
        Some(Now::Opening) => return line(w.line("connect.opening_sign_in").ok()),
        Some(Now::Checking) => return line(w.line("coach.checking_sign_in").ok()),
        Some(Now::Away) => {
            let (said, again) = match &at.tap.app {
                Some(app) => (
                    w.get("coach.waiting_for_app", &[("app", app)]),
                    w.get("coach.sign_in.open_again_app", &[("app", app)]),
                ),
                None => (
                    w.line("coach.waiting_for_vendor"),
                    w.line("coach.sign_in.open_again"),
                ),
            };
            line(said.ok());
            outline(&again.unwrap_or_default())
        }
        Some(Now::Failed(_)) | None => {
            if let Some(Now::Failed(why)) = &now {
                line(Some(why.clone()));
            }
            let words = match &at.tap.app {
                Some(app) => w.get("connect.v2.sign_in_to", &[("app", app)]),
                None => w.line("coach.sign_in.open_sign_in"),
            };
            primary(&words.unwrap_or_default())
        }
    };
    open.set_widget_name("coach.app-page.open");
    let (w, at, tapped) = (w.clone(), at.clone(), around.clone());
    open.connect_clicked(move |_| {
        glib::spawn_future_local(tap(w.clone(), at.clone(), tapped.clone()));
    });
    b.append(&crate::ask_phone::answers(
        Some(open),
        around.decline.as_ref().map(|d| d()),
    ));
}

/// The session a sign-in began in is still this window's: a link that comes back after somebody signed out finishes nothing.
fn still(at: &At) -> bool {
    crate::ask_phone::kept().is_some_and(|k| k.token == at.kept.token)
}

async fn off<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, KiffError> + Send + 'static,
) -> Result<T, KiffError> {
    gio::spawn_blocking(f)
        .await
        .unwrap_or(Err(KiffError::Offline))
}

/// tafs cloud asked about the card, with this device's read of its connections.
async fn ask(at: &At) -> Result<tafs_core::signin::Answer, KiffError> {
    let at = at.clone();
    off(move || {
        let proof = at
            .device
            .as_deref()
            .and_then(|d| crate::coach::proof(&at.kept, d));
        crate::kiff::setup_approval_ask(
            &at.kept.token,
            &at.languages,
            &at.taf,
            &at.component,
            &at.tap.ask_body(&at.session),
            proof.as_deref(),
        )
    })
    .await
}

/// One of planque's two steps, as the person's own session.
async fn step(
    at: &At,
    (path, body): (String, Vec<u8>),
) -> Result<tafs_core::signin::Answer, KiffError> {
    let (token, languages) = (at.kept.token.clone(), at.languages.clone());
    off(move || crate::kiff::planque_sign_in(&token, &languages, &path, &body)).await
}

async fn tap(w: Rc<WordBook>, at: At, around: Around) {
    if matches!(now_of(&at), Some(Now::Opening | Now::Checking)) || !still(&at) {
        return;
    }
    set(&w, &at, &around, Some(Now::Opening));
    let failed = |why: Option<String>| {
        let why = why.or_else(|| not_opened(&w, &at)).unwrap_or_default();
        set(&w, &at, &around, Some(Now::Failed(why)));
    };
    let said = match ask(&at).await {
        Ok(a) if a.status == 401 => return (around.signed_out)(),
        Ok(a) if (200..300).contains(&a.status) => Said::read(&a.body, &at.tap),
        // The card isn't the one that waits any more.
        Ok(a) if a.status == 409 || a.status == 404 => {
            set(&w, &at, &around, None);
            return (around.changed)();
        }
        Ok(a) => return failed(Some(crate::coach::refusal(&w, &a))),
        Err(e) => return failed(e.words(&w).ok()),
    };
    let ask = match said {
        Said::Open { ask } => ask,
        Said::Settled { .. } => {
            set(&w, &at, &around, None);
            return (around.changed)();
        }
        Said::ReadAgain { note } => {
            failed(note.or_else(|| w.line("version.out_of_date_card").ok()));
            return (around.changed)();
        }
        Said::Signature => return set(&w, &at, &around, Some(Now::Signature)),
    };
    let opened = match step(&at, at.tap.open(at.tenant())).await {
        Ok(a) if a.status == 401 => return (around.signed_out)(),
        Ok(a) => {
            let opened = Opened::read(a.status, &a.body);
            if matches!(opened, Opened::No(_)) {
                eprintln!(
                    "an app's sign-in didn't open: {}",
                    sign_in_tap::why(a.status, &a.body)
                );
            }
            opened
        }
        Err(e) => return failed(e.words(&w).ok()),
    };
    match opened {
        Opened::Signature => set(&w, &at, &around, Some(Now::Signature)),
        Opened::No(why) => failed(why),
        Opened::Held(code) => finish(w, at, ask, code, around).await,
        Opened::Page(page) => {
            let waiting = Waiting::new(at.tap.clone(), at.tenant(), Instant::now());
            // One at a time: a page opened later is the one the browser comes back from.
            let before = AWAY.with(|a| {
                a.borrow_mut().replace(Away {
                    waiting,
                    at: at.clone(),
                    ask,
                    w: w.clone(),
                    around: around.clone(),
                })
            });
            if let Some(b) = before.filter(|b| b.at.key() != at.key()) {
                set(&b.w, &b.at, &b.around, None);
            }
            set(&w, &at, &around, Some(Now::Away));
            let window = DRAWN
                .with(|d| d.borrow().get(&at.key()).and_then(glib::WeakRef::upgrade))
                .and_then(|b| b.root())
                .and_downcast::<gtk::Window>();
            gtk::UriLauncher::new(&page).launch(
                window.as_ref(),
                gio::Cancellable::NONE,
                move |went| {
                    if went.is_err() {
                        // No page opened, so no link of its is waited for.
                        forget(&at);
                        set(
                            &w,
                            &at,
                            &around,
                            Some(Now::Failed(not_opened(&w, &at).unwrap_or_default())),
                        );
                    }
                },
            );
        }
    }
}

/// The sign-in that waits is `at`'s: not waited for any more.
fn forget(at: &At) {
    AWAY.with(|a| {
        let mut a = a.borrow_mut();
        if a.as_ref().is_some_and(|w| w.at.key() == at.key()) {
            *a = None;
        }
    });
}

fn not_opened(w: &WordBook, at: &At) -> Option<String> {
    match &at.tap.app {
        Some(app) => w.get("connect.no_sign_in_link", &[("vendor", app)]).ok(),
        None => w.line("error.ours").ok(),
    }
}

/// The link the browser brought back (`tafs://planque/signed-in`): the waiting sign-in's own, once. Any other says nothing.
pub fn link(uri: &str) {
    let now = Instant::now();
    let away = AWAY.with(|a| sign_in_tap::take(&mut a.borrow_mut(), |w| &w.waiting, uri, now));
    let Some((away, code)) = away.filter(|(a, _)| still(&a.at)) else {
        return;
    };
    glib::spawn_future_local(finish(away.w, away.at, away.ask, code, away.around));
}

/// planque takes the code, then tafs cloud hears what planque said and reads planque's own record of it.
async fn finish(w: Rc<WordBook>, at: At, asked: Option<String>, code: String, around: Around) {
    set(&w, &at, &around, Some(Now::Checking));
    let confirmed = match step(&at, at.tap.confirm(at.tenant(), &code)).await {
        Ok(a) if a.status == 401 => return (around.signed_out)(),
        Ok(a) if (200..300).contains(&a.status) => status_of(&a.body),
        Ok(a) => {
            let said = serde_json::from_slice::<serde_json::Value>(&a.body)
                .ok()
                .and_then(|v| v["words"].as_str().map(str::to_string))
                .filter(|s| !s.trim().is_empty());
            return set(
                &w,
                &at,
                &around,
                Some(Now::Failed(
                    said.or_else(|| not_finished(&w, &at)).unwrap_or_default(),
                )),
            );
        }
        Err(e) => {
            return set(
                &w,
                &at,
                &around,
                Some(Now::Failed(e.words(&w).unwrap_or_default())),
            );
        }
    };
    let told = match &asked {
        Some(id) => {
            let (at, id) = (at.clone(), id.clone());
            let body = sign_in_tap::report_body(confirmed.as_deref(), &at.session);
            off(move || {
                let proof = at
                    .device
                    .as_deref()
                    .and_then(|d| crate::coach::proof(&at.kept, d));
                crate::kiff::setup_approval_report(
                    &at.kept.token,
                    &at.languages,
                    &at.taf,
                    &at.component,
                    &id,
                    &body,
                    None,
                    proof.as_deref(),
                )
            })
            .await
        }
        // A sign-in's card is asked about again: tafs cloud reads planque, and answers Coach itself.
        None => ask(&at).await,
    };
    match told {
        Ok(a) if a.status == 401 => return (around.signed_out)(),
        Ok(a) if (200..300).contains(&a.status) || a.status == 409 => set(&w, &at, &around, None),
        Ok(a) => set(
            &w,
            &at,
            &around,
            Some(Now::Failed(crate::coach::refusal(&w, &a))),
        ),
        Err(e) => set(
            &w,
            &at,
            &around,
            Some(Now::Failed(e.words(&w).unwrap_or_default())),
        ),
    }
    (around.changed)();
}

fn not_finished(w: &WordBook, at: &At) -> Option<String> {
    match &at.tap.app {
        Some(app) => w.get("coach.not_connected", &[("vendor", app)]).ok(),
        None => w.line("error.ours").ok(),
    }
}

fn status_of(body: &[u8]) -> Option<String> {
    serde_json::from_slice::<serde_json::Value>(body).ok()?["status"]
        .as_str()
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    /// Attack: a link back finishes a sign-in after its person signed out, or a second time.
    #[test]
    fn a_link_back_finishes_its_own_sign_in_once_and_in_its_own_session() {
        let this = include_str!("app_page.rs");
        let link = &this[this.find("\npub fn link(").unwrap()..];
        let link = &link[..link.find("\n}\n").unwrap()];
        assert!(link.contains("sign_in_tap::take(&mut a.borrow_mut()"));
        assert!(link.contains("filter(|(a, _)| still(&a.at))"));
    }

    /// Attack: a tap signs something, or a computer's person is sent to their phone for it.
    #[test]
    fn nothing_is_signed_and_the_phone_isnt_asked() {
        let this = include_str!("app_page.rs");
        let code = &this[..this.find("#[cfg(test)]").unwrap()];
        for never in [
            "sign_b64",
            "report_signature",
            "key_approval",
            "grant_box",
            "asks::",
        ] {
            assert!(!code.contains(never), "{never}");
        }
    }
}
