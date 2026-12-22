//! Photos in a chat, seen and opened: a photo is the picture itself in the thread, one alone or two across, with Copy and
//! Download on it at the pointer; a click opens it large over the window, with Zoom, Download, Copy and Close always at the top
//! right, its name and when it was sent under it, and arrows to the message's others. Close, a click outside it and Escape
//! close it. One viewer, for Coach's chat, a taf's, and a photo picked and not sent yet, which has Remove.
//!
//! A photo is read when it comes into view and never before, two at a time, and its small picture is kept while the person is
//! signed in. Copy puts the photo itself on the clipboard: Linux's desktops have no share sheet, and it's never a link.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use tafs_core::coach::Attachment;
use tafs_core::photos::{self, Zoom};
use tafs_core::words::WordBook;

use crate::widgets::{one_line, symbol};

/// Reads one photo's bytes, off the main loop, or why not.
pub type Read = Box<dyn FnOnce() -> Result<Vec<u8>, String> + Send>;
/// How a chat reads one of its photos; none for a screenshot's, which reads nothing.
pub type Reader = Rc<dyn Fn(&Attachment) -> Option<Read>>;

/// The layer a photo opens in, over the window's screen and under its bar.
const LAYER: &str = "photos.layer";

thread_local! {
    static SMALL: RefCell<HashMap<(String, i32), gdk::Texture>> = RefCell::default();
    static WAITING: RefCell<VecDeque<Box<dyn FnOnce()>>> = RefCell::default();
    static GOING: Cell<usize> = const { Cell::new(0) };
    /// Counts the sign-outs: a photo still coming at one is the account before's, and isn't kept.
    static ACCOUNT: Cell<u64> = const { Cell::new(0) };
    /// `--open-photo <n>`: that photo of the thread opens once it's drawn, for a screenshot.
    pub static OPEN_AT: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Signed out: no picture of theirs stays.
pub fn forget() {
    SMALL.with_borrow_mut(HashMap::clear);
    WAITING.with_borrow_mut(VecDeque::clear);
    ACCOUNT.set(ACCOUNT.get() + 1);
}

/// The window's screen, with the layer its photos open in.
pub fn layered<W: IsA<gtk::Widget>>(screen: &W) -> gtk::Overlay {
    let o = gtk::Overlay::new();
    o.set_widget_name(LAYER);
    o.set_child(Some(screen));
    o
}

fn layer_of(from: &impl IsA<gtk::Widget>) -> Option<gtk::Overlay> {
    let mut at = from.as_ref().parent();
    while let Some(w) = at {
        if w.widget_name() == LAYER {
            return w.downcast().ok();
        }
        at = w.parent();
    }
    None
}

/// `job`, once fewer than two others are under way.
fn soon(job: Box<dyn FnOnce()>) {
    WAITING.with_borrow_mut(|q| q.push_back(job));
    next();
}

fn next() {
    if GOING.get() >= 2 {
        return;
    }
    if let Some(job) = WAITING.with_borrow_mut(VecDeque::pop_front) {
        GOING.set(GOING.get() + 1);
        job();
    }
}

/// `then`, once `w` is in its scroller's view, or near it.
fn when_seen(w: &impl IsA<gtk::Widget>, then: impl FnOnce() + 'static) {
    let (weak, then) = (w.as_ref().downgrade(), Cell::new(Some(then)));
    glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
        let Some(w) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if !w.is_mapped() {
            return glib::ControlFlow::Continue;
        }
        let near = w
            .ancestor(gtk::ScrolledWindow::static_type())
            .is_none_or(|s| {
                w.compute_bounds(&s).is_some_and(|b| {
                    b.y() + b.height() > -200.0 && b.y() < s.height() as f32 + 200.0
                })
            });
        if near {
            if let Some(then) = then.take() {
                then();
            }
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

/// A round or square icon button, named on hover and to a screen reader.
fn act(icon: &str, name: &str, id: &str) -> gtk::Button {
    let b = gtk::Button::new();
    b.set_child(Some(&symbol(icon, 15)));
    b.add_css_class("tafs-photo-act");
    b.set_widget_name(id);
    b.set_tooltip_text(Some(name));
    b.update_property(&[gtk::accessible::Property::Label(name)]);
    b
}

/// One message's photos, in the thread: each opens with the others beside it.
pub fn grid(w: &Rc<WordBook>, sent: &str, files: &[Attachment], reader: &Reader) -> gtk::Grid {
    let g = gtk::Grid::new();
    g.set_column_spacing(8);
    g.set_row_spacing(8);
    g.set_halign(gtk::Align::End);
    let shown = Rc::new(Shown {
        files: files.to_vec(),
        sent: sent.to_string(),
        remove: None,
    });
    for (i, f) in files.iter().enumerate() {
        let i32 = i as i32;
        let (col, row) = (i32 % photos::ACROSS as i32, i32 / photos::ACROSS as i32);
        g.attach(&cell(w, f, i, &shown, reader), col, row, 1, 1);
    }
    g
}

fn cell(
    w: &Rc<WordBook>,
    f: &Attachment,
    at: usize,
    shown: &Rc<Shown>,
    reader: &Reader,
) -> gtk::Box {
    let l = |k: &str| w.line(k).unwrap_or_default();
    let (width, height) = photos::cell(shown.files.len());
    let picture = gtk::Picture::new();
    picture.set_content_fit(gtk::ContentFit::Cover);
    picture.set_can_shrink(true);
    // Over a frame of the cell's size: a picture by itself asks for as much room as it has pixels.
    let frame = gtk::Overlay::new();
    let size = gtk::Box::new(gtk::Orientation::Vertical, 0);
    size.set_size_request(width, height);
    // Under the picture: what's there until it's read, and what stays when it can't be. Opened, it says why.
    let icon = symbol("image-x-generic-symbolic", 24);
    icon.add_css_class("tafs-dim");
    icon.set_vexpand(true);
    icon.set_valign(gtk::Align::Center);
    size.append(&icon);
    frame.set_child(Some(&size));
    frame.add_overlay(&picture);
    let open = gtk::Button::new();
    open.set_child(Some(&frame));
    open.add_css_class("tafs-photo");
    open.set_overflow(gtk::Overflow::Hidden);
    open.set_widget_name("chat.photo");
    let name = w
        .get("chat.file.open", &[("name", &f.name)])
        .unwrap_or_default();
    open.update_property(&[gtk::accessible::Property::Label(&name)]);
    let o = gtk::Overlay::new();
    o.add_css_class("tafs-photo-cell");
    o.set_child(Some(&open));
    let acts = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    acts.add_css_class("tafs-photo-acts");
    acts.set_halign(gtk::Align::End);
    acts.set_valign(gtk::Align::Start);
    let (copy, save) = (
        act("tafs-copy-symbolic", &l("common.copy"), "chat.photo-copy"),
        act(
            "tafs-download-symbolic",
            &l("files.download"),
            "chat.photo-download",
        ),
    );
    acts.append(&copy);
    acts.append(&save);
    o.add_overlay(&acts);

    let key = (f.id.clone(), width);
    if let Some(t) = SMALL.with_borrow(|s| s.get(&key).cloned()) {
        picture.set_paintable(Some(&t));
    } else {
        let (f, reader, weak) = (f.clone(), reader.clone(), picture.downgrade());
        when_seen(&picture, move || {
            soon(Box::new(move || {
                let Some(read) = reader(&f) else {
                    // Nothing to read it with: the ones behind it go on.
                    GOING.set(GOING.get() - 1);
                    return next();
                };
                let account = ACCOUNT.get();
                glib::spawn_future_local(async move {
                    let small = gio::spawn_blocking(move || {
                        // Decoded to fill its cell: the box is twice as large each way as the cell it covers.
                        read().ok().and_then(|b| {
                            crate::pictures::decode(
                                &b,
                                f64::from(width) * 2.0,
                                f64::from(height) * 2.0,
                            )
                        })
                    })
                    .await
                    .ok()
                    .flatten();
                    GOING.set(GOING.get() - 1);
                    if let Some(small) = small.filter(|_| account == ACCOUNT.get()) {
                        let t = small.texture();
                        SMALL.with_borrow_mut(|s| s.insert(key, t.clone()));
                        if let Some(p) = weak.upgrade() {
                            p.set_paintable(Some(&t));
                        }
                    }
                    next();
                });
            }));
        });
    }
    {
        let (w, shown, reader) = (w.clone(), shown.clone(), reader.clone());
        open.connect_clicked(move |b| Viewer::open(b, &w, &shown, at, &reader));
    }
    if OPEN_AT.get() == Some(at) {
        OPEN_AT.set(None);
        let open = open.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
            open.emit_clicked()
        });
    }
    for (b, saves) in [(copy, false), (save, true)] {
        let (w, f, reader) = (w.clone(), f.clone(), reader.clone());
        b.connect_clicked(move |b| {
            let Some(read) = reader(&f) else { return };
            let (w, b, name) = (w.clone(), b.clone(), f.name.clone());
            b.set_sensitive(false);
            glib::spawn_future_local(async move {
                let read = gio::spawn_blocking(read)
                    .await
                    .unwrap_or(Err(String::new()));
                b.set_sensitive(true);
                match read {
                    Ok(bytes) if saves => save_as(&b, &w, &name, bytes).await,
                    Ok(bytes) => copy_photo(&b, bytes).await,
                    Err(why) => b.set_tooltip_text(Some(&why)),
                }
            });
        });
    }
    let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
    v.append(&o);
    let caption = one_line(&f.name, 12, 400, &["tafs-dim"]);
    caption.set_xalign(0.0);
    caption.set_max_width_chars(1);
    v.append(&caption);
    // Its own width, never the thread's.
    v.set_hexpand(false);
    v.set_halign(gtk::Align::End);
    v
}

/// Download: where the person says, readable by them alone.
async fn save_as(from: &gtk::Button, w: &WordBook, name: &str, bytes: Vec<u8>) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title(&w.line("files.download").unwrap_or_default());
    dialog.set_initial_name(Some(name));
    let window = from.root().and_downcast::<gtk::Window>();
    let Ok(file) = dialog.save_future(window.as_ref()).await else {
        return;
    };
    let Some(path) = file.path() else { return };
    let written = gio::spawn_blocking(move || crate::widgets::write_private(&path, &bytes)).await;
    let said = if matches!(written, Ok(Ok(()))) {
        w.line("files.saved").unwrap_or_default()
    } else {
        crate::files::not_saved(w)
    };
    from.set_tooltip_text(Some(&said));
    from.trigger_tooltip_query();
}

/// Copy: the photo itself, for a mail or a chat to take.
async fn copy_photo(from: &gtk::Button, bytes: Vec<u8>) {
    let whole =
        gio::spawn_blocking(move || crate::pictures::decode(&bytes, f64::INFINITY, f64::INFINITY))
            .await
            .ok()
            .flatten();
    if let Some(p) = whole {
        from.clipboard().set_texture(&p.texture());
    }
}

/// Takes a photo picked and not sent yet out of its message.
type Remove = Rc<dyn Fn(&Attachment)>;

/// The photos the viewer goes through, and what's said under them.
pub struct Shown {
    pub files: Vec<Attachment>,
    pub sent: String,
    /// Remove, for a photo picked and not sent yet: it has neither Copy nor Download.
    pub remove: Option<Remove>,
}

/// One photo opened over the window.
pub struct Viewer {
    w: Rc<WordBook>,
    shown: Rc<Shown>,
    reader: Reader,
    at: Cell<usize>,
    zoom: Cell<Zoom>,
    layer: gtk::Overlay,
    root: gtk::Overlay,
    scroller: gtk::ScrolledWindow,
    picture: gtk::Picture,
    said: gtk::Label,
    zoomed: gtk::Label,
    /// Zoom's choices, in `Zoom::ALL`'s order.
    choices: gtk::Box,
    before: gtk::Button,
    after: gtk::Button,
    /// The one on screen, whole, once it's read.
    bytes: RefCell<Option<Rc<Vec<u8>>>>,
    size: Cell<(i32, i32)>,
    opener: glib::WeakRef<gtk::Widget>,
}

impl Viewer {
    pub fn open(
        from: &impl IsA<gtk::Widget>,
        w: &Rc<WordBook>,
        shown: &Rc<Shown>,
        at: usize,
        reader: &Reader,
    ) {
        let Some(layer) = layer_of(from) else { return };
        let l = |k: &str| w.line(k).unwrap_or_default();
        let root = gtk::Overlay::new();
        root.add_css_class("tafs-photo-open");
        root.set_widget_name("photo.open");
        let picture = gtk::Picture::new();
        picture.set_halign(gtk::Align::Center);
        picture.set_valign(gtk::Align::Center);
        picture.set_can_shrink(true);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_child(Some(&picture));
        scroller.set_margin_top(64);
        scroller.set_margin_bottom(56);
        scroller.set_margin_start(64);
        scroller.set_margin_end(64);
        root.set_child(Some(&scroller));

        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        tools.set_halign(gtk::Align::End);
        tools.set_valign(gtk::Align::Start);
        tools.set_margin_top(12);
        tools.set_margin_end(12);
        let zoomed = gtk::Label::new(None);
        let zoom = gtk::Button::new();
        let named = gtk::Box::new(gtk::Orientation::Horizontal, 5);
        named.append(&zoomed);
        named.append(&symbol("pan-down-symbolic", 12));
        zoom.set_child(Some(&named));
        zoom.add_css_class("tafs-photo-act");
        zoom.set_widget_name("photo.zoom");
        zoom.set_tooltip_text(Some(&l("attachment.zoom")));
        let save = act(
            "tafs-download-symbolic",
            &l("files.download"),
            "photo.download",
        );
        let other = if shown.remove.is_some() {
            act(
                "tafs-minus-circle-fill-symbolic",
                &l("setup.remove"),
                "photo.remove",
            )
        } else {
            act("tafs-copy-symbolic", &l("common.copy"), "photo.copy")
        };
        let close = act("window-close-symbolic", &l("common.close"), "photo.close");
        tools.append(&zoom);
        // One not sent yet is still the person's own file: nothing to download.
        save.set_visible(shown.remove.is_none());
        tools.append(&save);
        tools.append(&other);
        tools.append(&close);
        root.add_overlay(&tools);
        // Zoom's choices are drawn here and not in a popover: on a desktop with no window effects, a popover has black edges.
        let choices = gtk::Box::new(gtk::Orientation::Vertical, 0);
        choices.add_css_class("tafs-photo-choices");
        choices.set_halign(gtk::Align::End);
        choices.set_valign(gtk::Align::Start);
        choices.set_margin_top(50);
        choices.set_margin_end(144);
        choices.set_visible(false);
        root.add_overlay(&choices);

        let said = one_line("", 13, 400, &["tafs-photo-said"]);
        said.set_halign(gtk::Align::Center);
        said.set_valign(gtk::Align::End);
        said.set_margin_bottom(18);
        root.add_overlay(&said);
        let arrow = |icon: &str, name: &str, id: &str, side: gtk::Align| {
            let b = act(icon, &l(name), id);
            b.add_css_class("round");
            b.set_halign(side);
            b.set_valign(gtk::Align::Center);
            b.set_margin_start(14);
            b.set_margin_end(14);
            root.add_overlay(&b);
            b
        };
        let before = arrow(
            "go-previous-symbolic",
            "attachment.previous_photo",
            "photo.previous",
            gtk::Align::Start,
        );
        let after = arrow(
            "go-next-symbolic",
            "attachment.next_photo",
            "photo.next",
            gtk::Align::End,
        );

        let v = Rc::new(Viewer {
            w: w.clone(),
            shown: shown.clone(),
            reader: reader.clone(),
            at: Cell::new(at),
            zoom: Cell::default(),
            layer: layer.clone(),
            root: root.clone(),
            scroller,
            picture,
            said,
            zoomed,
            choices,
            before: before.clone(),
            after: after.clone(),
            bytes: RefCell::default(),
            size: Cell::new((0, 0)),
            opener: from.as_ref().downgrade(),
        });
        v.fill_choices();
        for (b, next) in [(before, false), (after, true)] {
            let v = Rc::downgrade(&v);
            b.connect_clicked(move |_| {
                if let Some(v) = v.upgrade() {
                    v.go(next);
                }
            });
        }
        let on = |b: &gtk::Button, f: fn(&Rc<Viewer>, &gtk::Button)| {
            let v = Rc::downgrade(&v);
            b.connect_clicked(move |b| {
                if let Some(v) = v.upgrade() {
                    f(&v, b);
                }
            });
        };
        on(&close, |v, _| v.close());
        on(&zoom, |v, _| {
            v.choices.set_visible(!v.choices.is_visible());
            if v.choices.is_visible() {
                v.choices.child_focus(gtk::DirectionType::TabForward);
            }
        });
        on(&save, |v, b| {
            let Some(bytes) = v.bytes.borrow().clone() else {
                return;
            };
            let (w, b, name) = (v.w.clone(), b.clone(), v.file().name);
            glib::spawn_future_local(async move { save_as(&b, &w, &name, (*bytes).clone()).await });
        });
        on(&other, |v, b| {
            if let Some(remove) = &v.shown.remove {
                remove(&v.file());
                v.close();
            } else if let Some(t) = v.picture.paintable().and_downcast::<gdk::Texture>() {
                b.clipboard().set_texture(&t);
            }
        });

        // The arrows and Escape, wherever the focus is in it; Tab never leaves it for what's behind.
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        {
            // The one strong hold on the viewer: it goes with the widget.
            let v = v.clone();
            keys.connect_key_pressed(move |_, key, _, _| {
                match key {
                    gdk::Key::Escape if v.choices.is_visible() => v.choices.set_visible(false),
                    gdk::Key::Escape => v.close(),
                    gdk::Key::Left => v.go(false),
                    gdk::Key::Right => v.go(true),
                    _ => return glib::Propagation::Proceed,
                }
                glib::Propagation::Stop
            });
        }
        root.add_controller(keys);
        // Held and dragged, a photo larger than the window moves under the pointer.
        let drag = gtk::GestureDrag::new();
        {
            let (v, from) = (Rc::downgrade(&v), Rc::new(Cell::new((0.0, 0.0))));
            let (at, start) = (v.clone(), from.clone());
            drag.connect_drag_begin(move |_, _, _| {
                if let Some(v) = at.upgrade() {
                    start.set((
                        v.scroller.hadjustment().value(),
                        v.scroller.vadjustment().value(),
                    ));
                }
            });
            drag.connect_drag_update(move |_, x, y| {
                if let Some(v) = v.upgrade() {
                    let (h, w) = from.get();
                    v.scroller.hadjustment().set_value(h - x);
                    v.scroller.vadjustment().set_value(w - y);
                }
            });
        }
        v.picture.add_controller(drag);
        let click = gtk::GestureClick::new();
        {
            let v = Rc::downgrade(&v);
            click.connect_released(move |_, _, x, y| {
                let Some(v) = v.upgrade() else { return };
                let on = v.root.pick(x, y, gtk::PickFlags::DEFAULT);
                let photo: &gtk::Widget = v.picture.upcast_ref();
                // On the photo or a button it's theirs; anywhere else is outside it.
                let theirs = on.is_some_and(|w| {
                    &w == photo
                        || w.is::<gtk::Button>()
                        || w.ancestor(gtk::Button::static_type()).is_some()
                        || w.ancestor(gtk::Scrollbar::static_type()).is_some()
                });
                if v.choices.is_visible() {
                    v.choices.set_visible(false);
                } else if !theirs {
                    v.close();
                }
            });
        }
        root.add_controller(click);
        {
            // Fit follows the window's size.
            let v = Rc::downgrade(&v);
            let last = Cell::new((0, 0));
            root.add_tick_callback(move |r, _| {
                let Some(v) = v.upgrade() else {
                    return glib::ControlFlow::Break;
                };
                if last.replace((r.width(), r.height())) != (r.width(), r.height()) {
                    v.fit();
                }
                glib::ControlFlow::Continue
            });
        }
        if let Some(behind) = layer.child() {
            behind.set_can_focus(false);
        }
        layer.add_overlay(&root);
        close.grab_focus();
        v.show();
    }

    fn file(&self) -> Attachment {
        self.shown.files[self.at.get()].clone()
    }

    fn zoom_name(&self, z: Zoom) -> String {
        match z {
            Zoom::Fit => self.w.line("attachment.zoom_fit").unwrap_or_default(),
            Zoom::Actual => self.w.line("attachment.zoom_actual").unwrap_or_default(),
            Zoom::Double => "200%".into(),
        }
    }

    fn fill_choices(self: &Rc<Self>) {
        for z in Zoom::ALL {
            let b = gtk::ToggleButton::with_label(&self.zoom_name(z));
            b.set_widget_name("photo.zoom-choice");
            let v = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(v) = v.upgrade() {
                    v.choices.set_visible(false);
                    v.zoom.set(z);
                    v.fit();
                }
            });
            self.choices.append(&b);
        }
    }

    fn go(self: &Rc<Self>, next: bool) {
        if let Some(to) = photos::beside(self.at.get(), self.shown.files.len(), next) {
            self.at.set(to);
            self.show();
        }
    }

    /// The photo at `at`: its small picture at once where there's one, then itself.
    fn show(self: &Rc<Self>) {
        let (f, at, of) = (self.file(), self.at.get(), self.shown.files.len());
        self.zoom.set(Zoom::Fit);
        self.bytes.replace(None);
        self.size.set((0, 0));
        self.before
            .set_visible(photos::beside(at, of, false).is_some());
        self.after
            .set_visible(photos::beside(at, of, true).is_some());
        let sent = &self.shown.sent;
        self.said.set_label(&if sent.is_empty() {
            f.name.clone()
        } else {
            format!("{} · {sent}", f.name)
        });
        self.picture.set_alternative_text(Some(&f.name));
        self.picture.set_paintable(None::<&gdk::Paintable>);
        self.fit();
        let Some(read) = (self.reader)(&f) else {
            return;
        };
        let me = Rc::downgrade(self);
        glib::spawn_future_local(async move {
            let read = gio::spawn_blocking(move || {
                read().map(|b| {
                    let p = crate::pictures::decode(&b, f64::INFINITY, f64::INFINITY);
                    (b, p)
                })
            })
            .await
            .unwrap_or(Err(String::new()));
            // Another one is on screen by now, or none.
            let Some(v) = me.upgrade().filter(|v| v.at.get() == at) else {
                return;
            };
            let could_not = v.w.line("chat.file.could_not_open").unwrap_or_default();
            match read {
                Ok((bytes, Some(p))) => {
                    let t = p.texture();
                    v.size.set((t.width(), t.height()));
                    v.picture.set_paintable(Some(&t));
                    v.bytes.replace(Some(Rc::new(bytes)));
                    v.fit();
                }
                Ok((_, None)) => v.said.set_label(&could_not),
                Err(why) => v
                    .said
                    .set_label(if why.is_empty() { &could_not } else { &why }),
            }
        });
    }

    /// Draws it at its Zoom, in the room there is now.
    fn fit(&self) {
        self.zoomed.set_label(&self.zoom_name(self.zoom.get()));
        let mut choice = self.choices.first_child();
        for z in Zoom::ALL {
            if let Some(b) = choice.take() {
                choice = b.next_sibling();
                if let Ok(b) = b.downcast::<gtk::ToggleButton>() {
                    b.set_active(z == self.zoom.get());
                }
            }
        }
        let (w, h) = self.size.get();
        if w == 0 {
            return;
        }
        let room = (
            f64::from(self.root.width() - 130),
            f64::from(self.root.height() - 122),
        );
        let (w, h) = self.zoom.get().size(w, h, room, self.root.scale_factor());
        self.picture.set_size_request(w, h);
        let bars = if self.zoom.get() == Zoom::Fit {
            gtk::PolicyType::Never
        } else {
            gtk::PolicyType::Automatic
        };
        self.scroller.set_policy(bars, bars);
        // Larger than the window, it opens on its middle: once it's laid out at that size.
        let scroller = self.scroller.clone();
        glib::timeout_add_local_once(std::time::Duration::from_millis(60), move || {
            for a in [scroller.hadjustment(), scroller.vadjustment()] {
                a.set_value((a.upper() - a.page_size()) / 2.0);
            }
        });
    }

    fn close(&self) {
        if self.root.parent().is_none() {
            return;
        }
        if let Some(behind) = self.layer.child() {
            behind.set_can_focus(true);
        }
        self.layer.remove_overlay(&self.root);
        // The focus goes back to the picture it was opened from.
        if let Some(from) = self.opener.upgrade() {
            from.grab_focus();
        }
    }
}
