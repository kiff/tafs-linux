//! Download my data (`design/download-my-data-mockup`), in Export my chats' place once tafs cloud
//! offers it: the row starts one .zip with everything tafs, KIFF and planque keep about the
//! person; Preparing while tafs cloud builds it, read again every 5 s while it shows; Ready with
//! its size and Save; or that it couldn't be prepared, to start again. The lines are
//! `tafs-core/src/data_export.rs`.
//!
//! The tap signs planque's part for tafs cloud to read: the person's own, and the account's only
//! for whoever KIFF lets export it, and KIFF's for that admin. A view-only session signs KIFF's
//! part and none of planque's. This computer never reads planque's export itself. Save asks where
//! first, then reads a fresh link and streams the file there; one that doesn't finish, or whose
//! session ends, is removed.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use adw::prelude::*;
use gtk::{gio, glib};
use tafs_core::data_export::{self as de, Read, State, Status};
use tafs_core::session::KeptSession;
use tafs_core::signin::KiffError;
use tafs_core::words::WordBook;

use crate::kiff_account::ExportSource;
use crate::widgets::{one_line, text};

/// Where Download my data reads and signs: a kept session, with its key to sign KIFF's part and,
/// unless it's view-only, planque's; or, for a screenshot, the state it shows, with nothing sent.
#[derive(Clone)]
pub struct Source {
    /// The session that signs; none for a screenshot.
    pub signer: Option<KeptSession>,
    /// A view-only session: it signs KIFF's part, which approves nothing and which KIFF asks a
    /// view-only desktop for, but none of planque's, as the phones'.
    pub view_only: bool,
    /// KIFF lets this person export the account (`account.export`).
    pub exports_account: bool,
    /// `--data-export`: the state a screenshot shows; its taps send nothing.
    pub canned: Option<State>,
}

/// Bumped when the session ends: an answer for the last one is dropped, and a save on its way
/// stops and is removed.
static SESSION: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// tafs cloud offers the download to this session: Delete account's sheet says to download
    /// first, else to export the chats first.
    static OFFERED: Cell<bool> = const { Cell::new(false) };
}

/// Signed out: nothing read for the last session stays, and its save stops.
pub fn forget() {
    SESSION.fetch_add(1, Ordering::SeqCst);
    OFFERED.with(|o| o.set(false));
}

/// tafs cloud offers Download my data to this session.
pub fn offered() -> bool {
    OFFERED.with(Cell::get)
}

fn session() -> u64 {
    SESSION.load(Ordering::SeqCst)
}

fn why(w: &WordBook, e: &KiffError) -> String {
    e.words(w).unwrap_or_default()
}

/// A read tafs cloud refused (a 401, or a 403): the session is gone or isn't let in, so reading
/// again with it says nothing new. A read that only failed (no connection, a 5xx, an answer that
/// couldn't be read) is read again, as the phones' and the Mac's rows do.
fn refused(e: &KiffError) -> bool {
    matches!(
        e,
        KiffError::Unauthorized
            | KiffError::Server {
                status: 401 | 403,
                ..
            }
    )
}

/// What a read of the row's state hands the row. A read that only failed (no connection, a 5xx,
/// an answer that couldn't be read) hands it nothing: one missed read in a 5 s poll is noise, and
/// words under "Preparing…" would read as the download failing. The poll goes on, and Save's own
/// fresh read still says why. A refusal is said, and stops the poll (`keeps_reading`).
fn polled(read: Read, refused: bool) -> Option<Read> {
    match read {
        Read::Why(_) if !refused => None,
        read => Some(read),
    }
}

/// Whether the row reads again in 5 s: only while it's preparing, and never after a refusal,
/// which stays said under the row until a read goes through (the screen opened again).
fn keeps_reading(status: Option<Status>, refused: bool) -> bool {
    status == Some(Status::Preparing) && !refused
}

/// Where it stands (`GET /v1/me/data-export`), for the session `session` only: none once it has
/// ended, and nothing sent. With it, whether tafs cloud refused the read (`refused`).
fn read_now(
    w: &WordBook,
    token: &str,
    languages: &[&'static str],
    session: u64,
) -> Option<(Read, bool)> {
    if self::session() != session {
        return None;
    }
    Some(match crate::kiff::cloud(token, languages, de::PATH) {
        Ok(a) => (de::read(w, &a), false),
        Err(e) => (Read::Why(why(w, &e)), refused(&e)),
    })
}

/// What Save says when the fresh read after the pick isn't a ready download with its link. A
/// download no longer kept (none: its 24 hours are over, or it was removed) says so, as the
/// phones and the Mac do (`export.download_gone`): it was made, so it's never "couldn't be
/// prepared" or nothing at all. A preparing or failed one says nothing more: the row it takes
/// already shows it. A read that failed says why; anything else is on our side.
fn save_refused(w: &WordBook, read: &Read) -> Option<String> {
    match read {
        Read::State(State {
            status: Status::None,
            ..
        }) => Some(w.line("export.download_gone").unwrap_or_default()),
        Read::State(_) => None,
        Read::Why(why) => Some(why.clone()),
        Read::Off => Some(w.line("error.ours").unwrap_or_default()),
    }
}

/// planque's part, signed by this computer at the tap: the person's own, and the account's for
/// whoever may export it; and KIFF's `kiff_signature` for that admin. None for a session with no
/// key. planque's none, too, for a view-only session and for one KIFF doesn't name this computer
/// for: tafs cloud then leaves those parts out, and README.txt says so. KIFF's still goes for a
/// view-only admin: it approves nothing, and KIFF refuses a view-only desktop's export unsigned.
fn signatures(source: &Source, languages: &[&'static str]) -> Proofs {
    let Some(kept) = &source.signer else {
        return (None, None, None);
    };
    let (Some(tenant), Some(key)) = (kept.tenant.as_deref().filter(|t| !t.is_empty()), kept.key())
    else {
        return (None, None, None);
    };
    // A view-only session reads no device, so it signs none of planque's proofs.
    let device = if source.view_only {
        None
    } else {
        crate::coach::this_device(kept, languages)
    };
    // KIFF's whole-account part, for an admin only. It names no device, so it goes even when KIFF
    // doesn't name this computer (tafs cloud then says KIFF didn't give it), and it's signed after
    // the device read, so its time is fresh when it goes, as Android's.
    let kiff = de::kiff_signature(
        &key,
        tenant,
        source.exports_account,
        &tafs_core::planque::signing_time(),
    );
    let Some(device) = device else {
        return (None, None, kiff);
    };
    let sign = |route| {
        tafs_core::planque::safe_proof(&key, &device, tenant, tafs_core::planque::PLANQUE, route)
    };
    let mine = sign(tafs_core::planque::Safe::ExportMine);
    let account = source
        .exports_account
        .then(|| sign(tafs_core::planque::Safe::ExportAccount));
    (Some(mine), account, kiff)
}

/// The tap's signatures: planque's own and account part, and KIFF's `kiff_signature`.
type Proofs = (Option<String>, Option<String>, Option<String>);

/// The tap (`POST /v1/me/data-export`), with planque's signatures, for the session `session`
/// only. None once it has ended.
fn start_now(
    w: &WordBook,
    token: &str,
    languages: &[&'static str],
    source: &Source,
    session: u64,
) -> Option<Read> {
    let current = move || self::session() == session;
    start_with(w, token, languages, &current, || {
        signatures(source, languages)
    })
}

/// The tap, its session checked by `current` before anything is signed and again before the
/// POST, so a session that ends in between sends neither the last account's token nor its proofs.
fn start_with(
    w: &WordBook,
    token: &str,
    languages: &[&'static str],
    current: &dyn Fn() -> bool,
    sign: impl FnOnce() -> Proofs,
) -> Option<Read> {
    if !current() {
        return None;
    }
    let (mine, account, kiff) = sign();
    if !current() {
        return None;
    }
    let body = de::body(mine.as_deref(), account.as_deref(), kiff.as_deref());
    Some(
        match crate::kiff::cloud_send(token, languages, "POST", de::PATH, Some(&body)) {
            Ok(a) => de::read(w, &a),
            Err(e) => Read::Why(why(w, &e)),
        },
    )
}

/// The .zip streamed into `path` (0600), stopping when the session ends. It's written to
/// `<path>.part` and moved onto `path` only once it's whole, as the phones and the Mac do: a save
/// that didn't finish removes its `.part` and leaves whatever was at `path` as it was (a file the
/// person picked to replace stays theirs until the new one is whole).
/// How a Save that had its link didn't finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveFailure {
    /// The download stopped: the link ran out, the network went, a session that ended.
    Stopped,
    /// This computer couldn't write the file: a full disk, or a place it may not write.
    NotWritten,
}

/// What Save says when it had its link and didn't finish, in the shared lines the phones and the
/// Mac say: a download that stopped asks to check the connection, and a file this computer
/// couldn't write asks for space or another place. Never `error.ours`: the server answered.
fn save_failed(w: &WordBook, how: SaveFailure) -> String {
    match how {
        SaveFailure::Stopped => w.line("export.download_stopped").unwrap_or_default(),
        SaveFailure::NotWritten => {
            let device = w.line("device.linux").unwrap_or_default();
            w.get("export.download_not_saved", &[("device", &device)])
                .unwrap_or_default()
        }
    }
}

fn save_now(link: &str, path: &std::path::Path, session: u64) -> Result<(), SaveFailure> {
    let part = part_of(path);
    let mut file = open_part(&part).map_err(|_| SaveFailure::NotWritten)?;
    let saved = {
        let mut to = std::io::BufWriter::new(&mut file);
        let keep_going = move || SESSION.load(Ordering::SeqCst) == session;
        crate::kiff::download_to(link, &mut to, &keep_going).and_then(|()| {
            to.into_inner()
                .map(drop)
                .map_err(|_| SaveFailure::NotWritten)
        })
    }
    .and_then(|()| file.sync_all().map_err(|_| SaveFailure::NotWritten));
    drop(file);
    finish(&part, path, saved, session, SESSION.load(Ordering::SeqCst))
}

/// What a save does once its download has ended: a whole download, for the session that is still
/// [now], replaces the picked file; anything else removes the `.part` and keeps nothing. A session
/// that ended as the last bytes came keeps nothing either: its export never reaches the disk.
fn finish(
    part: &std::path::Path,
    path: &std::path::Path,
    saved: Result<(), SaveFailure>,
    session: u64,
    now: u64,
) -> Result<(), SaveFailure> {
    let saved = saved.and_then(|()| {
        if now != session {
            Err(SaveFailure::Stopped)
        } else {
            std::fs::rename(part, path).map_err(|_| SaveFailure::NotWritten)
        }
    });
    if saved.is_err() {
        let _ = std::fs::remove_file(part);
    }
    saved
}

/// The `.part` opened new, 0600: anything already at that name (a part left by a crash, a file
/// or a link another program put there) is removed first, and the open never reuses or follows
/// one, so the person's data is never written with another file's mode or through a link.
fn open_part(part: &std::path::Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    match std::fs::remove_file(part) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(part)
}

/// Where a save is written until it's whole: the picked file's name with `.part` added, beside it.
fn part_of(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_default();
    name.push(".part");
    path.with_file_name(name)
}

struct Row {
    w: Rc<WordBook>,
    token: String,
    languages: Vec<&'static str>,
    source: Source,
    session: u64,
    /// Export my chats, shown until tafs cloud offers the download.
    chats: gtk::Widget,
    /// Download my data's section and its footers, drawn again as it moves.
    data: gtk::Box,
    state: RefCell<Option<State>>,
    why: RefCell<Option<String>>,
    busy: Cell<bool>,
    polling: Cell<bool>,
    /// The last read was refused: said under the row, and not read again (`keeps_reading`).
    refused: Cell<bool>,
}

/// A Save under way: when it ends, by any way out (the dialog cancelled, a read that wasn't a
/// link, the download done or failed, the session ended), Save is offered again.
struct SaveDone(Rc<Row>);

impl Drop for SaveDone {
    fn drop(&mut self) {
        self.0.busy.set(false);
        if self.0.current() {
            self.0.draw();
        }
    }
}

impl Row {
    fn current(&self) -> bool {
        session() == self.session
    }

    /// What a read or the tap said: off keeps Export my chats; a state is drawn, and read again
    /// while it's preparing; why it didn't go is said under the row. Until tafs cloud has said
    /// where the download stands, a read that didn't go keeps Export my chats too, and Delete
    /// account keeps its line.
    fn took(self: &Rc<Self>, read: Read) {
        if matches!(read, Read::Why(_)) && self.state.borrow().is_none() {
            return;
        }
        match read {
            Read::Off => {
                OFFERED.with(|o| o.set(false));
                self.data.set_visible(false);
                self.chats.set_visible(true);
                return;
            }
            Read::State(s) => {
                *self.state.borrow_mut() = Some(s);
                *self.why.borrow_mut() = None;
                self.refused.set(false);
            }
            Read::Why(why) => *self.why.borrow_mut() = Some(why),
        }
        OFFERED.with(|o| o.set(true));
        self.draw();
        self.poll();
    }

    fn status(&self) -> Option<Status> {
        self.state.borrow().as_ref().map(|s| s.status)
    }

    fn read(self: &Rc<Self>) {
        if self.source.canned.is_some() {
            return;
        }
        let me = self.clone();
        let (w, token, languages) = (
            (*self.w).clone(),
            self.token.clone(),
            self.languages.clone(),
        );
        let session = self.session;
        glib::spawn_future_local(async move {
            let read = gio::spawn_blocking(move || read_now(&w, &token, &languages, session))
                .await
                .ok()
                .flatten();
            if let Some((read, refused)) = read.filter(|_| me.current()) {
                me.refused.set(refused);
                if let Some(read) = polled(read, refused) {
                    me.took(read);
                }
            }
        });
    }

    /// Read every 5 s while it's preparing, while the row is on screen, until a read is refused.
    fn poll(self: &Rc<Self>) {
        if self.polling.get() || !keeps_reading(self.status(), self.refused.get()) {
            return;
        }
        self.polling.set(true);
        let me = Rc::downgrade(self);
        glib::timeout_add_seconds_local(de::POLL_SECONDS, move || {
            let Some(me) = me.upgrade() else {
                return glib::ControlFlow::Break;
            };
            if !me.current()
                || me.data.root().is_none()
                || !keeps_reading(me.status(), me.refused.get())
            {
                me.polling.set(false);
                return glib::ControlFlow::Break;
            }
            me.read();
            glib::ControlFlow::Continue
        });
    }

    /// The tap: one download at a time; while one is preparing, it shows that one.
    fn start(self: &Rc<Self>) {
        if self.source.canned.is_some()
            || self.busy.get()
            || self.status() == Some(Status::Preparing)
        {
            return;
        }
        self.busy.set(true);
        *self.why.borrow_mut() = None;
        self.draw();
        let me = self.clone();
        let (w, token, languages, source) = (
            (*self.w).clone(),
            self.token.clone(),
            self.languages.clone(),
            self.source.clone(),
        );
        let session = self.session;
        glib::spawn_future_local(async move {
            let read =
                gio::spawn_blocking(move || start_now(&w, &token, &languages, &source, session))
                    .await
                    .ok()
                    .flatten();
            me.busy.set(false);
            if !me.current() {
                return;
            }
            match read {
                Some(read) => me.took(read),
                None => me.draw(),
            }
        });
    }

    /// Save: where the person picks first, then a fresh minute's link, then the .zip streamed
    /// there, never anywhere else first.
    fn save(self: &Rc<Self>, from: gtk::Widget) {
        if self.source.canned.is_some() || self.busy.get() {
            return;
        }
        // Busy from the tap, as the phones and the Mac: a second Save while the dialog is up or
        // the link is read does nothing, and Save shows its spinner. Every way out clears it.
        self.busy.set(true);
        let done = SaveDone(self.clone());
        // The window before the redraw: drawing takes the tapped Save out of the window, and a
        // file dialog with no window is no longer held over it.
        let window = from.root().and_then(|r| r.downcast::<gtk::Window>().ok());
        self.draw();
        let me = self.clone();
        glib::spawn_future_local(async move {
            let _done = done;
            let w = me.w.clone();
            let name = me
                .state
                .borrow()
                .as_ref()
                .map(de::file_name)
                .unwrap_or_else(|| "tafs-data.zip".into());
            let dialog = gtk::FileDialog::new();
            dialog.set_title(&w.line("export.download_row").unwrap_or_default());
            dialog.set_initial_name(Some(&name));
            let Some(path) = dialog
                .save_future(window.as_ref())
                .await
                .ok()
                .and_then(|f| f.path())
            else {
                return;
            };
            if !me.current() {
                return;
            }
            // The link lasts a minute: read now, after the pick.
            let (words, token, languages) = ((*w).clone(), me.token.clone(), me.languages.clone());
            let session = me.session;
            let read = gio::spawn_blocking(move || read_now(&words, &token, &languages, session))
                .await
                .ok()
                .flatten();
            let Some((read, _)) = read.filter(|_| me.current()) else {
                return;
            };
            let link = match read {
                Read::State(State {
                    status: Status::Ready,
                    url: Some(ref link),
                    ..
                }) => link.clone(),
                other => {
                    let said = save_refused(&w, &other);
                    if matches!(other, Read::State(_)) {
                        me.took(other);
                    }
                    if let Some(said) = said {
                        *me.why.borrow_mut() = Some(said);
                        me.draw();
                    }
                    return;
                }
            };
            *me.why.borrow_mut() = None;
            me.draw();
            let session = me.session;
            let saved = gio::spawn_blocking(move || save_now(&link, &path, session))
                .await
                .unwrap_or(Err(SaveFailure::Stopped));
            if !me.current() {
                return;
            }
            if let Err(how) = saved {
                *me.why.borrow_mut() = Some(save_failed(&w, how));
            }
        });
    }

    /// The design's row: Download my data (Try again once it failed); then Preparing, with "You
    /// can leave this screen"; Ready with its size, Save, and how long it's kept; or that it
    /// couldn't be prepared; and why a read or a save didn't go.
    fn draw(self: &Rc<Self>) {
        let w = &self.w;
        let l = |k: &str| w.line(k).unwrap_or_default();
        while let Some(child) = self.data.first_child() {
            self.data.remove(&child);
        }
        self.chats.set_visible(false);
        self.data.set_visible(true);
        let state = self.state.borrow().clone();
        let status = state.as_ref().map(|s| s.status);
        let g = crate::kiff_account::group();
        let row = crate::kiff_account::row_button(
            &l(if status == Some(Status::Failed) {
                "common.try_again"
            } else {
                "export.download_row"
            }),
            "tafs-amber",
        );
        row.set_widget_name("download-my-data");
        row.set_sensitive(!self.busy.get() && status != Some(Status::Preparing));
        {
            let me = Rc::downgrade(self);
            row.connect_clicked(move |_| {
                if let Some(me) = me.upgrade() {
                    me.start();
                }
            });
        }
        g.append(&row);
        let line = de::line(w, state.as_ref()).ok().flatten();
        let under = |words: &str, class: &str| {
            let t = text(words, 13, 400, &[class]);
            t.set_margin_bottom(10);
            t
        };
        match status {
            Some(Status::Preparing) => {
                let r = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                r.set_margin_bottom(10);
                let spinner = gtk::Spinner::new();
                spinner.start();
                r.append(&spinner);
                r.append(&one_line(&line.unwrap_or_default(), 15, 400, &["tafs-dim"]));
                g.append(&r);
            }
            Some(Status::Ready) => {
                let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                r.set_margin_bottom(8);
                let done = one_line(
                    &format!("✓ {}", line.unwrap_or_default()),
                    15,
                    400,
                    &["tafs-ok"],
                );
                done.set_valign(gtk::Align::Center);
                r.append(&done);
                if self.busy.get() {
                    let spinner = gtk::Spinner::new();
                    spinner.start();
                    r.append(&spinner);
                } else {
                    // Save only: the .zip goes where the person picks, and nowhere before.
                    let save = gtk::Button::with_label(&l("common.save"));
                    save.set_widget_name("download-my-data-save");
                    let me = Rc::downgrade(self);
                    save.connect_clicked(move |b| {
                        if let Some(me) = me.upgrade() {
                            me.save(b.clone().upcast());
                        }
                    });
                    r.append(&save);
                }
                g.append(&r);
                // How long it's kept, and that a new one replaces it: only once it's ready.
                if let Some(kept) = de::kept_line(w, state.as_ref()).ok().flatten() {
                    g.append(&under(&kept, "tafs-soft"));
                }
            }
            Some(Status::Failed) => {
                if let Some(line) = line {
                    g.append(&under(&line, "tafs-no"));
                }
            }
            _ => {}
        }
        if let Some(why) = self.why.borrow().as_deref().filter(|w| !w.is_empty()) {
            let t = under(why, "tafs-no");
            t.set_widget_name("download-my-data-failed");
            g.append(&t);
        }
        self.data.append(&g);
        self.data
            .append(&crate::kiff_account::footer(&l("export.download_about")));
        if status == Some(Status::Preparing) {
            self.data
                .append(&crate::kiff_account::footer(&l("export.download_leave")));
        }
    }
}

/// Export my chats (`chats`, with its footer) until tafs cloud says where the person's download
/// stands; then Download my data in its place. A 404 keeps Export my chats.
pub fn section(w: &Rc<WordBook>, export: Option<Rc<ExportSource>>, chats: gtk::Widget) -> gtk::Box {
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 8);
    outer.append(&chats);
    let Some(export) = export else {
        return outer;
    };
    let Some(source) = export.data.clone() else {
        return outer;
    };
    let data = gtk::Box::new(gtk::Orientation::Vertical, 8);
    data.set_visible(false);
    outer.append(&data);
    let row = Rc::new(Row {
        w: w.clone(),
        token: export.token.clone(),
        languages: export.languages.clone(),
        session: session(),
        chats,
        data,
        state: RefCell::new(None),
        why: RefCell::new(None),
        busy: Cell::new(false),
        polling: Cell::new(false),
        refused: Cell::new(false),
        source,
    });
    match row.source.canned.clone() {
        Some(state) => row.took(Read::State(state)),
        None => row.read(),
    }
    // The row lives as long as its widgets.
    outer.connect_destroy(move |_| {
        let _ = &row;
    });
    outer
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read tafs cloud refuses while the download is preparing (the session signed out on
    /// another device, or expired) is said under the row in the signed-out line, and the row stops
    /// reading with that session. A read that only failed is read again in 5 s, as before.
    #[test]
    fn a_read_refused_while_preparing_is_said_and_stops_the_poll() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let server = |status| KiffError::Server {
            status,
            message: String::new(),
            words: None,
        };
        assert!(refused(&KiffError::Unauthorized));
        assert!(refused(&server(401)));
        assert!(refused(&server(403)));
        for failed in [
            KiffError::Offline,
            KiffError::Unreadable,
            server(500),
            server(503),
        ] {
            assert!(!refused(&failed), "{failed:?} only failed: read it again");
        }
        assert_eq!(
            why(&w, &KiffError::Unauthorized),
            w.line("error.signed_out").unwrap()
        );
        assert!(keeps_reading(Some(Status::Preparing), false));
        assert!(!keeps_reading(Some(Status::Preparing), true));
        for other in [Status::None, Status::Ready, Status::Failed] {
            assert!(!keeps_reading(Some(other), false));
        }
        assert!(!keeps_reading(None, false));

        // The row: a read's refusal is kept beside it, the poll asks `keeps_reading` before it
        // starts and before each read, and a read that goes through clears the refusal.
        let this = include_str!("data_export.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        assert!(this.contains("Err(e) => (Read::Why(why(w, &e)), refused(&e)),"));
        assert!(this.contains(
            "me.refused.set(refused);\n                if let Some(read) = polled(read, refused) {\n                    me.took(read);"
        ));
        let poll = &this[this.find("fn poll(").unwrap()..];
        let poll = &poll[..poll.find("\n    }\n").unwrap()];
        assert_eq!(poll.matches("keeps_reading(").count(), 2);
        assert!(!poll.contains("Some(Status::Preparing)"));
        let took = &this[this.find("fn took(").unwrap()..];
        let took = &took[..took.find("\n    }\n").unwrap()];
        assert!(took
            .contains("*self.why.borrow_mut() = None;\n                self.refused.set(false);"));
    }

    /// A read that only failed while the row shows "Preparing…" says nothing under it, as on the
    /// phones and the Mac: the row keeps its state and the poll reads again. A refusal is still said,
    /// and a read that goes through is drawn.
    #[test]
    fn a_read_that_only_failed_while_preparing_says_nothing_and_the_poll_goes_on() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        for failed in [
            KiffError::Offline,
            KiffError::Unreadable,
            KiffError::Server {
                status: 503,
                message: String::new(),
                words: None,
            },
        ] {
            let read = Read::Why(why(&w, &failed));
            assert!(
                polled(read, refused(&failed)).is_none(),
                "{failed:?} only failed: nothing under the row"
            );
            assert!(keeps_reading(Some(Status::Preparing), refused(&failed)));
        }
        let signed_out = Read::Why(why(&w, &KiffError::Unauthorized));
        assert!(matches!(
            polled(signed_out, refused(&KiffError::Unauthorized)),
            Some(Read::Why(said)) if said == w.line("error.signed_out").unwrap()
        ));
        let ready = Read::State(State {
            status: Status::Ready,
            at: None,
            size: None,
            url: None,
            expires: None,
        });
        assert!(matches!(polled(ready, false), Some(Read::State(_))));
        assert!(matches!(polled(Read::Off, false), Some(Read::Off)));
    }

    /// Save's fresh read after the pick: a download no longer kept says so in the shared line, never
    /// nothing; one preparing or failed leaves it to its row; a failed read says why.
    #[test]
    fn save_says_a_download_no_longer_kept_is_gone() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let state = |status| {
            Read::State(State {
                status,
                at: Some("2026-12-11T10:00:00Z".into()),
                size: None,
                url: None,
                expires: None,
            })
        };
        let gone = w.line("export.download_gone").unwrap();
        assert!(gone.contains("no longer kept"), "{gone}");
        assert_eq!(save_refused(&w, &state(Status::None)), Some(gone.clone()));
        assert_eq!(save_refused(&w, &state(Status::Preparing)), None);
        assert_eq!(save_refused(&w, &state(Status::Failed)), None);
        assert_eq!(
            save_refused(&w, &Read::Why("No connection".into())),
            Some("No connection".into())
        );
        assert_eq!(save_refused(&w, &Read::Off), w.line("error.ours").ok());
        // In every language the app ships, the line is the catalog's own, never empty.
        for lang in tafs_core::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            assert!(
                save_refused(&w, &state(Status::None)).is_some_and(|s| !s.is_empty()),
                "{lang}"
            );
        }
    }

    /// A session that ended before the tap, or between its signing and its POST, sends nothing:
    /// neither the last account's token nor its proofs.
    #[test]
    fn an_ended_session_sends_nothing() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let source = Source {
            signer: None,
            view_only: false,
            exports_account: false,
            canned: None,
        };
        let ended = session().wrapping_sub(1);
        assert_eq!(start_now(&w, "t", &["en"], &source, ended), None);
        assert_eq!(read_now(&w, "t", &["en"], ended), None);
    }

    /// The session moves while the tap signs: what was signed is never sent, nor the token.
    #[test]
    fn a_session_that_moves_while_signing_sends_nothing() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let live = Cell::new(true);
        let signed = Cell::new(false);
        let current = || live.get();
        let read = start_with(&w, "t", &["en"], &current, || {
            signed.set(true);
            live.set(false);
            (Some("t=1,v1=a,d=dev".into()), None, None)
        });
        assert!(signed.get());
        assert_eq!(read, None);
        // Ended before the tap: nothing is even signed.
        signed.set(false);
        let read = start_with(&w, "t", &["en"], &current, || {
            signed.set(true);
            (None, None, None)
        });
        assert_eq!((read, signed.get()), (None, false));
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tafs-data-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join(name)
    }

    /// A link Save mustn't read: nothing saved, no `.part` left, and a file the person picked to
    /// replace is left as it was.
    #[test]
    fn a_save_from_a_link_that_isnt_plain_https_leaves_the_picked_file_as_it_was() {
        for (n, link) in [
            "http://storage.example/x.zip",
            "https://a:b@storage.example/x.zip",
            "file:///etc/passwd",
            "",
        ]
        .iter()
        .enumerate()
        {
            let path = scratch(&format!("bad-{n}.zip"));
            std::fs::write(&path, b"bytes").unwrap();
            assert_eq!(
                save_now(link, &path, session()),
                Err(SaveFailure::Stopped),
                "{link}"
            );
            assert_eq!(std::fs::read(&path).unwrap(), b"bytes", "{link}");
            assert!(!part_of(&path).exists(), "{link}");
        }
    }

    /// A save for a session that has ended stops before reading anything: no `.part` is left,
    /// and nothing new is at the path (a file the person had there stays theirs).
    #[test]
    fn a_save_for_an_ended_session_leaves_no_part_and_the_picked_file_as_it_was() {
        let path = scratch("ended.zip");
        std::fs::write(&path, b"bytes").unwrap();
        let ended = session().wrapping_sub(1);
        assert_eq!(
            save_now("https://storage.example/x.zip", &path, ended),
            Err(SaveFailure::Stopped)
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"bytes");
        assert!(!part_of(&path).exists());
        let fresh = scratch("ended-fresh.zip");
        let _ = std::fs::remove_file(&fresh);
        assert_eq!(
            save_now("https://storage.example/x.zip", &fresh, ended),
            Err(SaveFailure::Stopped)
        );
        assert!(!fresh.exists() && !part_of(&fresh).exists());
    }

    /// A download that came whole for a session that ended before the rename keeps nothing: the
    /// save stops, the `.part` goes, and the picked path is as it was (empty, or the person's own
    /// file). For the session still current, the same whole `.part` becomes the picked file.
    #[test]
    fn a_whole_download_for_a_session_that_ended_before_the_rename_keeps_nothing() {
        let path = scratch("ended-at-rename.zip");
        let _ = std::fs::remove_file(&path);
        let part = part_of(&path);
        std::fs::write(&part, b"the whole export").unwrap();
        assert_eq!(
            finish(&part, &path, Ok(()), 7, 8),
            Err(SaveFailure::Stopped)
        );
        assert!(!path.exists() && !part.exists());
        std::fs::write(&path, b"theirs").unwrap();
        std::fs::write(&part, b"the whole export").unwrap();
        assert_eq!(
            finish(&part, &path, Ok(()), 7, 8),
            Err(SaveFailure::Stopped)
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"theirs");
        assert!(!part.exists());
        std::fs::write(&part, b"the whole export").unwrap();
        assert_eq!(finish(&part, &path, Ok(()), 8, 8), Ok(()));
        assert_eq!(std::fs::read(&path).unwrap(), b"the whole export");
        assert!(!part.exists());
    }

    /// A `.part` already at that name, left 0644 with old bytes in it, is replaced by a new empty
    /// one, 0600; a link planted there is removed, and the file it pointed at is left untouched.
    #[test]
    fn a_part_left_at_that_name_is_replaced_new_0600_and_a_link_there_is_never_followed() {
        use std::os::unix::fs::PermissionsExt;
        let part = scratch("left.zip.part");
        std::fs::write(&part, b"old bytes").unwrap();
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o644)).unwrap();
        let file = open_part(&part).unwrap();
        let meta = file.metadata().unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        assert_eq!(meta.len(), 0);
        drop(file);
        let target = scratch("someone-elses.txt");
        std::fs::write(&target, b"theirs").unwrap();
        let linked = scratch("linked.zip.part");
        let _ = std::fs::remove_file(&linked);
        std::os::unix::fs::symlink(&target, &linked).unwrap();
        let file = open_part(&linked).unwrap();
        drop(file);
        assert!(!std::fs::symlink_metadata(&linked)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read(&target).unwrap(), b"theirs");
        let mode = std::fs::metadata(&linked).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    /// The part file sits beside the picked one, under its name with `.part` added.
    #[test]
    fn a_save_is_written_beside_the_picked_file_until_its_whole() {
        let p = std::path::Path::new("/home/ana/Downloads/tafs-data-2026-12-12.zip");
        assert_eq!(
            part_of(p),
            std::path::Path::new("/home/ana/Downloads/tafs-data-2026-12-12.zip.part")
        );
    }

    /// What the app keeps to, read from its source: a view-only session signs KIFF's part and none
    /// of planque's, the tap signs only planque's two export routes, a save stops when the session
    /// ends, and its link is read bare with no redirect followed.
    #[test]
    fn view_only_signs_only_kiff_s_part_and_a_save_stops_when_the_session_ends() {
        let main = include_str!("main.rs");
        let this = include_str!("data_export.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        let kiff = include_str!("kiff.rs");
        // Every kept session signs: view-only is passed on, not turned into no signer.
        assert!(main.contains("signer: Some(kept.clone()),\n                        view_only,"));
        assert!(!main.contains("(!view_only).then(|| kept.clone())"));
        assert!(main.contains("data_export::forget();"));
        // The screenshot's source signs nothing and sends nothing.
        assert!(main.contains("signer: None,\n"));
        assert!(this.contains(
            "let Some(kept) = &source.signer else {\n        return (None, None, None);"
        ));
        assert_eq!(this.matches("safe_proof(").count(), 1);
        assert!(this.contains("Safe::ExportMine"));
        assert!(this.contains(".then(|| sign(tafs_core::planque::Safe::ExportAccount))"));
        // KIFF's whole-account part: signed with this session's key, only as an admin, and sent.
        assert_eq!(this.matches("de::kiff_signature(").count(), 1);
        // View-only reads no device, so planque's proofs aren't signed; KIFF's is, with nothing
        // between the device read and it that checks view-only again.
        assert!(this.contains(
            "let device = if source.view_only {\n        None\n    } else {\n        crate::coach::this_device(kept, languages)\n    };"
        ));
        assert_eq!(this.matches("view_only").count(), 2);
        // Signed after the device read, so its time is fresh when it goes.
        assert!(
            this.find("crate::coach::this_device(kept, languages)")
                .unwrap()
                < this.find("de::kiff_signature(").unwrap()
        );
        assert!(this.contains(
            "        source.exports_account,\n        &tafs_core::planque::signing_time(),"
        ));
        assert!(this.contains("return (None, None, kiff);"));
        assert!(this.contains("(Some(mine), account, kiff)"));
        assert!(this.contains("de::body(mine.as_deref(), account.as_deref(), kiff.as_deref())"));
        assert!(this.contains("SESSION.load(Ordering::SeqCst) == session"));
        // The tap checks its session before signing and again before the POST.
        let start = &this[this.find("fn start_with(").unwrap()..];
        let start = &start[..start.find("\n}\n").unwrap()];
        let check = "if !current() {\n        return None;\n    }";
        let signed = start.find("sign();").unwrap();
        let posted = start.find("cloud_send(").unwrap();
        assert!(start[..signed].contains(check));
        assert!(start[signed..posted].contains(check));
        assert!(this.contains("let current = move || self::session() == session;"));
        let read = &this[this.find("fn read_now(").unwrap()..];
        let check = "if self::session() != session {\n        return None;\n    }";
        assert!(read[..read.find("crate::kiff::cloud(").unwrap()].contains(check));
        assert!(this.contains("let _ = std::fs::remove_file(part);"));
        assert!(this.contains("std::fs::rename(part, path).map_err(|_| SaveFailure::NotWritten)"));
        assert!(
            this.contains("finish(&part, path, saved, session, SESSION.load(Ordering::SeqCst))")
        );
        let download = &kiff[kiff.find("pub fn download_to(").unwrap()..];
        let download = &download[..download.find("\n}\n").unwrap()];
        assert!(download.contains(".redirects(0)"));
        assert!(download.contains("data_export::safe_link(url)"));
        assert!(!download.contains("Authorization"));
        assert!(download.contains("if !keep_going() {"));
    }

    /// Save asks where first, and only then reads the minute's link, and saves from that read:
    /// never from a link read before the pick, which can be out of date by the time it's picked.
    #[test]
    fn save_reads_its_link_after_the_pick() {
        let this = include_str!("data_export.rs");
        let save = &this[this.find("    fn save(self: &Rc<Self>").unwrap()..];
        let save = &save[..save.find("\n    }\n").unwrap()];
        let picked = save.find(".save_future(").unwrap();
        let read = save.find("read_now(").unwrap();
        assert!(picked < read, "the link is read before the pick");
        let after = &save[read..];
        assert!(after.contains("url: Some(ref link),"));
        assert!(
            !after.contains(".state\n"),
            "a link from the state shown before the pick"
        );
        assert!(
            !after.contains(".state.borrow()"),
            "a link from the state shown before the pick"
        );
    }

    /// A second Save before the first has started its download does nothing, as on the phones and
    /// the Mac: Save is busy from the tap, before the file dialog and the fresh read, and every
    /// way out of it offers Save again.
    #[test]
    fn a_second_save_while_the_first_is_under_way_does_nothing() {
        let this = include_str!("data_export.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        let save = &this[this.find("    fn save(self: &Rc<Self>").unwrap()..];
        let save = &save[..save.find("\n    }\n").unwrap()];
        let guard = save.find("|| self.busy.get()").unwrap();
        let busy = save.find("self.busy.set(true);").unwrap();
        let dialog = save.find(".save_future(").unwrap();
        assert!(
            guard < busy && busy < dialog,
            "busy at the tap, before the dialog"
        );
        let done = save.find("let done = SaveDone(self.clone());").unwrap();
        let window = save.find("from.root()").unwrap();
        let drawn = save.find("self.draw();").unwrap();
        // The guard moves into the future, so it lives until the save is done: left behind, it
        // would drop as `save` returns, with the dialog still up, and offer Save again.
        let future = &save[save.find("glib::spawn_future_local(async move {").unwrap()..];
        assert!(
            future.contains("let _done = done;"),
            "the guard goes with the future"
        );
        assert!(
            busy < done && done < window && window < drawn && drawn < dialog,
            "cleared on every way out, even a future never run; the window read while Save is in it"
        );
        assert_eq!(
            save.matches("busy.set(").count(),
            1,
            "cleared only by SaveDone"
        );
        let done = &this[this.find("impl Drop for SaveDone").unwrap()..];
        assert!(done[..done.find("\n}\n").unwrap()].contains("self.0.busy.set(false);"));
    }

    /// A Save that had its link and didn't finish says where it failed, in the shared lines the
    /// phones and the Mac say: a download that stopped asks to check the connection; a file this
    /// computer couldn't write asks for space or another place. Never `error.ours`.
    #[test]
    fn a_save_that_fails_says_whether_the_download_stopped_or_the_file_wasnt_written() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let stopped = save_failed(&w, SaveFailure::Stopped);
        assert_eq!(stopped, w.line("export.download_stopped").unwrap());
        assert!(stopped.contains("connection"));
        assert_eq!(
            save_failed(&w, SaveFailure::NotWritten),
            "Your data wasn't saved: this computer couldn't save the file. Free up some \
             space or choose another place, then try again."
        );
        let fr = WordBook::load(&WordBook::default_root(), "fr").unwrap();
        let device = fr.line("device.linux").unwrap();
        assert_eq!(
            save_failed(&fr, SaveFailure::NotWritten),
            fr.get("export.download_not_saved", &[("device", &device)])
                .unwrap()
        );
        // A place this computer can't write (a folder that isn't there): not written, before
        // anything is asked of the network.
        let nowhere = scratch("no-such-folder").join("tafs.zip");
        assert_eq!(
            save_now("https://storage.example/x.zip", &nowhere, session()),
            Err(SaveFailure::NotWritten)
        );
        // Save says it in those lines, never error.ours.
        let this = include_str!("data_export.rs");
        let save = &this[this.find("    fn save(self: &Rc<Self>").unwrap()..];
        let save = &save[..save.find("\n    }\n").unwrap()];
        let after = &save[save.find("save_now(").unwrap()..];
        assert!(after.contains("Some(save_failed(&w, how))"));
        assert!(!after.contains("error.ours"));
        // The download keeps a write that fails apart from one that stopped.
        let kiff = include_str!("kiff.rs");
        let download = &kiff[kiff.find("pub fn download_to(").unwrap()..];
        let download = &download[..download.find("\n}\n").unwrap()];
        assert!(download.contains("Ok(n) => file.write_all(&part[..n]).map_err(|_| NotWritten)?,"));
        assert!(download.contains("Ok(0) => return file.flush().map_err(|_| NotWritten),"));
    }
}
