//! Adding this computer with a phone (tafs-macos `SignInView.pairing`, `SignInModel.pair`, and
//! `QRCode`): the QR code, where to scan it on the phone, the 6-character check code, and that
//! this computer is waiting. Shown as the sign-in is: a dialog over what's open, with Cancel.
//!
//! - **The keyring first.** Before a code is shown, the keyring is asked to take a session
//!   (`store::check_writable`); if it refuses, the pairing stops there, with no code to approve.
//! - **Each code is new**: a new device key and a new nonce. KIFF refuses a pairing for a key that
//!   is already a device's, so a view-only computer pairs with a key of its own, never its old one.
//! - **The new session is kept first**, then a session it replaces is signed out at KIFF. If the
//!   pairing doesn't happen (the code runs out, KIFF refuses, the person cancels), nothing is kept
//!   and nothing is signed out.
//! - **Cancel** stops the claims; a session handed over to a closed pairing ends at KIFF at once.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::{gio, glib};
use tafs_core::keys::DeviceKey;
use tafs_core::pairing::{self, Cancelled, Clock, QrModules, Stopped};
use tafs_core::session::KeptSession;
use tafs_core::signin::{self, KiffError};
use tafs_core::words::WordBook;

use crate::app_sign_in;
use crate::kiff::Kiff;
use crate::widgets::{outline, primary, text};

/// How a pairing ended short of a kept session: as the claims stopped, or the keyring refused it.
enum Ended {
    Stopped(Stopped),
    Keyring,
}

/// The keyring refused to keep the sign-in (`pair.keyring_refused`): what it needs, in words,
/// never the keyring's own error.
fn keyring_refused(w: &WordBook) -> String {
    w.line("pair.keyring_refused").unwrap_or_default()
}

/// The step a refused keyring stops at: its own line, drawn alone.
fn keyring_step(w: &WordBook) -> Step {
    Step::Refused(keyring_refused(w))
}

/// The QR code's side on screen, as tafs-macos draws it, and its white margin.
const SIDE: i32 = 220;
const MARGIN: i32 = 12;

/// The claims' wait: the interval in slices of half a second, stopped when the pairing closes.
struct Waiting {
    started: Instant,
    cancelled: Arc<AtomicBool>,
}

impl Clock for Waiting {
    fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
    fn wait(&self, d: Duration) -> Result<(), Cancelled> {
        let slice = Duration::from_millis(500);
        let mut waited = Duration::ZERO;
        while waited < d {
            if self.cancelled.load(Ordering::SeqCst) {
                return Err(Cancelled);
            }
            let step = slice.min(d - waited);
            std::thread::sleep(step);
            waited += step;
        }
        if self.cancelled.load(Ordering::SeqCst) {
            return Err(Cancelled);
        }
        Ok(())
    }
}

/// A code on screen: the QR code's text and the check code.
#[derive(Clone)]
pub struct Code {
    pub text: String,
    pub check: String,
    /// Why no security key goes with this code (no libfido2 here), under it. None otherwise.
    pub key_note: Option<String>,
}

/// What the pairing shows: its code, a code that ran out, or why it didn't work.
enum Step {
    Starting,
    Code(Code),
    Expired,
    Failed(String),
    /// Refused with a whole line of its own (the keyring's: what it needs, and to show a new code),
    /// drawn as it is: never inside `pair.failed`, whose own sentence would say it again.
    Refused(String),
    /// Put aside while the other way runs (the sign-in's Continue): no code, no claim, and "Show
    /// the code" to start again.
    Paused,
}

struct Ui {
    code_box: gtk::Box,
    qr: gtk::DrawingArea,
    modules: Rc<RefCell<Option<QrModules>>>,
    check: gtk::Label,
    starting: gtk::Spinner,
    note: gtk::Label,
    again: gtk::Button,
    /// The sign-in's half: "It will ask whether this computer shows {code}." (`pairCheck`).
    check_line: Option<gtk::Label>,
}

/// A QR code drawn as squares, crisp at any scale: black modules on white, with a white margin
/// (the quiet zone) around them.
fn qr_area(modules: Rc<RefCell<Option<QrModules>>>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_content_width(SIDE + 2 * MARGIN);
    area.set_content_height(SIDE + 2 * MARGIN);
    area.set_halign(gtk::Align::Center);
    area.set_draw_func(move |_, cr, width, height| {
        cr.set_source_rgb(1.0, 1.0, 1.0);
        let r = 12.0;
        let (w, h) = (f64::from(width), f64::from(height));
        cr.new_sub_path();
        cr.arc(w - r, r, r, -std::f64::consts::FRAC_PI_2, 0.0);
        cr.arc(w - r, h - r, r, 0.0, std::f64::consts::FRAC_PI_2);
        cr.arc(
            r,
            h - r,
            r,
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::PI,
        );
        cr.arc(r, r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
        cr.close_path();
        let _ = cr.fill();
        let Some(m) = modules.borrow().clone() else {
            return;
        };
        let side = f64::from(width.min(height) - 2 * MARGIN);
        let cell = (side / m.width as f64).floor().max(1.0);
        let drawn = cell * m.width as f64;
        let x0 = ((w - drawn) / 2.0).round();
        let y0 = ((h - drawn) / 2.0).round();
        cr.set_source_rgb(0.0, 0.0, 0.0);
        for y in 0..m.width {
            for x in 0..m.width {
                if m.is_dark(x, y) {
                    cr.rectangle(x0 + x as f64 * cell, y0 + y as f64 * cell, cell, cell);
                }
            }
        }
        let _ = cr.fill();
    });
    area
}

fn show(ui: &Ui, w: &WordBook, step: &Step) {
    let device = w.line("device.linux").unwrap_or_default();
    ui.code_box.set_visible(matches!(step, Step::Code(_)));
    ui.starting.set_visible(matches!(step, Step::Starting));
    ui.starting.set_spinning(matches!(step, Step::Starting));
    ui.note.set_visible(match step {
        Step::Expired | Step::Failed(_) | Step::Refused(_) => true,
        Step::Code(code) => code.key_note.is_some(),
        _ => false,
    });
    ui.again.set_visible(matches!(
        step,
        Step::Expired | Step::Failed(_) | Step::Refused(_) | Step::Paused
    ));
    ui.note.remove_css_class("tafs-no");
    ui.note.remove_css_class("tafs-dim");
    match step {
        Step::Starting => {}
        Step::Paused => {
            *ui.modules.borrow_mut() = None;
            ui.again
                .set_label(&w.line("sign_in.show_code").unwrap_or_default());
        }
        Step::Code(code) => {
            *ui.modules.borrow_mut() = pairing::qr(&code.text);
            ui.qr.queue_draw();
            ui.check.set_label(&code.check);
            if let Some(note) = &code.key_note {
                ui.note.set_label(note);
                ui.note.add_css_class("tafs-dim");
            }
            if let Some(line) = &ui.check_line {
                line.set_label(
                    &w.get(
                        "sign_in.pair_check",
                        &[("device", &device), ("code", &code.check)],
                    )
                    .unwrap_or_default(),
                );
            }
        }
        Step::Expired => {
            ui.note
                .set_label(&w.line("pair.code_expired").unwrap_or_default());
            ui.note.add_css_class("tafs-dim");
            ui.again
                .set_label(&w.line("pair.new_code").unwrap_or_default());
        }
        Step::Failed(_) | Step::Refused(_) => {
            ui.note
                .set_label(&failed_note(step, w, &device).unwrap_or_default());
            ui.note.add_css_class("tafs-no");
            ui.again
                .set_label(&w.line("common.try_again").unwrap_or_default());
        }
    }
}

/// The note under a pairing that didn't work: KIFF's or the app's reason inside `pair.failed`, or a
/// line that says it all (`Step::Refused`) as it is.
fn failed_note(step: &Step, w: &WordBook, device: &str) -> Option<String> {
    match step {
        Step::Failed(why) => w
            .get("pair.failed", &[("device", device), ("why", why)])
            .ok(),
        Step::Refused(line) => Some(line.clone()),
        _ => None,
    }
}

/// Where a claim KIFF refused stops. KIFF answers 409 `already_paired` (or `key_registered`) when
/// the claim's key is already one of the account's devices: that's said in words, alone
/// (`pair.refused_key_registered`), and the next code makes a new key. Anything else says why
/// inside `pair.failed`.
fn claim_step(e: &KiffError, w: &WordBook) -> Step {
    if let KiffError::Server {
        status: 409,
        message,
        ..
    } = e
    {
        if message == "already_paired" || message == "key_registered" {
            let device = w.line("device.linux").unwrap_or_default();
            if let Ok(line) = w.get("pair.refused_key_registered", &[("device", &device)]) {
                return Step::Refused(line);
            }
        }
    }
    Step::Failed(why(e, w))
}

/// Why a pairing didn't work, as `pair.failed` names it: KIFF's words for the person, else the app's line for what happened.
/// Never KIFF's own code.
fn why(e: &KiffError, w: &WordBook) -> String {
    let why = e.words(w).unwrap_or_default();
    // `pair.failed` ends the sentence itself.
    why.trim_end_matches('.').to_string()
}

/// What runs when the person starts the pairing again, once someone asks.
type Hook = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// A pairing on screen: what it draws, and how to stop it (closing what holds it).
pub struct Pairing {
    pub root: gtk::Box,
    /// In the guide, where its step's title and lines go, between the two codes.
    pub middle: gtk::Box,
    attempt: Rc<RefCell<Arc<AtomicBool>>>,
    ui: Rc<Ui>,
    w: Rc<WordBook>,
    restarted: Hook,
}

impl Pairing {
    /// Stops its claims: a session KIFF hands over after this ends at KIFF at once.
    pub fn stop(&self) {
        self.attempt.borrow().store(true, Ordering::SeqCst);
    }

    /// Stops it and puts it aside, the code gone, with "Show the code" to start again: one way
    /// to sign in at a time.
    pub fn pause(&self) {
        self.stop();
        show(&self.ui, &self.w, &Step::Paused);
    }

    /// Runs `f` whenever the person starts it again (a new code, Try again, Show the code), before
    /// it starts: the sign-in stops the other way there.
    pub fn connect_restarted(&self, f: impl Fn() + 'static) {
        *self.restarted.borrow_mut() = Some(Rc::new(f));
    }
}

/// Where a pairing stands: alone in its dialog, as the sign-in's right half, or under the guide's own title and lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Alone,
    Half,
    Guide,
}

/// The pairing, started. Alone (`present`): the title, the QR, where to scan it, the check code,
/// the wait. `embedded`: the sign-in's right half, as the Mac's `phoneHalf`: "Sign in with your phone",
/// the QR, "Scan with tafs", then where to scan it, and the check code and the wait in its panel. `done` gets the kept session; whoever holds the pairing closes.
pub fn body(
    w: Rc<WordBook>,
    languages: Vec<&'static str>,
    replaced: Option<KeptSession>,
    done: Rc<dyn Fn(KeptSession)>,
    preview: bool,
    look: Look,
) -> Pairing {
    let embedded = look == Look::Half;
    let l = {
        let w = w.clone();
        move |k: &str| w.line(k).unwrap_or_else(|e| panic!("{e}"))
    };
    let device = l("device.linux");

    let content = gtk::Box::new(gtk::Orientation::Vertical, if embedded { 22 } else { 18 });
    content.set_margin_start(32);
    content.set_margin_end(32);
    content.set_margin_top(if embedded { 32 } else { 12 });
    content.set_margin_bottom(32);
    if look == Look::Guide {
        // Its sheet has the edges.
        for set in [gtk::Box::set_margin_start, gtk::Box::set_margin_end] {
            set(&content, 0);
        }
        content.set_margin_top(0);
        content.set_margin_bottom(0);
    }
    let centred = |label: gtk::Label| {
        label.set_xalign(0.5);
        label.set_justify(gtk::Justification::Center);
        label
    };
    let steps = || {
        w.get(
            "pair.steps",
            &[
                ("account", &l("settings.title")),
                ("devices", &l("settings.devices.title")),
                ("pair", &l("settings.devices.pair")),
            ],
        )
        .unwrap()
    };

    let modules: Rc<RefCell<Option<QrModules>>> = Rc::new(RefCell::new(None));
    let qr = qr_area(modules.clone());
    qr.update_property(&[gtk::accessible::Property::Label(
        &w.get("pair.title", &[("device", &device)]).unwrap(),
    )]);
    let check = gtk::Label::new(None);
    check.set_selectable(true);
    check.add_css_class("tafs-code");
    let wait_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let spinner = gtk::Spinner::new();
    spinner.start();
    wait_row.append(&spinner);
    let code_box = gtk::Box::new(gtk::Orientation::Vertical, 18);
    let starting = gtk::Spinner::new();
    starting.set_halign(gtk::Align::Center);
    let check_line_label = text("", 13, 400, &["tafs-dim"]);
    let middle = gtk::Box::new(gtk::Orientation::Vertical, 0);

    if embedded {
        // The half's title beside its drawing, the QR on its white card, then how to scan it.
        let head = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        head.set_halign(gtk::Align::Center);
        head.append(&crate::connected::phone_art(64));
        let title = text(&l("sign_in.with_phone"), 24, 700, &["tafs-ink"]);
        title.set_valign(gtk::Align::Center);
        // On one line where there's room; a longer language still wraps.
        title.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
        head.append(&title);
        content.append(&head);
        let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
        card.add_css_class("tafs-qr-card");
        card.set_halign(gtk::Align::Center);
        card.append(&qr);
        code_box.append(&card);
        content.append(&code_box);
        starting.set_size_request(-1, SIDE + 2 * MARGIN);
        content.append(&starting);
        let scan = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        scan.set_halign(gtk::Align::Center);
        scan.append(&crate::widgets::symbol("tafs-viewfinder-symbolic", 17));
        scan.append(&text(&l("sign_in.scan_with_tafs"), 17, 400, &["tafs-soft"]));
        content.append(&scan);
        // Once there's a code: where to scan it, then the check code in its panel, and the wait.
        let lines = gtk::Box::new(gtk::Orientation::Vertical, 14);
        lines.set_halign(gtk::Align::Center);
        lines.set_size_request(380, -1);
        lines.append(&centred(text(
            &w.get(
                "sign_in.pair_how",
                &[
                    ("account", &l("settings.title")),
                    ("devices", &l("settings.devices.title")),
                    ("add", &l("settings.devices.pair")),
                ],
            )
            .unwrap(),
            14,
            400,
            &["tafs-dim"],
        )));
        let p = crate::widgets::panel(true);
        p.append(&centred(crate::widgets::eyebrow(
            &l("sign_in.your_code"),
            false,
        )));
        check.set_xalign(0.5);
        p.append(&check);
        check_line_label.set_xalign(0.5);
        check_line_label.set_justify(gtk::Justification::Center);
        p.append(&check_line_label);
        wait_row.set_halign(gtk::Align::Center);
        wait_row.append(&text(&l("sign_in.pair_waiting"), 14, 400, &["tafs-soft"]));
        p.append(&wait_row);
        lines.append(&p);
        // Shown with the QR, once there's a code.
        code_box
            .bind_property("visible", &lines, "visible")
            .sync_create()
            .build();
        content.append(&lines);
    } else {
        let title = text(
            &w.get("pair.title", &[("device", &device)]).unwrap(),
            24,
            700,
            &["tafs-ink"],
        );
        title.set_xalign(0.5);
        title.set_justify(gtk::Justification::Center);
        if look == Look::Alone {
            content.append(&title);
            code_box.append(&qr);
            code_box.append(&centred(text(&steps(), 14, 400, &["tafs-dim"])));
        } else {
            // The guide's: the code to scan on its picture's ground, then the step's own title and lines (`middle`), which stay
            // whatever becomes of the code, then the code to compare.
            let ground = gtk::Box::new(gtk::Orientation::Vertical, 0);
            ground.add_css_class("tafs-first-picture");
            ground.add_css_class("pairing_code");
            ground.append(&qr);
            code_box
                .bind_property("visible", &ground, "visible")
                .sync_create()
                .build();
            content.append(&ground);
            content.append(&starting);
            content.append(&middle);
        }
        code_box.append(&centred(text(
            &w.get("pair.check_code_lead", &[("device", &device)])
                .unwrap(),
            14,
            400,
            &["tafs-ink"],
        )));
        check.set_halign(gtk::Align::Center);
        check.add_css_class("tafs-check-code");
        code_box.append(&check);
        wait_row.set_halign(gtk::Align::Center);
        wait_row.append(&text(&l("pair.waiting"), 14, 400, &["tafs-soft"]));
        code_box.append(&wait_row);
        content.append(&code_box);
        if look == Look::Alone {
            content.append(&starting);
        }
    }
    let note = centred(text("", 14, 400, &[]));
    content.append(&note);
    let again = if embedded { outline("") } else { primary("") };
    again.set_halign(gtk::Align::Center);
    again.set_hexpand(false);
    content.append(&again);

    let ui = Rc::new(Ui {
        code_box,
        qr,
        modules,
        check,
        starting,
        note,
        again,
        check_line: embedded.then_some(check_line_label),
    });
    // The attempt on screen: a new one stops the last, and closing stops it.
    let attempt: Rc<RefCell<Arc<AtomicBool>>> =
        Rc::new(RefCell::new(Arc::new(AtomicBool::new(false))));

    let begin: Rc<dyn Fn()> = {
        let (ui, attempt, w, languages, done, replaced) = (
            ui.clone(),
            attempt.clone(),
            w.clone(),
            languages.clone(),
            done.clone(),
            replaced.clone(),
        );
        Rc::new(move || {
            attempt.borrow().store(true, Ordering::SeqCst);
            // No code for a first sign-in the terms weren't ticked for (`pairing::consent`).
            let Some(consent) = pairing::consent(replaced.is_some(), ticked_terms()) else {
                return show(&ui, &w, &Step::Paused);
            };
            let cancelled = Arc::new(AtomicBool::new(false));
            *attempt.borrow_mut() = cancelled.clone();
            show(&ui, &w, &Step::Starting);
            let (ui, w, languages, done, replaced) = (
                ui.clone(),
                w.clone(),
                languages.clone(),
                done.clone(),
                replaced.clone(),
            );
            glib::spawn_future_local(async move {
                // The keyring takes a session, or no code is shown.
                let writable = gio::spawn_blocking(|| {
                    crate::store::check_writable(chrono::Utc::now().timestamp())
                })
                .await
                .unwrap_or(Err(crate::store::StoreError("keyring")));
                if cancelled.load(Ordering::SeqCst) {
                    return;
                }
                if let Err(refused) = writable {
                    eprintln!("the keyring refused before pairing: {}", refused.0);
                    return show(&ui, &w, &keyring_step(&w));
                }
                let name = signin::device_name(&w, &crate::kiff::this_computer())
                    .unwrap_or_else(|e| panic!("{e}"));
                let key = Arc::new(DeviceKey::generate());
                let nonce = pairing::nonce();
                let mut payload = pairing::Payload::new(&key, &name, &nonce, chrono::Utc::now());
                // A security key plugged in is added before the code shows, so the code names it;
                // without one, or with "Pair without", the computer pairs view-only, as today.
                let (added, key_note) =
                    match add_key(w.clone(), &ui.code_box, &nonce, &payload.pub_key, &name).await {
                        KeyAdd::Added(a) => (Some(a), None),
                        KeyAdd::Without => (None, None),
                        // Said under the code, never skipped in silence: the pairing goes on
                        // without the key, and the line says how to add one.
                        KeyAdd::NoLibrary => (
                            None,
                            tafs_core::security_key::words::no_library_pairing(&w).ok(),
                        ),
                    };
                if cancelled.load(Ordering::SeqCst) {
                    return;
                }
                let check = match &added {
                    Some(a) => {
                        payload = payload.with_credential(a.credential.clone());
                        tafs_core::pairing_key::check_code(
                            &key.public_spki_der(),
                            &a.credential.public_key,
                        )
                    }
                    None => pairing::check_code(&key.public_spki_der()),
                };
                let code = Code {
                    text: payload.text(),
                    check,
                    key_note,
                };
                show(&ui, &w, &Step::Code(code));
                let proof = pairing::claim_proof(&key, &nonce);
                let body = match &added {
                    Some(a) => pairing::claim_body_with_key(
                        &nonce,
                        &payload.pub_key,
                        &proof,
                        a.proof.clone(),
                        &consent,
                    ),
                    None => pairing::claim_body(&nonce, &payload.pub_key, &proof, &consent),
                };
                let credential = added.map(|a| a.credential);
                let clock = Waiting {
                    started: Instant::now(),
                    cancelled: cancelled.clone(),
                };
                let words: WordBook = (*w).clone();
                let gone = cancelled.clone();
                let on = replaced.as_ref().map(|old| old.token.clone());
                let finished = gio::spawn_blocking(move || {
                    let token = pairing::wait(&Kiff::new(languages), &clock, &body, Some(&words))
                        .map_err(Ended::Stopped)?;
                    let now = chrono::Utc::now().timestamp();
                    // Closed while KIFF handed it over, or the session it was started on has
                    // ended: nobody holds it here, so it ends at KIFF.
                    let stands = on.is_none() || {
                        let here = crate::store::load(now).map(|k| k.token);
                        pairing::stands(on.as_deref(), here.as_deref())
                    };
                    if gone.load(Ordering::SeqCst) || !stands {
                        let _ = Kiff::new(vec![]).sign_out(&token.access_token);
                        return Err(Ended::Stopped(Stopped::Cancelled));
                    }
                    // The new session and its key are kept first, view-only: a software key
                    // approves nothing (`pairing::kept`); with a security key, its credential,
                    // only when KIFF granted passkey (`kept_with_key`).
                    let kept = match &credential {
                        Some(c) => pairing::kept_with_key(&token, &key, c, now),
                        None => pairing::kept(&token, &key, now),
                    };
                    if let Err(refused) = crate::store::save(&kept, now) {
                        eprintln!("the keyring refused the session: {}", refused.0);
                        let _ = Kiff::new(vec![]).sign_out(&token.access_token);
                        return Err(Ended::Keyring);
                    }
                    Ok::<KeptSession, Ended>(kept)
                })
                .await
                .unwrap_or(Err(Ended::Stopped(Stopped::Failed(KiffError::Unreadable))));
                let stopped = cancelled.load(Ordering::SeqCst);
                if let Ok(kept) = finished {
                    if let Some(kept) = app_sign_in::landed(kept, replaced, stopped).await {
                        done(kept)
                    }
                    return;
                }
                if stopped {
                    return;
                }
                match finished {
                    Ok(_) => {}
                    Err(Ended::Stopped(Stopped::Cancelled)) => {}
                    Err(Ended::Stopped(Stopped::Failed(KiffError::Expired))) => {
                        show(&ui, &w, &Step::Expired)
                    }
                    // The terms changed since the welcome's tick: the pairing stops, and the
                    // welcome asks for the tick again.
                    Err(Ended::Stopped(Stopped::Failed(e))) if pairing::is_terms_outdated(&e) => {
                        if let Some(changed) = take_terms_changed() {
                            changed();
                        }
                    }
                    Err(Ended::Stopped(Stopped::Failed(e))) => show(&ui, &w, &claim_step(&e, &w)),
                    Err(Ended::Keyring) => show(&ui, &w, &keyring_step(&w)),
                }
            });
        })
    };
    // A screenshot's: a code made here, never claimed.
    let sample = {
        let (ui, w) = (ui.clone(), w.clone());
        move || {
            let key = DeviceKey::generate();
            let name = signin::device_name(&w, &crate::kiff::this_computer()).unwrap_or_default();
            let payload = pairing::Payload::new(&key, &name, &pairing::nonce(), chrono::Utc::now());
            show(
                &ui,
                &w,
                &Step::Code(Code {
                    text: payload.text(),
                    check: pairing::check_code(&key.public_spki_der()),
                    key_note: None,
                }),
            );
        }
    };
    let restarted: Hook = Rc::new(RefCell::new(None));
    {
        let (begin, restarted, sample) = (begin.clone(), restarted.clone(), sample.clone());
        ui.again.connect_clicked(move |_| {
            let hook = restarted.borrow().clone();
            if let Some(hook) = hook {
                hook();
            }
            if preview {
                sample();
            } else {
                begin();
            }
        });
    }
    if preview {
        sample();
    } else {
        begin();
    }
    Pairing {
        root: content,
        middle,
        attempt,
        ui,
        w,
        restarted,
    }
}

/// The terms version the welcome's tick agreed to, and what to do when KIFF says they changed.
type Ticked = (String, Rc<dyn Fn()>);

/// A security key added at pairing: its credential, and the claim's proof that it made it.
struct Added {
    credential: tafs_core::pairing_key::Credential,
    proof: serde_json::Value,
}

/// What came of offering a security key at pairing.
enum KeyAdd {
    /// The key's credential, made for this pairing.
    Added(Added),
    /// No key: none or several plugged in, the key off, or the person paired without one.
    Without,
    /// No libfido2 here (or one too old): no key can be added, and the code says why.
    NoLibrary,
}

/// With the key on (`passkey::ENABLED`) and one key plugged in: the PIN sheet in its "add" mode,
/// a credential made on the key over this pairing's nonce and `pub`, read and checked as KIFF
/// checks it. `Without` when the key is off, no key or several are plugged in, or the person
/// paired without one; `NoLibrary` when this computer can't ask a key at all.
async fn add_key(
    w: Rc<WordBook>,
    parent: &gtk::Box,
    nonce: &str,
    pub_key: &str,
    name: &str,
) -> KeyAdd {
    use tafs_core::{pairing_key, passkey, security_key::CredentialAsk};
    if !passkey::ENABLED {
        return KeyAdd::Without;
    }
    match crate::fido_key::plugged() {
        Ok(1) => {}
        Err(_) => return KeyAdd::NoLibrary,
        Ok(_) => return KeyAdd::Without,
    }
    let message = pairing_key::credential_message(nonce, pub_key);
    let client_data = pairing_key::create_client_data_json(&message);
    let Ok(ask) = CredentialAsk::new(
        &passkey::client_data_hash(&client_data),
        &passkey::client_data_hash(pub_key.as_bytes()),
        name,
    ) else {
        return KeyAdd::Without;
    };
    let made: Arc<std::sync::Mutex<Option<Added>>> = Arc::new(std::sync::Mutex::new(None));
    let open = Arc::new(crate::fido_key::OpenKey::default());
    let attempt: crate::pin_sheet::Attempt = {
        let (open, made) = (open.clone(), made.clone());
        Arc::new(move |pin| {
            let k = open.make_credential(&ask, Some(pin))?;
            let credential = pairing_key::read_created(&k.authenticator_data)
                .map_err(|_| crate::fido_key::KeyError::Unreadable)?;
            *made.lock().unwrap_or_else(|e| e.into_inner()) = Some(Added {
                credential,
                proof: pairing_key::credential_proof(&client_data, &k.authenticator_data),
            });
            Ok(())
        })
    };
    let read_tries: crate::pin_sheet::ReadTries = {
        let open = Arc::new(crate::fido_key::OpenKey::default());
        Arc::new(move || open.tries_left())
    };
    let stop: crate::pin_sheet::StopKey = {
        let open = open.clone();
        Arc::new(move || open.cancel())
    };
    let (tx, rx) = async_channel::bounded::<()>(1);
    let done: crate::pin_sheet::Done = Rc::new(move |_| {
        let _ = tx.try_send(());
    });
    crate::pin_sheet::present_add(w, parent, attempt, read_tries, stop, done);
    let _ = rx.recv().await;
    let added = made.lock().unwrap_or_else(|e| e.into_inner()).take();
    added.map_or(KeyAdd::Without, KeyAdd::Added)
}

thread_local! {
    /// From the welcome, after its tick: the terms version the claim carries, and what to do when
    /// KIFF says they changed (close, untick, say why). None from anywhere else.
    static AFTER_TICK: std::cell::RefCell<Option<Ticked>> =
        const { std::cell::RefCell::new(None) };
    /// Adding this computer over what's open, while it is: the dialog, whose closing stops it.
    static ADDING: std::cell::RefCell<Option<glib::WeakRef<adw::Dialog>>> =
        const { std::cell::RefCell::new(None) };
}

/// The next pairing comes from the welcome's tick: its claim carries `terms`, and `changed` runs
/// if KIFF says the terms changed since.
pub fn after_tick(terms: String, changed: Rc<dyn Fn()>) {
    AFTER_TICK.with(|t| *t.borrow_mut() = Some((terms, changed)));
}

/// However the pairing ends, the ticked version goes with it: the next one reads a fresh one.
pub fn forget_tick() {
    AFTER_TICK.with(|t| *t.borrow_mut() = None);
}

/// The session this computer was signed in with is over: adding it with the phone, started on that
/// session, stops and closes. The welcome's own code isn't a dialog, and waits on its tick.
pub fn session_ended() {
    let open = ADDING.with(|a| a.borrow_mut().take());
    if let Some(dialog) = open.and_then(|d| d.upgrade()) {
        dialog.force_close();
    }
}

fn ticked_terms() -> Option<String> {
    AFTER_TICK.with(|t| t.borrow().as_ref().map(|(v, _)| v.clone()))
}

fn take_terms_changed() -> Option<Rc<dyn Fn()>> {
    AFTER_TICK.with(|t| t.borrow_mut().take().map(|(_, f)| f))
}

/// The pairing alone, as a dialog over what's open, with Cancel: from the welcome, or to pair a
/// view-only computer again.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    w: Rc<WordBook>,
    languages: Vec<&'static str>,
    replaced: Option<KeptSession>,
    done: Rc<dyn Fn(KeptSession)>,
    preview: bool,
) {
    let device = w.line("device.linux").unwrap_or_default();
    let dialog = adw::Dialog::new();
    // From the welcome's tick: terms that changed close the pairing before the welcome unticks.
    let ticked = AFTER_TICK.with(|t| t.borrow_mut().take());
    if let Some((terms, changed)) = ticked {
        let d = dialog.clone();
        after_tick(
            terms,
            Rc::new(move || {
                d.close();
                changed();
            }),
        );
    }
    dialog.connect_closed(|_| forget_tick());
    let close_and_done: Rc<dyn Fn(KeptSession)> = {
        let dialog = dialog.clone();
        Rc::new(move |kept| {
            dialog.close();
            done(kept);
        })
    };
    let pairing = Rc::new(body(
        w.clone(),
        languages,
        replaced,
        close_and_done,
        preview,
        Look::Alone,
    ));
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_child(Some(&pairing.root));
    scroller.set_vexpand(true);

    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(false);
    header.set_show_start_title_buttons(false);
    let cancel = gtk::Button::with_label(&w.line("common.cancel").unwrap_or_default());
    cancel.add_css_class("flat");
    header.pack_start(&cancel);
    header.set_title_widget(Some(&gtk::Label::new(None)));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroller));
    crate::widgets::ground(&toolbar);

    dialog.set_child(Some(&toolbar));
    dialog.set_content_width(520);
    dialog.set_content_height(680);
    dialog.set_title(
        &w.get("pair.title", &[("device", &device)])
            .unwrap_or_default(),
    );
    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| {
            dialog.close();
        });
    }
    {
        let pairing = pairing.clone();
        dialog.connect_closed(move |_| pairing.stop());
    }
    ADDING.with(|a| *a.borrow_mut() = Some(dialog.downgrade()));
    dialog.present(Some(parent));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rule is asked before a code is made, each time one starts: the first, a new one after it
    /// runs out, and Try again.
    #[test]
    fn a_code_starts_only_where_a_claim_may_be_made() {
        let this = include_str!("pairing.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        let begin = &this[this.find("let begin: Rc<dyn Fn()> = {").unwrap()..];
        let at = |what: &str| begin.find(what).unwrap_or_else(|| panic!("{what}"));
        let asked =
            at("let Some(consent) = pairing::consent(replaced.is_some(), ticked_terms()) else {");
        assert!(asked < at("&Step::Starting") && asked < at("pairing::Payload::new("));
        assert_eq!(
            this.matches("pairing::wait(").count(),
            1,
            "one claim, behind it"
        );
    }

    /// The keyring's refusal is drawn alone: its line already says to show a new code and try
    /// again, so the note never says it twice, in any language at the pin.
    #[test]
    fn the_keyring_refusal_is_its_own_line_said_once() {
        for language in tafs_core::words::SHIPPED {
            let w =
                WordBook::load(&WordBook::default_root(), language).expect("the words at the pin");
            let device = w.line("device.linux").unwrap();
            let line = keyring_refused(&w);
            assert!(!line.is_empty(), "{language}");
            let note = failed_note(&keyring_step(&w), &w, &device).unwrap();
            assert_eq!(note, line, "{language}: the line as it is");
            let framed = w
                .get("pair.failed", &[("device", &device), ("why", "")])
                .unwrap();
            let frame = framed.trim();
            assert!(
                !frame.is_empty() && !note.contains(frame),
                "{language}: never inside pair.failed"
            );
            assert!(!note.contains(".."), "{language}: one period");
        }
    }

    /// A reason from KIFF or the app still goes inside `pair.failed`.
    #[test]
    fn a_reason_goes_inside_the_failed_line() {
        let w = WordBook::load(&WordBook::default_root(), "en").expect("the words at the pin");
        let note =
            failed_note(&Step::Failed("pairing_expired".into()), &w, "this computer").unwrap();
        assert!(note.contains("pairing_expired"), "{note}");
        assert_eq!(failed_note(&Step::Expired, &w, "this computer"), None);
    }
    /// KIFF answers 409 `already_paired` (or `key_registered`) when the claim's key is already
    /// one of the account's devices. That's said in words, alone, in every shipped language:
    /// never KIFF's code inside `pair.failed`. Any other 409 still says its reason.
    #[test]
    fn an_already_paired_key_is_said_in_words_never_as_kiffs_code() {
        for language in tafs_core::words::SHIPPED {
            let w =
                WordBook::load(&WordBook::default_root(), language).expect("the words at the pin");
            let device = w.line("device.linux").unwrap();
            let line = w
                .get("pair.refused_key_registered", &[("device", &device)])
                .unwrap();
            let framed = w
                .get("pair.failed", &[("device", &device), ("why", "")])
                .unwrap();
            for code in ["already_paired", "key_registered"] {
                let e = KiffError::Server {
                    status: 409,
                    message: code.into(),
                    words: None,
                };
                let note = failed_note(&claim_step(&e, &w), &w, &device).unwrap();
                assert_eq!(note, line, "{language}: {code} is its own line");
                assert!(!note.contains(code), "{language}: never the code");
                assert!(
                    !note.contains(framed.trim()),
                    "{language}: never inside pair.failed"
                );
            }
        }
        let w = WordBook::load(&WordBook::default_root(), "en").expect("the words at the pin");
        let other = KiffError::Server {
            status: 409,
            message: "nonce_used".into(),
            words: None,
        };
        let note = failed_note(&claim_step(&other, &w), &w, "this computer").unwrap();
        let line = w.line("error.changed").unwrap();
        assert!(note.contains(line.trim_end_matches('.')), "{note}");
        assert!(!note.contains("nonce_used"), "{note}");
    }
}
