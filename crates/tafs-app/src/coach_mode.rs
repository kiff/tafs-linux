//! Coach mode (`CoachMode.swift` › `CoachPanel`, `CoachView`): Coach's conversation slides in
//! from the right over whatever is open, which stays in view behind a light shade. It opens at a
//! third of the window, or the width the person last chose (`tafs-core/src/coach_mode.rs`): its
//! left edge drags it wider, up to full screen, and back; dragged past its narrowest, it closes,
//! as a click outside it, Escape or Back do. ⤢ makes it full screen and brings it back to the
//! width it had. Closing it never ends a conversation: the sidebar's Coach opens it again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use tafs_core::coach_mode::Width;
use tafs_core::words::WordBook;

thread_local! {
    /// A screenshot opens Coach mode full screen, keeping nothing.
    pub static START_FULL: Cell<bool> = const { Cell::new(false) };
}

/// What makes Coach's page with the panel's title row.
pub type MakePage = Rc<dyn Fn(Chrome) -> gtk::Widget>;

/// What the panel's title row holds besides Coach's own: Back, and ⤢ with the state it's in.
pub struct Chrome {
    pub close: Rc<dyn Fn()>,
    pub toggle_full: Rc<dyn Fn()>,
    /// The state as it is now: the page stays while ⤢ changes it, with its chat and what's on its way.
    pub full: Rc<dyn Fn() -> bool>,
    /// ⤢ drawn again in its new state, by whoever made the button.
    pub on_full: OnFull,
}

/// What draws ⤢ again.
pub type OnFull = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// The shade, the panel over the window, and what makes a new conversation page in it.
pub struct CoachMode {
    overlay: gtk::Overlay,
    scrim: gtk::Box,
    panel: gtk::Box,
    slot: gtk::Box,
    width: Cell<Width>,
    /// How far the edge is being dragged, while it is.
    drag: Cell<f64>,
    /// Makes Coach's page, with the panel's title row.
    make: RefCell<Option<MakePage>>,
    /// Coach's name, for its page in the panel's navigation.
    title: String,
    on_full: OnFull,
    /// How far the panel is slid out to the right, 0 in place to 1 out of sight: it slides in
    /// and out (`.move(edge: .trailing)`) while the shade fades with it.
    slide: Cell<f64>,
    /// ⤢'s change of width under way: the width it left, in pixels, and how far it has come (0 to
    /// 1) to the width chosen.
    morph: Cell<Option<(f64, f64)>>,
    /// The slide or ⤢ animation running, so a new one takes over from where it is.
    moving: RefCell<Option<adw::TimedAnimation>>,
    /// What had the keyboard as the panel opened: it has it again once the panel closes.
    before: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
}

/// The iPad's `.easeOut(duration: 0.22)` for the slide, the shade and ⤢.
const MOVE_MS: u32 = 220;

impl CoachMode {
    /// Over `under`, the window's screens: the returned overlay takes its place.
    pub fn new(w: &WordBook, under: &impl IsA<gtk::Widget>) -> Rc<CoachMode> {
        let overlay = gtk::Overlay::new();
        overlay.set_child(Some(under));
        let scrim = gtk::Box::new(gtk::Orientation::Vertical, 0);
        scrim.add_css_class("tafs-scrim");
        scrim.set_visible(false);
        scrim.set_accessible_role(gtk::AccessibleRole::Button);
        scrim.update_property(&[gtk::accessible::Property::Label(
            &w.line("coach.close_coach_mode").unwrap_or_default(),
        )]);
        overlay.add_overlay(&scrim);
        let panel = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        panel.add_css_class("tafs-coach-mode");
        panel.set_visible(false);
        crate::widgets::ground(&panel);
        let handle = gtk::Box::new(gtk::Orientation::Vertical, 0);
        handle.set_size_request(16, -1);
        handle.set_widget_name("coach.width");
        handle.set_cursor_from_name(Some("col-resize"));
        handle.set_accessible_role(gtk::AccessibleRole::Separator);
        handle.update_property(&[
            gtk::accessible::Property::Label(&w.line("coach.coach_mode_width").unwrap_or_default()),
            gtk::accessible::Property::Description(
                &w.line("coach.drag_make_wider_narrower").unwrap_or_default(),
            ),
        ]);
        let capsule = gtk::Box::new(gtk::Orientation::Vertical, 0);
        capsule.add_css_class("tafs-handle");
        capsule.set_size_request(5, 44);
        capsule.set_halign(gtk::Align::Center);
        capsule.set_valign(gtk::Align::Center);
        capsule.set_vexpand(true);
        handle.append(&capsule);
        panel.append(&handle);
        let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
        slot.set_hexpand(true);
        panel.append(&slot);
        overlay.add_overlay(&panel);
        let mode = Rc::new(CoachMode {
            overlay: overlay.clone(),
            scrim: scrim.clone(),
            panel: panel.clone(),
            slot,
            width: Cell::new(if START_FULL.with(Cell::get) {
                Width {
                    full: true,
                    ..Width::default()
                }
            } else {
                crate::store::coach_width()
            }),
            drag: Cell::new(0.0),
            make: RefCell::new(None),
            title: w.line("coach.title").unwrap_or_default(),
            on_full: OnFull::default(),
            slide: Cell::new(0.0),
            morph: Cell::new(None),
            moving: RefCell::new(None),
            before: RefCell::new(None),
        });
        {
            let m = Rc::downgrade(&mode);
            overlay.connect_map(move |_| {
                if let Some(m) = m.upgrade().filter(|m| m.is_open() && !m.closing()) {
                    m.leave_the_page();
                }
            });
        }
        {
            // The panel at the window's right, its width as chosen; the shade over all of it.
            let m = Rc::downgrade(&mode);
            overlay.connect_get_child_position(move |o, child| {
                let m = m.upgrade()?;
                let (w, h) = (o.width(), o.height());
                if child == m.panel.upcast_ref::<gtk::Widget>() {
                    let chosen = m.width.get().on(f64::from(w), m.drag.get());
                    // ⤢ under way: from the width it left to the one chosen.
                    let now = match m.morph.get() {
                        Some((from, p)) => from + (chosen - from) * p,
                        None => chosen,
                    };
                    let width = (now.round() as i32).clamp(1, w.max(1));
                    let out = (f64::from(width) * m.slide.get()).round() as i32;
                    return Some(gtk::gdk::Rectangle::new(w - width + out, 0, width, h));
                }
                Some(gtk::gdk::Rectangle::new(0, 0, w, h))
            });
        }
        {
            let m = Rc::downgrade(&mode);
            let click = gtk::GestureClick::new();
            click.connect_released(move |_, _, _, _| {
                if let Some(m) = m.upgrade() {
                    if !m.width.get().full {
                        m.close();
                    }
                }
            });
            scrim.add_controller(click);
        }
        {
            let drag = gtk::GestureDrag::new();
            let m = Rc::downgrade(&mode);
            drag.connect_drag_update(move |_, dx, _| {
                if let Some(m) = m.upgrade() {
                    m.drag.set(dx);
                    m.overlay.queue_allocate();
                }
            });
            let m = Rc::downgrade(&mode);
            drag.connect_drag_end(move |_, dx, _| {
                let Some(m) = m.upgrade() else { return };
                m.drag.set(0.0);
                let screen = f64::from(m.overlay.width());
                match m.width.get().dragged(screen, dx) {
                    None => m.close(),
                    Some(chosen) => m.keep(chosen),
                }
            });
            handle.add_controller(drag);
        }
        {
            // A swipe of the conversation to the right, by touch, closes it (`CoachPanel`). Taken
            // from the conversation's scroll only once it's clearly across.
            let swipe = gtk::GestureDrag::new();
            swipe.set_touch_only(true);
            swipe.set_propagation_phase(gtk::PropagationPhase::Capture);
            swipe.connect_drag_update(|g, dx, dy| {
                if tafs_core::coach_mode::swiping(dx, dy) {
                    g.set_state(gtk::EventSequenceState::Claimed);
                }
            });
            let m = Rc::downgrade(&mode);
            swipe.connect_drag_end(move |_, dx, dy| {
                if tafs_core::coach_mode::swipe_closes(dx, dy) {
                    if let Some(m) = m.upgrade() {
                        m.close();
                    }
                }
            });
            mode.slot.add_controller(swipe);
        }
        {
            let keys = gtk::EventControllerKey::new();
            let m = Rc::downgrade(&mode);
            keys.connect_key_pressed(move |_, key, _, _| {
                if key == gtk::gdk::Key::Escape {
                    if let Some(m) = m.upgrade() {
                        m.close();
                        return glib::Propagation::Stop;
                    }
                }
                glib::Propagation::Proceed
            });
            panel.add_controller(keys);
        }
        mode
    }

    /// The overlay, in the window's content.
    pub fn widget(&self) -> gtk::Widget {
        self.overlay.clone().upcast()
    }

    /// What makes Coach's page each time the panel opens.
    pub fn set_page(&self, make: MakePage) {
        *self.make.borrow_mut() = Some(make);
    }

    pub fn is_open(&self) -> bool {
        self.panel.is_visible()
    }

    fn keep(&self, width: Width) {
        self.width.set(width);
        crate::store::set_coach_width(&width);
        self.scrim.set_opacity(if width.full { 0.0 } else { 1.0 });
        self.overlay.queue_allocate();
        let drawn = self.on_full.borrow().clone();
        if let Some(drawn) = drawn {
            drawn();
        }
    }

    /// Opens Coach over what's on screen, its conversation read anew, sliding in from the right
    /// as the shade fades in; open already, it stays (closing, it comes back from where it is).
    pub fn open(self: &Rc<Self>) {
        if self.is_open() && !self.closing() {
            return;
        }
        if !self.is_open() {
            self.fill();
            self.slide.set(1.0);
        }
        self.closing_now(false);
        self.scrim.set_visible(true);
        self.panel.set_visible(true);
        // Opened before its window is there, as at a start on Coach's page, it's done once it is (`new`).
        if self.overlay.root().is_some() {
            self.leave_the_page();
        }
        self.slide_to(0.0, |m| m.keyboard_in());
    }

    /// In place, and laid out: the keyboard is in the panel, unless what opened it put it somewhere there already.
    fn keyboard_in(&self) {
        let there = self.overlay.root().is_some() && self.panel.is_mapped();
        if there && self.is_open() && !self.closing() && !self.has_keyboard(&self.panel) {
            self.panel.child_focus(gtk::DirectionType::TabForward);
        }
    }

    /// Whether the keyboard is somewhere in `inside`.
    fn has_keyboard(&self, inside: &impl IsA<gtk::Widget>) -> bool {
        let at = self.overlay.root().and_then(|r| r.focus());
        at.is_some_and(|f| f.is_ancestor(inside))
    }

    /// The page behind the shade takes no click, so the keyboard doesn't reach it either: Tab went through all of it first,
    /// unseen, and Enter pressed what it stood on.
    fn leave_the_page(&self) {
        let Some(under) = self.overlay.child() else {
            return;
        };
        if self.has_keyboard(&under) {
            let root = self.overlay.root();
            let at = root.as_ref().and_then(|r| r.focus());
            *self.before.borrow_mut() = at.map(|f| f.downgrade());
            if let Some(root) = root {
                root.set_focus(None::<&gtk::Widget>);
            }
        }
        under.set_can_focus(false);
    }

    /// The panel goes: the page has the keyboard again, where it had it.
    fn back_to_the_page(&self) {
        if let Some(under) = self.overlay.child() {
            under.set_can_focus(true);
        }
        let before = self.before.borrow_mut().take();
        if let Some(b) = before.and_then(|b| b.upgrade()).filter(|b| b.is_mapped()) {
            b.grab_focus();
        }
    }

    /// Slides the panel to `to` (0 in place, 1 out of sight) from where it is, the shade with
    /// it, then `done`. With the desktop's animations off, at once.
    fn slide_to(self: &Rc<Self>, to: f64, done: impl Fn(&Rc<CoachMode>) + 'static) {
        if let Some(a) = self.moving.borrow_mut().take() {
            a.pause();
        }
        let weak = Rc::downgrade(self);
        let target = adw::CallbackAnimationTarget::new(move |v| {
            if let Some(m) = weak.upgrade() {
                m.slide.set(v);
                let shade = if m.width.get().full { 0.0 } else { 1.0 - v };
                m.scrim.set_opacity(shade);
                m.overlay.queue_allocate();
            }
        });
        let a = adw::TimedAnimation::new(&self.overlay, self.slide.get(), to, MOVE_MS, target);
        a.set_easing(adw::Easing::EaseOutCubic);
        let weak = Rc::downgrade(self);
        a.connect_done(move |_| {
            if let Some(m) = weak.upgrade() {
                m.moving.borrow_mut().take();
                done(&m);
            }
        });
        *self.moving.borrow_mut() = Some(a.clone());
        a.play();
    }

    /// ⤢: the width chosen, reached from the width it had over the iPad's 0.22 s.
    fn grow_to(self: &Rc<Self>, chosen: Width) {
        let from = f64::from(self.panel.width());
        self.keep(chosen);
        if let Some(a) = self.moving.borrow_mut().take() {
            a.pause();
        }
        self.morph.set(Some((from, 0.0)));
        let weak = Rc::downgrade(self);
        let target = adw::CallbackAnimationTarget::new(move |v| {
            if let Some(m) = weak.upgrade() {
                m.morph.set(Some((from, v)));
                m.overlay.queue_allocate();
            }
        });
        let a = adw::TimedAnimation::new(&self.overlay, 0.0, 1.0, MOVE_MS, target);
        a.set_easing(adw::Easing::EaseOutCubic);
        let weak = Rc::downgrade(self);
        a.connect_done(move |_| {
            if let Some(m) = weak.upgrade() {
                m.moving.borrow_mut().take();
                m.morph.set(None);
                m.overlay.queue_allocate();
            }
        });
        *self.moving.borrow_mut() = Some(a.clone());
        a.play();
    }

    fn closing(&self) -> bool {
        self.panel.has_css_class("closing")
    }

    fn closing_now(&self, closing: bool) {
        if closing {
            self.panel.add_css_class("closing");
        } else {
            self.panel.remove_css_class("closing");
        }
    }

    /// Coach mode opened from elsewhere (a job handed over, a setup to finish): its page drawn
    /// again even when it's open already, so it shows what was asked.
    pub fn open_afresh(self: &Rc<Self>) {
        if self.is_open() {
            self.fill();
        }
        // Closing meanwhile: it comes back.
        self.open();
    }

    /// Coach's page, in the panel's own navigation: a screen Coach opens (a new version's
    /// Versions) is pushed there, with Back, as the iPad's.
    fn fill(self: &Rc<Self>) {
        while let Some(c) = self.slot.first_child() {
            self.slot.remove(&c);
        }
        let Some(page) = self.page() else {
            return;
        };
        let nav = adw::NavigationView::new();
        nav.set_widget_name(COACH_NAV);
        nav.add(&adw::NavigationPage::new(&page, &self.title));
        nav.set_hexpand(true);
        self.slot.append(&nav);
    }

    /// Coach's page, with the panel's title row: Back, and ⤢ in the state the panel is in.
    fn page(self: &Rc<Self>) -> Option<gtk::Widget> {
        let make = self.make.borrow().clone()?;
        let (close, toggle, now) = (
            Rc::downgrade(self),
            Rc::downgrade(self),
            Rc::downgrade(self),
        );
        let page = make(Chrome {
            close: Rc::new(move || {
                if let Some(m) = close.upgrade() {
                    m.close();
                }
            }),
            toggle_full: Rc::new(move || {
                if let Some(m) = toggle.upgrade() {
                    m.grow_to(m.width.get().toggled());
                }
            }),
            full: Rc::new(move || now.upgrade().is_some_and(|m| m.width.get().full)),
            on_full: self.on_full.clone(),
        });
        Some(page)
    }

    /// Closes it, sliding out to the right as the shade fades: the conversation stays where it
    /// is at tafs cloud, and its page goes once it's out of sight, so its reads stop.
    pub fn close(self: &Rc<Self>) {
        if !self.is_open() || self.closing() {
            return;
        }
        self.closing_now(true);
        self.back_to_the_page();
        self.slide_to(1.0, |m| {
            if !m.closing() {
                return;
            }
            m.closing_now(false);
            m.scrim.set_visible(false);
            m.panel.set_visible(false);
            while let Some(c) = m.slot.first_child() {
                m.slot.remove(&c);
            }
        });
    }
}

/// The name of Coach's panel's navigation.
const COACH_NAV: &str = "coach-nav";

/// The navigation of Coach's panel `w` is in, if it's in one: where Coach's screens push.
pub fn coach_nav(w: &impl IsA<gtk::Widget>) -> Option<adw::NavigationView> {
    w.ancestor(adw::NavigationView::static_type())
        .and_downcast::<adw::NavigationView>()
        .filter(|n| n.widget_name() == COACH_NAV)
}

/// The title row's leading buttons, in the iPad's order: ⤢ (full screen, or back to its width),
/// then Back.
pub fn chrome_buttons(w: &WordBook, chrome: &Chrome) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    b.set_margin_start(10);
    b.set_valign(gtk::Align::Center);
    let back = gtk::Button::new();
    back.add_css_class("tafs-bar-icon");
    back.add_css_class("tafs-coach-tint");
    back.set_child(Some(&crate::widgets::symbol("go-previous-symbolic", 18)));
    let label = w.line("common.back").unwrap_or_default();
    back.set_tooltip_text(Some(&label));
    back.update_property(&[gtk::accessible::Property::Label(&label)]);
    back.set_widget_name("coach.back");
    let close = chrome.close.clone();
    back.connect_clicked(move |_| close());
    let full = gtk::Button::new();
    full.add_css_class("tafs-bar-icon");
    full.add_css_class("tafs-coach-tint");
    full.set_widget_name("coach.full");
    let state: Rc<dyn Fn()> = {
        let (button, now) = (full.downgrade(), chrome.full.clone());
        let [back, whole] =
            ["coach.back_width", "coach.full_screen"].map(|key| w.line(key).unwrap_or_default());
        Rc::new(move || {
            let Some(b) = button.upgrade() else { return };
            let (icon, label) = if now() {
                ("view-restore-symbolic", &back)
            } else {
                ("view-fullscreen-symbolic", &whole)
            };
            b.set_child(Some(&crate::widgets::symbol(icon, 16)));
            b.set_tooltip_text(Some(label));
            b.update_property(&[gtk::accessible::Property::Label(label)]);
        })
    };
    state();
    *chrome.on_full.borrow_mut() = Some(state);
    let toggle = chrome.toggle_full.clone();
    full.connect_clicked(move |_| toggle());
    b.append(&full);
    b.append(&back);
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: with Coach open, Tab goes through the shaded page behind it, unseen, and Enter presses what it stands on there.
    /// Seen by hand on v1.2.46.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn with_coach_open_the_keyboard_is_in_its_panel_alone() {
        let w = WordBook::load(&WordBook::default_root(), "en").expect("words");
        let named = |s: &str| {
            let b = gtk::Button::with_label(s);
            b.set_widget_name(s);
            b
        };
        let page = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let (first, second) = (named("page 1"), named("page 2"));
        page.append(&first);
        page.append(&second);
        let mode = CoachMode::new(&w, &page);
        mode.set_page(Rc::new(move |_| {
            let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
            for s in ["coach 1", "coach 2"] {
                let c = gtk::Button::with_label(s);
                c.set_widget_name(s);
                b.append(&c);
            }
            b.upcast()
        }));
        let window = gtk::Window::new();
        window.set_default_size(900, 600);
        window.set_child(Some(&mode.widget()));
        window.present();
        let until = |what: &str, there: &dyn Fn() -> bool| {
            let from = std::time::Instant::now();
            while from.elapsed().as_secs() < 5 && !there() {
                glib::MainContext::default().iteration(false);
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert!(there(), "{what}");
        };
        let at = || {
            let on = gtk::prelude::RootExt::focus(&window);
            on.map(|b| b.widget_name().to_string()).unwrap_or_default()
        };
        until("laid out", &|| second.width() > 0);
        assert!(second.grab_focus());
        mode.open();
        assert!(!at().starts_with("page"), "left at once: {}", at());
        until("in the panel", &|| at().starts_with("coach"));
        for _ in 0..6 {
            window.child_focus(gtk::DirectionType::TabForward);
            assert!(!at().starts_with("page"), "Tab went behind the panel");
        }
        // Closed, the keyboard is where it was, and goes through the page again.
        mode.close();
        assert_eq!(at(), "page 2");
        until("closed", &|| !mode.is_open());
        window.child_focus(gtk::DirectionType::TabBackward);
        assert_eq!(at(), "page 1");
        window.close();
    }

    /// Attack: a first message is sent, and Coach put in the whole window three seconds later: the page was built anew for the
    /// button's sake, asked for the newest chat it knew, and an older one stood in the new one's place. Seen by hand on v1.2.38.
    #[test]
    fn the_page_stays_when_its_width_changes() {
        let this = include_str!("coach_mode.rs");
        let this = &this[..this.find("\nmod tests {").unwrap()];
        let toggle = &this[this.find("toggle_full: Rc::new(move || {").unwrap()..];
        let toggle = &toggle[..toggle.find("}),").unwrap()];
        assert!(toggle.contains("m.grow_to(") && !toggle.contains("fill"));
        assert!(this.contains("Some(chosen) => m.keep(chosen),"));
        // Built where Coach is opened, and nowhere else.
        assert_eq!(this.matches("self.fill();").count(), 2);
    }

    /// Alone, with a display: GTK takes the main loop that other tests wait on.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn the_button_says_which_way_it_goes() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let full = Rc::new(Cell::new(false));
        let now = full.clone();
        let chrome = Chrome {
            close: Rc::new(|| {}),
            toggle_full: Rc::new(|| {}),
            full: Rc::new(move || now.get()),
            on_full: OnFull::default(),
        };
        let buttons = chrome_buttons(&w, &chrome);
        let says = || {
            buttons
                .first_child()
                .unwrap()
                .tooltip_text()
                .unwrap()
                .to_string()
        };
        assert_eq!(says(), w.line("coach.full_screen").unwrap());
        full.set(true);
        let drawn = chrome.on_full.borrow().clone().unwrap();
        drawn();
        assert_eq!(says(), w.line("coach.back_width").unwrap());
    }
}
