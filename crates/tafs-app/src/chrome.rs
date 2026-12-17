//! Account › Chrome (`ChromeViews.swift`, kiff/tafs `docs/chrome.md`): the Chromes paired to the account, Unpair, and
//! Pair a Chrome. The list and Unpair go to planque signed by this computer's device key (its safe routes,
//! `planque::Safe`); no session token goes. Account's row shows only once the list reads: planque answers 404 while it
//! doesn't offer Chromes and 403 for someone who may only view, and then there's no row, as the iPad's while `chromes`
//! is nil. Pairing binds a phone's approval key the extension trusts afterwards, so it stays on the phone: Pair a Chrome
//! says this computer can't, with "Approve on your phone instead".
//!
//! Built to the "Your Chrome" contract (kiff/tafs `docs/chrome.md`, tafs#1744): unpairing a Chrome ends its
//! connections at planque (planque#364), so none is left pointing at a Chrome that's gone. Each Chrome's connections,
//! and naming them in Unpair's question (its rules 3 and 4), follow once planque's connection read names its Chrome
//! and tafs has the words.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};
use tafs_core::chrome::{self, Chrome, Listed};
use tafs_core::planque::Safe;
use tafs_core::session::KeptSession;
use tafs_core::words::WordBook;

use crate::widgets::{one_line, outline, panel, text};

/// Where the Chromes are read.
#[derive(Clone)]
pub enum ChromeSource {
    /// planque, signed by this computer's device key (its id in KIFF read first).
    Cloud {
        kept: KeptSession,
        languages: Vec<&'static str>,
    },
    /// A screenshot's answer (`--chromes`: planque's list). Nothing is sent.
    File(std::path::PathBuf),
    None,
}

/// The list, or why it couldn't be read; `Ok(Listed::Hidden)` when planque doesn't offer it to this person.
fn read(w: &WordBook, source: &ChromeSource) -> Result<Listed, String> {
    let why = |why: String| chrome::not_loaded(w, &why).unwrap_or(why);
    match source {
        ChromeSource::Cloud { kept, languages } => {
            let device = crate::coach::this_device(kept, languages)
                .ok_or_else(|| why(w.line("error.offline").unwrap_or_default()))?;
            let a = crate::kiff::planque_safe(kept, &device, languages, Safe::Chromes)
                .map_err(|e| why(e.words(w).unwrap_or_default()))?;
            chrome::listed(a.status, &a.body).ok_or_else(|| {
                why(tafs_core::signin::refusal(&a, Some(w))
                    .words(w)
                    .unwrap_or_default())
            })
        }
        ChromeSource::File(path) => {
            let v: serde_json::Value = std::fs::read(path)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .ok_or_else(|| why(String::new()))?;
            let body = serde_json::to_vec(&v["answer"]).unwrap_or_default();
            chrome::listed(200, &body).ok_or_else(|| why(String::new()))
        }
        ChromeSource::None => Ok(Listed::Hidden),
    }
}

/// A pictures off (`Safe::PicturesOff` for one Chrome, `Safe::PicturesOffAll` for every Chrome):
/// planque's answer body once it took it, or None.
fn pictures_off(source: &ChromeSource, route: Safe) -> Option<Vec<u8>> {
    let ChromeSource::Cloud { kept, languages } = source else {
        return None;
    };
    let device = crate::coach::this_device(kept, languages)?;
    match crate::kiff::planque_safe(kept, &device, languages, route) {
        Ok(a) if (200..300).contains(&a.status) => Some(a.body),
        _ => None,
    }
}

/// Reads the list again, once planque changed it.
fn reload() {
    let load = RELOAD.with(|r| r.borrow().as_ref().and_then(|w| w.upgrade()));
    if let Some(load) = load {
        load();
    }
}

/// Unpair (`removeChrome`): true once planque took it away.
fn unpair(source: &ChromeSource, id: &str) -> bool {
    let ChromeSource::Cloud { kept, languages } = source else {
        return false;
    };
    let Some(device) = crate::coach::this_device(kept, languages) else {
        return false;
    };
    crate::kiff::planque_safe(kept, &device, languages, Safe::Unpair(id))
        .is_ok_and(|a| (200..300).contains(&a.status))
}

/// planque's grants, read with this computer's device key, as the Chromes are. None when they
/// can't be read.
pub fn grants(source: &ChromeSource) -> Vec<tafs_core::connections::Grant> {
    grants_body(source)
        .and_then(|b| tafs_core::connections::Grant::read_all(&b))
        .unwrap_or_default()
}

/// A Slack bot connection's channels (`GET …/grants/{grant}/channels`), read with this
/// computer's device key, or why they couldn't be.
pub fn channels(
    w: &WordBook,
    source: &ChromeSource,
    grant: &str,
) -> Result<Vec<tafs_core::planque::Channel>, String> {
    let ChromeSource::Cloud { kept, languages } = source else {
        return Err(String::new());
    };
    let device = crate::coach::this_device(kept, languages)
        .ok_or_else(|| w.line("error.offline").unwrap_or_default())?;
    let a = crate::kiff::planque_safe(kept, &device, languages, Safe::Channels(grant))
        .map_err(|e| e.words(w).unwrap_or_default())?;
    if !(200..300).contains(&a.status) {
        return Err(tafs_core::signin::refusal(&a, Some(w))
            .words(w)
            .unwrap_or_default());
    }
    tafs_core::planque::channels(&a.body)
        .ok_or_else(|| tafs_core::signin::plain_words(w, a.status).unwrap_or_default())
}

/// planque's `GET …/grants` answer, signed by this computer's device key; none when it fails.
fn grants_body(source: &ChromeSource) -> Option<Vec<u8>> {
    let ChromeSource::Cloud { kept, languages } = source else {
        return None;
    };
    let device = crate::coach::this_device(kept, languages)?;
    match crate::kiff::planque_safe(kept, &device, languages, Safe::Grants) {
        Ok(a) if (200..300).contains(&a.status) => Some(a.body),
        _ => None,
    }
}

/// Each connected tool's title, by its name in KIFF, from planque's grants (`toolTitle`), read
/// with this computer's device key, as the Chromes are. None when it can't be read.
pub fn tool_titles(source: &ChromeSource) -> std::collections::HashMap<String, String> {
    grants_body(source)
        .map(|b| tafs_core::planque::tool_titles(&b))
        .unwrap_or_default()
}

/// Whether planque offers Chrome to this person: its list read (How tafs works' Chrome section,
/// the iPad's `model.chromes != nil`). A failed read is no.
pub fn offered(w: &WordBook, source: &ChromeSource) -> bool {
    matches!(read(w, source), Ok(Listed::Chromes(..)))
}

/// Connect apps' "Pair a Chrome", as Account's Chrome row: hidden until planque lists Chromes for
/// this person.
pub fn show_when_offered(w: Rc<WordBook>, source: ChromeSource, widget: &gtk::Widget) {
    widget.set_visible(false);
    let widget = widget.downgrade();
    glib::spawn_future_local(async move {
        let words = (*w).clone();
        let read = gio::spawn_blocking(move || read(&words, &source)).await;
        if let (Ok(Ok(Listed::Chromes(..))), Some(widget)) = (read, widget.upgrade()) {
            widget.set_visible(true);
        }
    });
}

/// Account's Chrome row: hidden until planque lists Chromes for this person.
pub fn show_row_when_offered(w: Rc<WordBook>, source: ChromeSource, row: &gtk::ListBoxRow) {
    row.set_visible(false);
    let row = row.downgrade();
    glib::spawn_future_local(async move {
        let words = (*w).clone();
        let read = gio::spawn_blocking(move || read(&words, &source)).await;
        if let (Ok(Ok(Listed::Chromes(..))), Some(row)) = (read, row.upgrade()) {
            row.set_visible(true);
        }
    });
}

/// `ChromesView`: the Chromes, each with Unpair behind its question; Pair a Chrome; the footers.
pub fn page(
    w: Rc<WordBook>,
    source: ChromeSource,
    capabilities: Option<Vec<String>>,
) -> gtk::Widget {
    let Ok(lines) = chrome::lines(&w) else {
        return gtk::Box::new(gtk::Orientation::Vertical, 0).upcast();
    };
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(16);
    column.set_margin_bottom(16);
    let title = text(&lines.title, 34, 700, &["tafs-ink"]);
    title.set_width_chars(12);
    column.append(&title);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
    column.append(&list);
    column.append(&text(&lines.footer, 12, 400, &["tafs-dim"]));
    // Pair a Chrome: the phone's. This computer says it can't, and offers the phone instead.
    let pair = outline(&lines.pair);
    pair.set_widget_name("chrome.pair");
    pair.set_margin_top(12);
    column.append(&pair);
    let refused = gtk::Box::new(gtk::Orientation::Vertical, 8);
    refused.set_visible(false);
    column.append(&refused);
    {
        let (w, refused) = (w.clone(), refused.clone());
        let pair_on_phone = lines.pair_on_phone.clone();
        pair.connect_clicked(move |_| {
            while let Some(c) = refused.first_child() {
                refused.remove(&c);
            }
            // Where to pair it: tafs on the phone. A language without those words says this computer can't, as before.
            if let Some(said) = &pair_on_phone {
                refused.append(&text(said, 13, 400, &["tafs-amber"]));
                refused.set_visible(true);
                return;
            }
            if let Ok(n) =
                tafs_core::approval::not_ready(&w, tafs_core::approval::THIS_COMPUTER, None)
            {
                refused.append(&crate::approval::not_ready(&n));
            }
            if let Ok(label) = tafs_core::security_key::words::on_phone(&w) {
                let b = outline(&label);
                b.set_hexpand(false);
                b.set_halign(gtk::Align::Start);
                b.set_widget_name("approval.on-phone");
                let r = refused.clone();
                b.connect_clicked(move |_| r.set_visible(false));
                refused.append(&b);
            }
            refused.set_visible(true);
        });
    }
    column.append(&text(&lines.profile_note, 12, 400, &["tafs-dim"]));

    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&crate::widgets::page_column(
        &column,
        crate::widgets::PageColumn::Reading,
    )));
    crate::widgets::ground(&scroller);

    let capabilities = Rc::new(capabilities);
    let load: Rc<dyn Fn()> = {
        let (w, source, list) = (w.clone(), source.clone(), list.clone());
        Rc::new(move || {
            let (w, source, list) = (w.clone(), source.clone(), list.clone());
            let capabilities = capabilities.clone();
            glib::spawn_future_local(async move {
                let (words, s2) = ((*w).clone(), source.clone());
                let read = gio::spawn_blocking(move || read(&words, &s2))
                    .await
                    .unwrap_or_else(|_| Err(String::new()));
                while let Some(c) = list.first_child() {
                    list.remove(&c);
                }
                match read {
                    Err(why) => list.append(&text(&why, 14, 400, &["tafs-no"])),
                    Ok(Listed::Hidden) => {}
                    Ok(Listed::Chromes(chromes, off)) => {
                        let pictures = chrome::picture_lines(&w).ok().flatten();
                        let section = chrome::draws_section(&chromes, pictures.as_ref());
                        let p = panel(false);
                        if chromes.is_empty() {
                            p.append(&text(
                                &chrome::lines(&w).map(|l| l.none).unwrap_or_default(),
                                15,
                                400,
                                &["tafs-dim"],
                            ));
                        }
                        let mut first: Option<gtk::Button> = None;
                        for c in chromes {
                            let switch = section.then(|| chrome::switch(&c, off)).flatten();
                            let row = chrome_row(
                                w.clone(),
                                source.clone(),
                                c,
                                &list,
                                switch.zip(pictures.clone()),
                                off,
                            );
                            if first.is_none() {
                                first = row.last_child().and_downcast::<gtk::Button>();
                            }
                            p.append(&row);
                        }
                        list.append(&p);
                        if let (true, Some(l)) = (section, &pictures) {
                            list.append(&pictures_section(
                                &w,
                                &source,
                                l,
                                off,
                                chrome::offers_off_all((*capabilities).as_deref(), off),
                            ));
                        }
                        // `--page chrome-unpair`: the first Chrome's Unpair question, for its screenshot.
                        if OPEN_UNPAIR.with(|o| o.replace(false)) {
                            if let Some(b) = first {
                                glib::idle_add_local_once(move || b.emit_clicked());
                            }
                        }
                    }
                }
            });
        })
    };
    RELOAD.with(|r| *r.borrow_mut() = Some(Rc::downgrade(&load)));
    load();
    // The page keeps its loader alive.
    keep_alive(&scroller, load);
    scroller.upcast()
}

thread_local! {
    /// `--page chrome-unpair`: the first Chrome's Unpair question opens once the list is drawn.
    pub static OPEN_UNPAIR: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The open page's loader, read again once a Chrome is unpaired.
    static RELOAD: std::cell::RefCell<Option<std::rc::Weak<dyn Fn()>>> =
        const { std::cell::RefCell::new(None) };
}

/// Ties the loader's life to the page's.
fn keep_alive(page: &gtk::ScrolledWindow, load: Rc<dyn Fn()>) {
    page.connect_destroy(move |_| {
        let _ = &load;
    });
}

/// The account's "Pictures of pages" lines under the list: off for every Chrome, when an Admin
/// turned it off; for an Admin, "Turn off for every Chrome" behind its question; and, while planque
/// still deletes kept pictures, that it's deleting them.
fn pictures_section(
    w: &Rc<WordBook>,
    source: &ChromeSource,
    l: &chrome::PictureLines,
    off: bool,
    offers_off_all: bool,
) -> gtk::Box {
    let s = gtk::Box::new(gtk::Orientation::Vertical, 6);
    s.set_widget_name("chrome.pictures");
    s.set_margin_top(12);
    if off {
        if let Ok(said) = w.line("chrome.pictures_off") {
            s.append(&text(&said, 14, 600, &["tafs-ink"]));
        }
    }
    let deleting = text(&l.deleting, 13, 400, &["tafs-amber"]);
    deleting.set_widget_name("chrome.pictures.deleting");
    deleting.set_visible(false);
    if offers_off_all {
        let b = outline(&l.off_all);
        b.set_hexpand(false);
        b.set_halign(gtk::Align::Start);
        b.set_widget_name("chrome.pictures.off-all");
        let (w, source, l2, deleting2) = (w.clone(), source.clone(), l.clone(), deleting.clone());
        b.connect_clicked(move |b| {
            let ask = adw::AlertDialog::new(Some(&l2.off_all), Some(&l2.off_all_note));
            ask.add_response("cancel", &w.line("common.cancel").unwrap_or_default());
            ask.add_response("off", &l2.off_all);
            ask.set_response_appearance("off", adw::ResponseAppearance::Destructive);
            ask.set_default_response(Some("cancel"));
            ask.set_close_response("cancel");
            let (source, deleting) = (source.clone(), deleting2.clone());
            ask.connect_response(None, move |_, answer| {
                if answer != "off" {
                    return;
                }
                let (source, deleting) = (source.clone(), deleting.clone());
                glib::spawn_future_local(async move {
                    let body =
                        gio::spawn_blocking(move || pictures_off(&source, Safe::PicturesOffAll))
                            .await
                            .ok()
                            .flatten();
                    // Some left for planque's sweep: say they're being deleted, never that they're gone.
                    if body.as_deref().is_some_and(chrome::deleting) {
                        deleting.set_visible(true);
                    } else {
                        reload();
                    }
                });
            });
            ask.present(Some(b));
        });
        s.append(&b);
        s.append(&text(&l.off_all_note, 12, 400, &["tafs-dim"]));
    }
    s.append(&deleting);
    s
}

/// One Chrome: its name, "{browser} on {system}" when planque knows both, its pictures switch when
/// the signed-in person paired it, and Unpair in red behind its question.
fn chrome_row(
    w: Rc<WordBook>,
    source: ChromeSource,
    c: Chrome,
    over: &gtk::Box,
    pictures: Option<(chrome::Switch, chrome::PictureLines)>,
    all_off: bool,
) -> gtk::Box {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    r.set_margin_top(6);
    r.set_margin_bottom(6);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_hexpand(true);
    v.append(&one_line(&c.name, 15, 600, &["tafs-ink"]));
    if let Ok(Some(on)) = chrome::browser_on(&w, &c) {
        v.append(&one_line(&on, 13, 400, &["tafs-dim"]));
    }
    // What it's used for ("Your Chrome" 4): the sites of the connections planque lists on it.
    if let Ok(Some(used)) = chrome::used_for(&w, &c) {
        v.append(&crate::widgets::text(&used, 13, 400, &["tafs-soft"]));
    }
    // Its pictures switch, the pairer's alone (`yours`, planque's): shown off and greyed once off,
    // since turning it on is signed from the phone.
    if let Some((sw, l)) = pictures {
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        line.append(&one_line(&l.this_chrome, 13, 600, &["tafs-ink"]));
        let toggle = gtk::Switch::new();
        toggle.set_active(sw.on);
        toggle.set_sensitive(sw.may_turn_off);
        toggle.set_valign(gtk::Align::Center);
        toggle.set_widget_name(&format!("chrome.pictures.{}", c.id));
        {
            let (source, id) = (source.clone(), c.id.clone());
            toggle.connect_state_set(move |t, on| {
                if on {
                    // Never on from here: the switch only goes off.
                    return glib::Propagation::Stop;
                }
                t.set_sensitive(false);
                let (source, id) = (source.clone(), id.clone());
                glib::spawn_future_local(async move {
                    let _ =
                        gio::spawn_blocking(move || pictures_off(&source, Safe::PicturesOff(&id)))
                            .await;
                    reload();
                });
                glib::Propagation::Proceed
            });
        }
        line.append(&toggle);
        v.append(&line);
        v.append(&text(&l.this_chrome_note, 12, 400, &["tafs-dim"]));
        if let Some(why) = chrome::greyed_reason(&sw, all_off, &l) {
            v.append(&text(why, 12, 400, &["tafs-dim"]));
        }
    }
    r.append(&v);
    let remove = gtk::Button::with_label(&w.line("chrome.remove").unwrap_or_default());
    remove.add_css_class("tafs-link");
    remove.add_css_class("tafs-no");
    remove.set_valign(gtk::Align::Center);
    remove.set_widget_name(&format!("chrome.remove.{}", c.id));
    {
        let over = over.clone();
        remove.connect_clicked(move |_| {
            let l = |k: &str| w.line(k).unwrap_or_default();
            // What unpairing ends ("Your Chrome" 3): the connections that use it.
            let ends = chrome::unpair_ends(&w, &c).ok().flatten();
            let ask = adw::AlertDialog::new(
                Some(&chrome::remove_question(&w, &c).unwrap_or_default()),
                ends.as_deref(),
            );
            ask.add_response("cancel", &l("common.cancel"));
            ask.add_response("remove", &l("chrome.remove"));
            ask.set_response_appearance("remove", adw::ResponseAppearance::Destructive);
            ask.set_default_response(Some("cancel"));
            ask.set_close_response("cancel");
            let (source, id) = (source.clone(), c.id.clone());
            ask.connect_response(None, move |_, answer| {
                if answer != "remove" {
                    return;
                }
                let (source, id) = (source.clone(), id.clone());
                glib::spawn_future_local(async move {
                    let _ = gio::spawn_blocking(move || unpair(&source, &id)).await;
                    // Read again either way: the list says what planque keeps now.
                    reload();
                });
            });
            ask.present(Some(&over));
        });
    }
    r.append(&remove);
    r
}
