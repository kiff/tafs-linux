//! Attaching photos and files in a chat (`AttachViews.swift`): the paperclip in the message bar,
//! which chooses photos or files with this computer's file chooser (no camera here); each file
//! made ready as the iPad does (a photo redrawn as a JPEG on white, its long edge at most 2576 px,
//! so nothing but its pixels goes; any other kind checked against its limit first), declared to
//! tafs cloud as the session and its bytes sent straight to storage (`tafs-core/src/attach.rs`);
//! and the tray above the box (`FileTray`, `FileChip`), each file going up, ready, or why not,
//! with its remove control. The files go with the next message.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};
use tafs_core::attach::{self, Files, Pending, Prepared, State};
use tafs_core::coach::Attachment;
use tafs_core::words::WordBook;

use crate::widgets::{one_line, symbol, text};

thread_local! {
    /// `--attach files.json`: the first chat's tray, as a screenshot draws it.
    pub static SEED: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
    /// `--photos <folder>`: where a screenshot's chat finds its sent photos, by their names.
    pub static SAMPLE_PHOTOS: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
}

/// Where a chat's files go: the session, and the taf at tafs cloud (Coach's, or the chat's own).
#[derive(Clone)]
pub struct Target {
    pub token: String,
    pub languages: Vec<&'static str>,
    pub taf: String,
}

/// The files picked for one conversation's next message. An upload or a send holds the tray it began
/// in, so what ends after the person has gone to another conversation lands where it was picked.
#[derive(Default)]
pub struct Tray {
    files: RefCell<Files>,
    /// The paperclip that shows it, told when it changes.
    shown_by: RefCell<std::rc::Weak<Attach>>,
    /// The tray its files went to, once both turned out to be the same chat's: what's still going up
    /// ends there.
    joined: RefCell<Option<Rc<Tray>>>,
    /// Its message waits for the internet: told when a file of it is up, or can't be.
    told: RefCell<Option<Rc<dyn Fn()>>>,
    /// How its files go up, from the first that does: the words and the chat it's for.
    up: RefCell<Option<(Rc<WordBook>, Target)>>,
}

thread_local! {
    /// Every tray a file has gone up from, while its conversation keeps it.
    static GOING: RefCell<Vec<std::rc::Weak<Tray>>> = const { RefCell::new(Vec::new()) };
}

/// The network is back: the files that didn't go up go now, in every conversation, on screen or not.
fn network_back() {
    let mut trays: Vec<Rc<Tray>> = vec![];
    GOING.with_borrow_mut(|g| {
        g.retain(|t| t.strong_count() > 0);
        for t in g.iter().filter_map(std::rc::Weak::upgrade) {
            let now = t.now();
            if !trays.iter().any(|k| Rc::ptr_eq(k, &now)) {
                trays.push(now);
            }
        }
    });
    for t in trays {
        let Some((w, to)) = t.up.borrow().clone() else {
            continue;
        };
        for (id, file) in t.change(Files::network_back) {
            let (t, w, to) = (t.clone(), w.clone(), to.clone());
            glib::spawn_future_local(async move { t.go_up(&w, &to, id, file).await });
        }
    }
}

/// Asked once, at the first file.
fn watch_network() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        gio::NetworkMonitor::default().connect_network_changed(|_, there| {
            if there {
                network_back();
            }
        });
        // Where the system says nothing of it, tafs cloud's own answer does.
        crate::internet::on_change(|| {
            if crate::internet::here() {
                network_back();
            }
            true
        });
    });
}

impl Tray {
    /// The tray this one is now.
    fn now(self: &Rc<Self>) -> Rc<Tray> {
        let mut t = self.clone();
        loop {
            let to = t.joined.borrow().clone();
            match to {
                Some(to) => t = to,
                None => return t,
            }
        }
    }

    pub fn is_empty(self: &Rc<Self>) -> bool {
        self.now().files.borrow().is_empty()
    }

    /// The files a message didn't take, back where they were picked.
    pub fn put_back(self: &Rc<Self>, taken: Vec<Pending>) {
        self.change(|f| f.put_back(taken));
    }

    /// These files are `to`'s from now on, after the ones it has.
    pub fn join(self: &Rc<Self>, to: &Rc<Tray>) {
        let (from, to) = (self.now(), to.now());
        if Rc::ptr_eq(&from, &to) {
            return;
        }
        let files = from.files.take();
        *from.joined.borrow_mut() = Some(to.clone());
        let up = from.up.take();
        if let Some((w, target)) = up {
            to.goes_up_by(&w, &target);
        }
        to.change(|f| f.take_in(files));
    }

    /// `refuseFile`: said in the tray, never uploaded.
    fn refuse(self: &Rc<Self>, why: String) {
        self.change(|f| f.refuse(why));
    }

    /// How this tray's files go up, kept with it the first time, so the network's return finds it.
    fn goes_up_by(self: &Rc<Self>, w: &Rc<WordBook>, to: &Target) {
        if self.up.borrow().is_some() {
            return;
        }
        self.up.replace(Some((w.clone(), to.clone())));
        GOING.with_borrow_mut(|g| g.push(Rc::downgrade(self)));
        watch_network();
    }

    /// One file's bytes on their way, and how it went; once more when it failed and the network came back meanwhile.
    async fn go_up(self: &Rc<Self>, w: &Rc<WordBook>, to: &Target, id: u64, file: Arc<Prepared>) {
        let mut next = Some(file);
        while let Some(file) = next {
            let (words, to) = ((**w).clone(), to.clone());
            let state = gio::spawn_blocking(move || upload(&words, &to, &file))
                .await
                .unwrap_or_else(|_| State::Failed(String::new()));
            next = self.change(|f| f.settle(id, state));
        }
    }

    fn change<T>(self: &Rc<Self>, change: impl FnOnce(&mut Files) -> T) -> T {
        let t = self.now();
        let out = change(&mut t.files.borrow_mut());
        t.changed();
        out
    }

    fn changed(&self) {
        let shown_by = self.shown_by.borrow().upgrade();
        if let Some(a) = shown_by {
            a.changed();
        }
        let told = self.told.borrow().clone();
        if let Some(told) = told {
            told();
        }
    }
}

thread_local! {
    /// The files of each message that waits for the internet, by its `client_message_id`.
    static WAITING: RefCell<std::collections::HashMap<String, Rc<Tray>>> = RefCell::default();
}

/// The waiting messages among `rows`, with their files as they are now. One whose file can't go up, with the internet there, no
/// longer waits: it's kept as not sent, with why.
pub fn waiting_now(rows: &mut [tafs_core::coach_send::Unsent]) {
    for u in rows.iter_mut().filter(|u| !u.files.is_empty()) {
        let tray = u
            .client_id
            .as_ref()
            .and_then(|id| WAITING.with_borrow(|w| w.get(id).cloned()));
        if let Some(tray) = tray {
            let files = tray.now().files.borrow().clone();
            u.files = files.files.clone();
            if crate::internet::here() && !files.uploading() {
                if let Some(why) = files.failed() {
                    u.why = why.to_string();
                    u.waits = tafs_core::coach_send::Waits::No;
                }
            }
        }
    }
}

/// `tell` hears each change of the files of the message `id`.
pub fn tell_waiting(id: &str, tell: Rc<dyn Fn()>) {
    if let Some(tray) = WAITING.with_borrow(|w| w.get(id).cloned()) {
        *tray.told.borrow_mut() = Some(tell);
    }
}

/// The message `id` went, or no longer waits: its files, for the box they go back to.
pub fn waited(id: &str) -> Vec<Pending> {
    let Some(tray) = WAITING.with_borrow_mut(|w| w.remove(id)) else {
        return Vec::new();
    };
    tray.told.take();
    let files = tray.files.take();
    files.files
}

/// The files of a message whose words go back in the box: as they are now, or as it carried them.
pub fn back_from(u: tafs_core::coach_send::Unsent) -> Vec<Pending> {
    let now = u.client_id.as_deref().map(waited).unwrap_or_default();
    if now.is_empty() {
        u.files
    } else {
        now
    }
}

/// `words` back in a box that holds `since`: before it, and nothing written goes.
pub fn before(words: &str, since: &str) -> String {
    match (words.trim().is_empty(), since.trim().is_empty()) {
        (true, _) => since.to_string(),
        (_, true) => words.to_string(),
        _ => format!("{words}\n{since}"),
    }
}

/// Signed out: no message waits any more.
pub fn forget_waiting() {
    WAITING.with_borrow_mut(|w| w.clear());
}

/// One chat's paperclip, tray and files.
pub struct Attach {
    w: Rc<WordBook>,
    /// None: a screenshot's, which sends nothing, or a chat whose taf isn't read yet.
    target: RefCell<Option<Target>>,
    /// The tray on screen.
    files: RefCell<Rc<Tray>>,
    pub button: gtk::MenuButton,
    pub tray: gtk::Box,
    /// The composer's state follows the files.
    changed: RefCell<Option<Rc<dyn Fn()>>>,
}

impl Attach {
    pub fn new(w: Rc<WordBook>, target: Option<Target>) -> Rc<Attach> {
        let button = gtk::MenuButton::new();
        button.add_css_class("tafs-attach");
        button.set_icon_name("mail-attachment-symbolic");
        button.set_widget_name("chat.attach");
        button.set_valign(gtk::Align::Center);
        let tray = gtk::Box::new(gtk::Orientation::Vertical, 6);
        tray.set_margin_start(12);
        tray.set_margin_end(12);
        tray.set_margin_top(8);
        tray.set_vexpand(false);
        tray.set_visible(false);
        let a = Rc::new(Attach {
            w,
            target: RefCell::new(target),
            files: RefCell::default(),
            button,
            tray,
            changed: RefCell::new(None),
        });
        *a.held().shown_by.borrow_mut() = Rc::downgrade(&a);
        // Choose photos, or choose a file: there's no camera to take one with here.
        let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let popover = gtk::Popover::new();
        for (key, photos) in [
            ("chat.file.choose_photos", true),
            ("chat.file.choose_file", false),
        ] {
            let b = gtk::Button::new();
            b.add_css_class("flat");
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            row.append(&symbol(
                if photos {
                    "image-x-generic-symbolic"
                } else {
                    "text-x-generic-symbolic"
                },
                16,
            ));
            row.append(&gtk::Label::new(Some(&a.w.line(key).unwrap_or_default())));
            b.set_child(Some(&row));
            let (p, popover2) = (Rc::downgrade(&a), popover.clone());
            b.connect_clicked(move |_| {
                popover2.popdown();
                if let Some(p) = p.upgrade() {
                    p.choose(photos);
                }
            });
            menu.append(&b);
        }
        popover.set_child(Some(&menu));
        a.button.set_popover(Some(&popover));
        a.draw();
        // A screenshot's tray, once the composer follows the files.
        if let Some(path) = SEED.with(|s| s.borrow_mut().take()) {
            let a = a.clone();
            glib::idle_add_local_once(move || a.seed(&path));
        }
        a
    }

    /// Where the files go, once the chat's taf is known.
    pub fn set_target(&self, target: Option<Target>) {
        *self.target.borrow_mut() = target;
    }

    /// The tray on screen: what an upload or a send holds from its start.
    pub fn held(&self) -> Rc<Tray> {
        self.files.borrow().now()
    }

    pub fn shows(&self, tray: &Rc<Tray>) -> bool {
        Rc::ptr_eq(&self.files.borrow(), tray)
    }

    /// Shows a conversation's own tray in place of the one on screen, which keeps its files.
    pub fn show(self: &Rc<Self>, tray: Rc<Tray>) {
        *tray.shown_by.borrow_mut() = Rc::downgrade(self);
        let left = self.files.replace(tray.clone());
        if !Rc::ptr_eq(&left, &tray) {
            *left.shown_by.borrow_mut() = std::rc::Weak::new();
        }
        self.changed();
    }

    /// What follows a change of the files: the composer's Send.
    pub fn on_change(&self, f: Rc<dyn Fn()>) {
        *self.changed.borrow_mut() = Some(f);
    }

    fn changed(self: &Rc<Self>) {
        self.draw();
        let f = self.changed.borrow().clone();
        if let Some(f) = f {
            f();
        }
    }

    /// `fileImporter` / `photosPicker`: this computer's file chooser, several at once, up to the
    /// room left in the message.
    fn choose(self: &Rc<Self>, photos: bool) {
        let filter = gtk::FileFilter::new();
        if photos {
            filter.add_mime_type("image/*");
        } else {
            for t in attach::PICKABLE {
                filter.add_mime_type(t);
            }
        }
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::new();
        dialog.set_modal(true);
        dialog.set_filters(Some(&filters));
        dialog.set_default_filter(Some(&filter));
        let window = self.button.root().and_downcast::<gtk::Window>();
        // The conversation the chooser was opened from, whichever is on screen once files are picked.
        let (p, held) = (self.clone(), self.held());
        dialog.open_multiple(window.as_ref(), gio::Cancellable::NONE, move |picked| {
            let Ok(list) = picked else { return };
            let room = held.now().files.borrow().room();
            let files: Vec<gio::File> = (0..list.n_items())
                .filter_map(|i| list.item(i).and_downcast::<gio::File>())
                .take(room.max(1))
                .collect();
            for (n, file) in files.into_iter().enumerate() {
                let (p, held) = (p.clone(), held.clone());
                glib::spawn_future_local(async move { p.add_file(&held, file, photos, n).await });
            }
        });
    }

    /// One file picked: read, made ready, added to the tray and sent up.
    async fn add_file(self: &Rc<Self>, held: &Rc<Tray>, file: gio::File, photo: bool, n: usize) {
        let w = &self.w;
        let name = file
            .basename()
            .map(|b| b.to_string_lossy().into_owned())
            .unwrap_or_default();
        let info = file
            .query_info_future(
                "standard::size,standard::content-type",
                gio::FileQueryInfoFlags::NONE,
                glib::Priority::DEFAULT,
            )
            .await;
        let (size, content_type) = match &info {
            Ok(i) => (
                u64::try_from(i.size()).unwrap_or(0),
                i.content_type()
                    .and_then(|t| gio::content_type_get_mime_type(&t))
                    .map(|m| m.to_string())
                    .unwrap_or_default(),
            ),
            Err(_) => (0, String::new()),
        };
        // Over every limit, or of a kind tafs doesn't take: refused before it's read.
        match attach::before_reading(w, &name, size, &content_type) {
            Ok(Some(why)) => return held.refuse(why),
            Err(_) => return,
            Ok(None) => {}
        }
        let Ok((bytes, _)) = file.load_contents_future().await else {
            let why = if photo {
                w.line("attachment.photo_could_not_read")
            } else {
                w.get("chat.attach.unreadable", &[("name", &name)])
            };
            return held.refuse(why.unwrap_or_default());
        };
        let prepared = if attach::is_image(&content_type) {
            let shown = if photo && name.is_empty() {
                w.get("attachment.photo_numbered", &[("n", &(n + 1).to_string())])
                    .unwrap_or_default()
            } else {
                name.clone()
            };
            photo_of(w, &bytes, &shown)
        } else {
            let mt = attach::media_type(&content_type).unwrap_or_default();
            match attach::check(w, &name, bytes.len() as u64, mt) {
                Ok(None) => Ok(Prepared {
                    name: name.clone(),
                    media_type: mt.to_string(),
                    data: bytes.to_vec(),
                    thumbnail: None,
                }),
                Ok(Some(why)) => Err(why),
                Err(_) => return,
            }
        };
        match prepared {
            Ok(p) => self.attach(held, p).await,
            Err(why) => held.refuse(why),
        }
    }

    /// `attach`: in the tray at once, going up; declared to tafs cloud, then its bytes to
    /// storage. One that can't go says why, and is left out of the message.
    async fn attach(self: &Rc<Self>, held: &Rc<Tray>, file: Prepared) {
        let added = held.change(|f| f.add(&self.w, &file));
        let Ok(Some(id)) = added else { return };
        self.go_up(held, id, Arc::new(file)).await;
    }

    /// Try again on a file that didn't go up.
    fn again(self: &Rc<Self>, held: Rc<Tray>, id: u64) {
        let Some(file) = held.change(|f| f.again(id)) else {
            return;
        };
        let p = self.clone();
        glib::spawn_future_local(async move { p.go_up(&held, id, file).await });
    }

    /// One tray file's bytes on their way, to this chat.
    async fn go_up(self: &Rc<Self>, held: &Rc<Tray>, id: u64, file: Arc<Prepared>) {
        let Some(t) = self.target.borrow().clone() else {
            // A screenshot's: nothing is sent, so it stays going up.
            return;
        };
        let tray = held.now();
        tray.goes_up_by(&self.w, &t);
        tray.go_up(&self.w, &t, id, file).await;
    }

    /// How this chat's photos are read: from tafs cloud, as the session, by a job that runs off the main loop.
    pub fn reader(self: &Rc<Self>) -> crate::photos::Reader {
        let me = self.clone();
        Rc::new(move |f| {
            let Some(t) = me.target.borrow().clone() else {
                // A screenshot's: the picture of that name beside it, and nothing is asked of tafs cloud.
                let file = SAMPLE_PHOTOS.with_borrow(Clone::clone)?.join(&f.name);
                return Some(Box::new(move || {
                    std::fs::read(file).map_err(|e| e.to_string())
                }));
            };
            let (words, id) = ((*me.w).clone(), f.id.clone());
            Some(Box::new(move || read_sent(&words, &t, &id)) as crate::photos::Read)
        })
    }

    /// A sent file that didn't open, and why, said in the tray.
    fn not_opened(&self, name: &str, why: &str) {
        let words = self
            .w
            .get("chat.file.not_opened", &[("file", name), ("why", why)])
            .unwrap_or_default();
        self.held().refuse(words);
    }

    /// `openFile`: a file sent in this chat, read from tafs cloud (only the person's own), saved
    /// in this app's cache under its name with its kind's extension, and opened by the desktop's
    /// app for it, as the iPad's Quick Look. One that can't be read says why, in the tray.
    pub fn open_sent(self: &Rc<Self>, file: &Attachment, chip: &gtk::Button) {
        let Some(t) = self.target.borrow().clone() else {
            return;
        };
        chip.set_sensitive(false);
        let (me, file, chip) = (self.clone(), file.clone(), chip.clone());
        glib::spawn_future_local(async move {
            let words = (*me.w).clone();
            let f = file.clone();
            let saved = gio::spawn_blocking(move || -> Result<std::path::PathBuf, String> {
                let bytes = read_sent(&words, &t, &f.id)?;
                // One folder per file, named by its id's letters, digits, `-` and `_` only.
                let id: String =
                    f.id.chars()
                        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                        .collect();
                if id.is_empty() {
                    return Err(words.line("chat.file.could_not_open").unwrap_or_default());
                }
                let dir = opened_dir().join(id);
                private_dir(&opened_dir())
                    .and_then(|()| private_dir(&dir))
                    .map_err(|e| e.to_string())?;
                let path = dir.join(attach::opened_name(&f.name, &f.media_type));
                std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
                Ok(path)
            })
            .await
            .unwrap_or_else(|_| Err(String::new()));
            chip.set_sensitive(true);
            match saved {
                Ok(path) => {
                    let window = chip.root().and_downcast::<gtk::Window>();
                    let opened = gtk::FileLauncher::new(Some(&gio::File::for_path(&path)))
                        .launch_future(window.as_ref())
                        .await;
                    // Closing the desktop's "Open with" is the person's own answer; anything else is said: no app for
                    // this kind of file, or one that didn't start. The desktop's own reason is in English whatever
                    // the app's language, so it isn't shown.
                    if opened.is_err_and(|e| !e.matches(gtk::DialogError::Dismissed)) {
                        me.held()
                            .refuse(me.w.line("chat.file.could_not_open").unwrap_or_default());
                    }
                }
                Err(why) => {
                    me.not_opened(&file.name, &why);
                }
            }
        });
    }

    /// What Send does with the files: whether some are ready to go, and, while Send waits for
    /// them (`holdsSend`), what it says.
    pub fn send_state(&self, send: &str, thinking: bool) -> (bool, Option<String>) {
        let held = self.held();
        let files = held.files.borrow();
        let held = files.holds_send(thinking).then(|| {
            if files.uploading() {
                self.w.line("chat.send_once_files_up").unwrap_or_default()
            } else if let Some(why) = files.failed() {
                why.to_string()
            } else {
                send.to_string()
            }
        });
        (files.ready(), held)
    }

    /// Into a composer: the paperclip at the start of its row, the tray above its box.
    pub fn place(&self, composer: &crate::chat::Composer) {
        composer.row.prepend(&self.button);
        composer.bar.prepend(&self.tray);
    }

    /// Whether every file here can wait with its message: it's up, or it can go up later.
    pub fn can_wait(&self) -> bool {
        let held = self.held();
        let files = held.files.borrow();
        files
            .files
            .iter()
            .all(|f| f.attachment().is_some() || f.kept.is_some())
    }

    /// The files here, to wait with the message `id`: out of the box, and going up by themselves once the internet is back.
    pub fn wait_with(self: &Rc<Self>, id: &str, files: Vec<Pending>) {
        if files.is_empty() {
            return;
        }
        let tray = Rc::new(Tray::default());
        tray.files.borrow_mut().files = files;
        if let Some(t) = self.target.borrow().clone() {
            tray.goes_up_by(&self.w, &t);
        }
        WAITING.with_borrow_mut(|w| w.insert(id.to_string(), tray.clone()));
        if crate::internet::here() {
            network_back();
        }
    }

    /// Every file here, taken for a message that waits. One on its way up begins again: its try is lost with the internet.
    pub fn take_all(self: &Rc<Self>) -> Vec<Pending> {
        let mut files = std::mem::take(&mut self.held().files.borrow_mut().files);
        for f in &mut files {
            if f.state == State::Uploading {
                f.state = State::Failed(self.w.line("error.offline").unwrap_or_default());
            }
        }
        self.changed();
        files
    }

    /// The ready files, taken for the message being sent.
    pub fn take(self: &Rc<Self>) -> Vec<Pending> {
        let taken = self.held().files.borrow_mut().take();
        self.changed();
        taken
    }

    /// The files a message didn't take, back in the tray.
    pub fn put_back(self: &Rc<Self>, taken: Vec<Pending>) {
        let held = self.held();
        if let Some(t) = self.target.borrow().clone() {
            held.goes_up_by(&self.w, &t);
        }
        held.files.borrow_mut().put_back(taken);
        self.changed();
    }

    /// The paperclip's state and the tray (`FileTray`): each file's chip, then why one wasn't
    /// added.
    fn draw(self: &Rc<Self>) {
        while let Some(c) = self.tray.first_child() {
            self.tray.remove(&c);
        }
        let held = self.held();
        let files = held.files.borrow();
        let room = files.room();
        let label = if room == 0 {
            self.w
                .count("chat.file.attach_full", attach::PER_MESSAGE as i64, &[])
                .unwrap_or_default()
        } else {
            self.w.line("chat.file.attach").unwrap_or_default()
        };
        self.button.set_tooltip_text(Some(&label));
        self.button
            .update_property(&[gtk::accessible::Property::Label(&label)]);
        self.button.set_sensitive(room > 0);
        if !files.files.is_empty() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            for f in &files.files {
                row.append(&self.chip(f));
            }
            let scroll = gtk::ScrolledWindow::new();
            scroll.set_vscrollbar_policy(gtk::PolicyType::Never);
            scroll.set_propagate_natural_height(true);
            // As tall as its chips: no taller, so the thread above keeps its room.
            scroll.set_vexpand(false);
            scroll.set_child(Some(&row));
            self.tray.append(&scroll);
        }
        if let Some(n) = &files.notice {
            self.tray.append(&text(n, 13, 400, &["tafs-no"]));
        }
        self.tray
            .set_visible(!files.files.is_empty() || files.notice.is_some());
    }

    /// A picked photo's small picture, which opens it before it's sent, with Remove (`photos::Viewer`): from the file itself
    /// while it's kept, then as a sent one is.
    fn picked(self: &Rc<Self>, f: &Pending, icon: &gtk::Widget) -> gtk::Button {
        let open = gtk::Button::new();
        open.set_child(Some(icon));
        open.add_css_class("tafs-plain");
        open.set_widget_name("attach.photo");
        let name = self
            .w
            .get("chat.file.open", &[("name", &f.name)])
            .unwrap_or_default();
        open.update_property(&[gtk::accessible::Property::Label(&name)]);
        let (me, f) = (Rc::downgrade(self), f.clone());
        open.connect_clicked(move |b| {
            let Some(me) = me.upgrade() else { return };
            let file = f.attachment().cloned().unwrap_or_else(|| Attachment {
                id: String::new(),
                kind: "image".into(),
                media_type: f.media_type.clone(),
                name: f.name.clone(),
                size: 0,
            });
            let (kept, sent) = (f.kept.clone(), me.reader());
            let reader: crate::photos::Reader = Rc::new(move |f| match kept.clone() {
                Some(k) => Some(Box::new(move || Ok(k.data.clone()))),
                None => sent(f),
            });
            // The tray it was opened from: another conversation on screen by then keeps its own files.
            let (tray, id) = (me.held(), f.id);
            let shown = Rc::new(crate::photos::Shown {
                files: vec![file],
                sent: String::new(),
                remove: Some(Rc::new(move |_| {
                    tray.now().change(|files| files.remove(id));
                })),
            });
            crate::photos::Viewer::open(b, &me.w, &shown, 0, &reader);
        });
        open
    }

    /// `FileChip`: its picture, its name, its state, and remove.
    fn chip(self: &Rc<Self>, f: &Pending) -> gtk::Widget {
        let chip = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        chip.add_css_class("tafs-file-chip");
        let icon = file_icon(&f.media_type, f.thumbnail.as_deref());
        if tafs_core::photos::is_photo(&f.media_type) {
            chip.append(&self.picked(f, &icon));
        } else {
            chip.append(&icon);
        }
        let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
        words.set_valign(gtk::Align::Center);
        words.set_size_request(-1, -1);
        let name = one_line(&f.name, 13, 600, &["tafs-ink"]);
        name.set_max_width_chars(22);
        words.append(&name);
        let state = attach::state_words(&self.w, &f.state).unwrap_or_default();
        match &f.state {
            State::Uploading => {
                let h = gtk::Box::new(gtk::Orientation::Horizontal, 4);
                let spin = gtk::Spinner::new();
                spin.set_spinning(true);
                spin.set_size_request(10, 10);
                h.append(&spin);
                h.append(&text(&state, 12, 400, &["tafs-dim"]));
                words.append(&h);
            }
            State::Ready(_) => words.append(&text(&state, 12, 400, &["tafs-dim"])),
            State::Failed(_) => {
                // Whole, never cut: it says what to do.
                let l = text(&state, 12, 400, &["tafs-no"]);
                l.set_max_width_chars(28);
                words.append(&l);
                if f.kept.is_some() {
                    let again = gtk::Button::with_label(
                        &self.w.line("common.try_again").unwrap_or_default(),
                    );
                    again.add_css_class("tafs-plain");
                    again.add_css_class("tafs-unsent-act");
                    again.set_halign(gtk::Align::Start);
                    let (p, id) = (Rc::downgrade(self), f.id);
                    again.connect_clicked(move |_| {
                        if let Some(p) = p.upgrade() {
                            p.again(p.held(), id);
                        }
                    });
                    words.append(&again);
                }
            }
        }
        chip.append(&words);
        let remove = gtk::Button::new();
        remove.add_css_class("tafs-plain");
        remove.set_child(Some(&symbol("window-close-symbolic", 11)));
        remove.set_size_request(28, 28);
        let words = self
            .w
            .get("chat.file.remove", &[("name", &f.name)])
            .unwrap_or_default();
        remove.update_property(&[gtk::accessible::Property::Label(&words)]);
        let (p, id) = (Rc::downgrade(self), f.id);
        remove.connect_clicked(move |_| {
            if let Some(p) = p.upgrade() {
                p.held().files.borrow_mut().remove(id);
                p.changed();
            }
        });
        chip.append(&remove);
        chip.upcast()
    }

    /// A screenshot's tray, from a file: each `{name, media_type, state}`, where `state` is
    /// "uploading", "ready" or "failed". Nothing is read or sent.
    pub fn seed(self: &Rc<Self>, path: &std::path::Path) {
        let Some(list) = std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v.as_array().cloned())
        else {
            eprintln!("{} isn't a list of files", path.display());
            std::process::exit(2);
        };
        {
            let held = self.held();
            let mut files = held.files.borrow_mut();
            for f in list {
                let s = |k: &str| {
                    f.get(k)
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string()
                };
                let p = Prepared {
                    name: s("name"),
                    media_type: s("media_type"),
                    data: vec![],
                    thumbnail: None,
                };
                if let Ok(Some(id)) = files.add(&self.w, &p) {
                    let state = match s("state").as_str() {
                        "uploading" => State::Uploading,
                        "ready" => State::Ready(Attachment {
                            id: format!("att_{id}"),
                            kind: String::new(),
                            media_type: p.media_type.clone(),
                            name: p.name.clone(),
                            size: 0,
                        }),
                        // Why, in the app's words, as an upload that failed says it.
                        _ => State::Failed(
                            self.w.line("error.file_not_uploaded").unwrap_or_default(),
                        ),
                    };
                    files.settle(id, state);
                }
            }
        }
        self.changed();
    }
}

/// A kept message in the chat: its files above its words (`words`, drawn when `any`), in one frame.
pub fn with_files(words: gtk::Widget, files: &[Pending], any: bool) -> gtk::Widget {
    if files.is_empty() {
        return words;
    }
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    for f in files {
        let icon = file_icon(&f.media_type, f.thumbnail.as_deref());
        icon.set_tooltip_text(Some(&f.name));
        icon.update_property(&[gtk::accessible::Property::Label(&f.name)]);
        row.append(&icon);
    }
    let both = gtk::Box::new(gtk::Orientation::Vertical, 0);
    both.set_halign(gtk::Align::End);
    both.add_css_class("tafs-kept-files");
    both.append(&row);
    words.set_visible(any);
    words.set_halign(gtk::Align::Start);
    both.append(&words);
    both.upcast()
}

/// `FileIcon`: a photo's thumbnail, else an icon for its kind, 36 points on a soft square.
pub fn file_icon(media_type: &str, thumbnail: Option<&[u8]>) -> gtk::Widget {
    if let Some(t) = thumbnail.and_then(|b| gdk::Texture::from_bytes(&glib::Bytes::from(b)).ok()) {
        let p = gtk::Picture::for_paintable(&t);
        p.set_content_fit(gtk::ContentFit::Cover);
        p.set_size_request(36, 36);
        p.add_css_class("tafs-file-icon");
        p.set_can_shrink(true);
        return p.upcast();
    }
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.add_css_class("tafs-file-icon");
    b.set_size_request(36, 36);
    let i = symbol(attach::icon(media_type), 17);
    i.set_vexpand(true);
    i.set_valign(gtk::Align::Center);
    b.append(&i);
    b.upcast()
}

/// `FilePrep.photo`: any picture this computer reads, redrawn on white as a JPEG at 85, its long
/// edge at most 2576 px, turned as it was taken; with a small thumbnail for the tray. Only its
/// pixels go: no location or other metadata.
fn photo_of(w: &WordBook, bytes: &[u8], name: &str) -> Result<Prepared, String> {
    let not_a_photo = || {
        w.get("chat.attach.not_a_photo", &[("name", name)])
            .unwrap_or_default()
    };
    let stream = gio::MemoryInputStream::from_bytes(&glib::Bytes::from(bytes));
    let pixbuf = gtk::gdk_pixbuf::Pixbuf::from_stream(&stream, gio::Cancellable::NONE)
        .map_err(|_| not_a_photo())?;
    let pixbuf = pixbuf.apply_embedded_orientation().unwrap_or(pixbuf);
    let jpeg = |edge: i32, quality: &str| -> Option<Vec<u8>> {
        let (tw, th) = attach::scaled(pixbuf.width(), pixbuf.height(), edge);
        let white =
            gtk::gdk_pixbuf::Pixbuf::new(gtk::gdk_pixbuf::Colorspace::Rgb, false, 8, tw, th)?;
        white.fill(0xffff_ffff);
        pixbuf.composite(
            &white,
            0,
            0,
            tw,
            th,
            0.0,
            0.0,
            f64::from(tw) / f64::from(pixbuf.width()),
            f64::from(th) / f64::from(pixbuf.height()),
            gtk::gdk_pixbuf::InterpType::Bilinear,
            255,
        );
        white.save_to_bufferv("jpeg", &[("quality", quality)]).ok()
    };
    let data = jpeg(attach::LONG_EDGE, "85").ok_or_else(not_a_photo)?;
    let named = attach::photo_name(w, name).map_err(|_| not_a_photo())?;
    match attach::check(w, &named, data.len() as u64, "image/jpeg") {
        Ok(None) => {}
        Ok(Some(why)) => return Err(why),
        Err(_) => return Err(not_a_photo()),
    }
    Ok(Prepared {
        name: named,
        media_type: "image/jpeg".into(),
        data,
        thumbnail: jpeg(attach::THUMBNAIL_EDGE, "70"),
    })
}

/// A file sent in this chat, read from tafs cloud (only the person's own), or why it can't be.
fn read_sent(w: &WordBook, t: &Target, id: &str) -> Result<Vec<u8>, String> {
    let why = |e: tafs_core::signin::KiffError| e.words(w).unwrap_or_default();
    let could_not = || w.line("chat.file.could_not_open").unwrap_or_default();
    let a =
        crate::kiff::cloud(&t.token, &t.languages, &attach::file_path(&t.taf, id)).map_err(why)?;
    let url = (a.status == 200)
        .then(|| attach::file_url(&a.body))
        .flatten()
        .ok_or_else(could_not)?;
    let d = crate::kiff::download(&url).map_err(why)?;
    if !(200..300).contains(&d.status) {
        return Err(could_not());
    }
    Ok(d.body)
}

/// The declaration at tafs cloud as the session, then the bytes to storage: ready, or why not.
fn upload(w: &WordBook, t: &Target, file: &Prepared) -> State {
    // As the iPad says it: the error's own words.
    let failed = State::Failed;
    let declared = crate::kiff::cloud_send(
        &t.token,
        &t.languages,
        "POST",
        &attach::attach_path(&t.taf),
        Some(&attach::attach_body(file)),
    );
    let a = match declared {
        Ok(a) => a,
        Err(e) => return failed(e.words(w).unwrap_or_default()),
    };
    if !(200..300).contains(&a.status) {
        // A file over its limit is refused here, before any upload, and the refusal says which.
        return State::Failed(
            tafs_core::coach_send::Refusal::read(a.status, &a.body)
                .words(w)
                .unwrap_or_default(),
        );
    }
    let Some((attachment, to)) = attach::attached(&a.body) else {
        return failed(tafs_core::signin::plain_words(w, 200).unwrap_or_default());
    };
    match crate::kiff::upload(&to, &file.data) {
        Ok(status) if (200..300).contains(&status) => State::Ready(attachment),
        _ => State::Failed(w.line("error.file_not_uploaded").unwrap_or_default()),
    }
}

/// Where a file opened from a chat is written for the desktop to open: one folder per file, in the
/// user's cache, readable by this user alone.
pub fn opened_dir() -> std::path::PathBuf {
    glib::user_cache_dir().join("tafs").join("opened")
}

/// The files opened from a chat go: at sign-out, when KIFF ends the session, and at a start with no
/// session, since a crash or a kill before sign-out could leave them. A person's own files never stay
/// on this computer after them, as Windows' and the iPad's `removeOpenedFiles`.
pub fn clear_opened() {
    crate::photos::forget();
    clear_opened_in(&opened_dir());
}

fn clear_opened_in(dir: &std::path::Path) {
    if let Err(e) = std::fs::remove_dir_all(dir) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("the files opened from a chat stayed: {:?}", e.kind());
        }
    }
}

/// A folder only this user may read (0700), made if it's missing and narrowed if it's wider.
fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
}

#[cfg(test)]
mod opened_tests {
    use super::{clear_opened_in, private_dir};
    use std::os::unix::fs::PermissionsExt;

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("tafs-opened-{name}-{}", std::process::id()))
    }

    #[test]
    fn an_opened_files_folder_is_this_users_alone() {
        let root = temp("private");
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("opened").join("file_1");
        private_dir(&dir).unwrap();
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        // One that was there, wider, is narrowed.
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        private_dir(&dir).unwrap();
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_opened_files_go_and_none_is_no_error() {
        let root = temp("clear");
        let dir = root.join("opened");
        private_dir(&dir.join("file_1")).unwrap();
        std::fs::write(dir.join("file_1").join("invoice.pdf"), b"%PDF").unwrap();
        clear_opened_in(&dir);
        assert!(!dir.exists());
        clear_opened_in(&dir);
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One rule for every chat, and for one made later: a chat's page is made again at each visit, so the
    /// files picked in it are kept outside the page, shown again as it opens, and forgotten at sign-out.
    #[test]
    fn every_chat_keeps_the_files_picked_in_it() {
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut chats = vec![];
        for entry in std::fs::read_dir(src).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") || path.ends_with("attach.rs") {
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap();
            let code = code.split("\n#[cfg(test)]\n").next().unwrap();
            if !code.contains("attach::Attach::new(") {
                continue;
            }
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            assert!(code.contains("    static TRAYS: "), "{name} keeps no files");
            assert!(
                code.contains("attach.show("),
                "{name} doesn't show them again"
            );
            let forget = &code[code.find("\npub fn forget() {").expect(&name)..];
            let forget = &forget[..forget.find("\n}\n").unwrap()];
            assert!(
                forget.contains("TRAYS.with(|t| t.borrow_mut().clear());"),
                "{name} keeps them past sign-out"
            );
            chats.push(name);
        }
        chats.sort();
        assert_eq!(chats, ["coach.rs", "taf_chat.rs"]);
    }

    /// Remove, in a photo opened from the tray, takes it out of the message it was opened from, whichever
    /// conversation is on screen by then.
    #[test]
    fn remove_takes_the_photo_from_the_tray_it_was_opened_from() {
        let code = include_str!("attach.rs")
            .split("\n#[cfg(test)]\n")
            .next()
            .unwrap();
        let picked = &code[code.find("    fn picked(").unwrap()..];
        let picked = &picked[..picked.find("\n    }\n").unwrap()];
        assert!(picked.contains("let (tray, id) = (me.held(), f.id);"));
        assert!(picked.contains("tray.now().change(|files| files.remove(id));"));
        let (one, other) = (Rc::<Tray>::default(), Rc::<Tray>::default());
        let (a, b) = (pick(&one, "first.jpg"), pick(&other, "second.jpg"));
        assert_ne!(a, b, "a file's number is its own, in every tray");
        // Asked of the other conversation's tray, nothing goes: the photo would be sent all the same.
        other.now().change(|f| f.remove(a));
        assert_eq!(one.files.borrow().files.len(), 1);
        one.now().change(|f| f.remove(a));
        assert!(one.files.borrow().files.is_empty());
        assert_eq!(other.files.borrow().files.len(), 1);
    }

    fn pick(t: &Rc<Tray>, name: &str) -> u64 {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let file = Prepared {
            name: name.into(),
            media_type: "image/jpeg".into(),
            data: vec![1],
            thumbnail: None,
        };
        t.change(|f| f.add(&w, &file)).unwrap().unwrap()
    }

    fn states(t: &Rc<Tray>) -> Vec<(String, bool)> {
        let t = t.now();
        let files = t.files.borrow();
        let state = |f: &Pending| (f.name.clone(), f.state == State::Uploading);
        files.files.iter().map(state).collect()
    }

    /// Coach opened again on its latest chat: two trays turn out to be the same chat's.
    #[test]
    fn a_file_still_going_up_ends_in_the_tray_its_chat_kept() {
        let (kept, since): (Rc<Tray>, Rc<Tray>) = Default::default();
        let invoice = pick(&kept, "invoice.jpg");
        let photo = pick(&since, "photo.jpg");
        assert_ne!(invoice, photo);
        since.join(&kept);
        // Each upload holds the tray it began in, and settles its own file alone.
        since.change(|f| f.settle(photo, State::Failed("no".into())));
        let both = |i, p| vec![("invoice.jpg".to_string(), i), ("photo.jpg".to_string(), p)];
        assert_eq!(states(&kept), both(true, false));
        kept.change(|f| f.settle(invoice, State::Failed("no".into())));
        assert_eq!(states(&since), both(false, false));
        // One picked since is a file of its own, by either tray.
        let third = pick(&since, "third.jpg");
        kept.change(|f| f.remove(third));
        assert_eq!(states(&since), both(false, false));
        // Joined once is joined for good, and never with itself.
        kept.join(&since);
        assert_eq!(states(&kept), both(false, false));
    }
}
