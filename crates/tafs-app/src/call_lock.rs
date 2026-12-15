//! A call ends when the screen locks (`tafs_core::call_lock`): while a call is on, the app listens
//! for what the desktop says on D-Bus. On the system bus, logind: this session's object, asked of
//! it as `GetSession("auto")`, and on it `Lock` and the `LockedHint` and `Active` properties, also
//! read once as they are when the watch has subscribed. On the
//! session bus, the desktop's screen saver: `ActiveChanged`. And logind's `PrepareForSleep`, on
//! its manager. Each is heard only from its own name,
//! never from another sender. A bus or a service that isn't there is left: that desktop keeps the
//! call, as before. The app's window put away or minimised ends it too (`Watch::window`). The
//! watch goes with the call: dropping it unsubscribes everything.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use tafs_core::call_lock::{
    ends, LockSignal, LOGIND, LOGIND_MANAGER, LOGIND_MANAGER_PATH, LOGIND_SESSION, PROPERTIES,
    SCREEN_SAVERS,
};

/// One call's watch. Dropped, it hears nothing more.
pub struct Watch {
    inner: Rc<Inner>,
}

struct Inner {
    on_lock: Box<dyn Fn()>,
    subs: RefCell<Vec<(gio::DBusConnection, gio::SignalSubscriptionId)>>,
    /// The window's own handlers: its `visible`, and its surface's `state`.
    window: RefCell<Vec<(glib::Object, glib::SignalHandlerId)>>,
    gone: Cell<bool>,
}

impl Watch {
    fn new(on_lock: impl Fn() + 'static) -> Self {
        Watch {
            inner: Rc::new(Inner {
                on_lock: Box::new(on_lock),
                subs: RefCell::new(Vec::new()),
                window: RefCell::new(Vec::new()),
                gone: Cell::new(false),
            }),
        }
    }

    /// Also hears `widget`'s window: put away (no longer shown) or minimised, it ends the call as a
    /// lock does (`tafs_core::call_lock::out_of_view`). Behind another app it goes on.
    pub fn window(&self, widget: &gtk::Widget) {
        let Some(native) = widget.native() else {
            return;
        };
        let heard = {
            let (inner, widget) = (Rc::downgrade(&self.inner), widget.downgrade());
            move || lock_heard(&inner, widget.upgrade().is_none_or(|w| out_of_view(&w)))
        };
        let mut window = self.inner.window.borrow_mut();
        let shown = heard.clone();
        let id = native.connect_notify_local(Some("visible"), move |_, _| shown());
        window.push((native.clone().upcast(), id));
        if let Some(surface) = native.surface() {
            let id = surface.connect_notify_local(Some("state"), move |_, _| heard());
            window.push((surface.upcast(), id));
        }
    }
}

/// Whether `widget`'s window is out of view: not shown, or minimised. A widget no longer in a
/// window is out of view too.
pub fn out_of_view(widget: &gtk::Widget) -> bool {
    let Some(native) = widget.native() else {
        return true;
    };
    let minimised = native
        .surface()
        .and_then(|s| s.downcast::<gtk::gdk::Toplevel>().ok())
        .is_some_and(|t| t.state().contains(gtk::gdk::ToplevelState::MINIMIZED));
    tafs_core::call_lock::out_of_view(minimised, native.is_visible())
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.inner.gone.set(true);
        for (bus, id) in self.inner.subs.borrow_mut().drain(..) {
            bus.signal_unsubscribe(id);
        }
        for (object, id) in self.inner.window.borrow_mut().drain(..) {
            object.disconnect(id);
        }
    }
}

/// Listens on the user's session bus and the system bus; `on_lock` runs, on the main loop, at
/// each lock while the watch lasts.
pub fn watch(on_lock: impl Fn() + 'static) -> Watch {
    let watch = Watch::new(on_lock);
    let inner = Rc::downgrade(&watch.inner);
    glib::spawn_future_local(async move {
        let session = gio::bus_get_future(gio::BusType::Session).await.ok();
        let system = gio::bus_get_future(gio::BusType::System).await.ok();
        listen(inner, session, system).await;
    });
    watch
}

/// The subscriptions, each made only while the watch is still there.
async fn listen(
    inner: Weak<Inner>,
    session: Option<gio::DBusConnection>,
    system: Option<gio::DBusConnection>,
) {
    if let Some(bus) = &session {
        for saver in SCREEN_SAVERS {
            subscribe(&inner, bus, saver, saver, "ActiveChanged", None, None);
        }
    }
    let Some(bus) = system else { return };
    // Going to sleep, said on the manager whichever session this is.
    subscribe(
        &inner,
        &bus,
        LOGIND,
        LOGIND_MANAGER,
        "PrepareForSleep",
        Some(LOGIND_MANAGER_PATH),
        None,
    );
    // This session's object: logind's signals come from it, never from `session/auto`.
    let asked = bus
        .call_future(
            Some(LOGIND),
            LOGIND_MANAGER_PATH,
            LOGIND_MANAGER,
            "GetSession",
            Some(&("auto",).to_variant()),
            Some(glib::VariantTy::new("(o)").expect("a type")),
            gio::DBusCallFlags::NONE,
            5000,
        )
        .await;
    let Some((path,)) = asked
        .ok()
        .and_then(|v| v.get::<(glib::variant::ObjectPath,)>())
    else {
        return;
    };
    let path = path.as_str();
    subscribe(
        &inner,
        &bus,
        LOGIND,
        LOGIND_SESSION,
        "Lock",
        Some(path),
        None,
    );
    subscribe(
        &inner,
        &bus,
        LOGIND,
        PROPERTIES,
        "PropertiesChanged",
        Some(path),
        Some(LOGIND_SESSION),
    );
    // A lock said before the subscriptions were in place isn't lost: the session is read once
    // now, from logind itself, and a session already locked or off the screen ends the call.
    let now = bus
        .call_future(
            Some(LOGIND),
            path,
            PROPERTIES,
            "GetAll",
            Some(&(LOGIND_SESSION,).to_variant()),
            Some(glib::VariantTy::new("(a{sv})").expect("a type")),
            gio::DBusCallFlags::NONE,
            5000,
        )
        .await;
    if let Some(signal) = now.ok().as_ref().and_then(read_now) {
        lock_heard(&inner, ends(signal));
    }
}

/// The session as logind says it is now (`GetAll`'s `(a{sv})`): its `LockedHint` and `Active`,
/// anything not a bool as not said; an answer of another shape is nothing.
fn read_now(all: &glib::Variant) -> Option<LockSignal> {
    let (props,): (std::collections::HashMap<String, glib::Variant>,) = all.get()?;
    Some(LockSignal::SessionChanged {
        locked_hint: props.get("LockedHint").and_then(|v| v.get::<bool>()),
        active: props.get("Active").and_then(|v| v.get::<bool>()),
    })
}

fn subscribe(
    inner: &Weak<Inner>,
    bus: &gio::DBusConnection,
    sender: &str,
    interface: &str,
    member: &str,
    path: Option<&str>,
    arg0: Option<&str>,
) {
    let Some(watch) = inner.upgrade().filter(|w| !w.gone.get()) else {
        return;
    };
    let heard = inner.clone();
    let id = bus.signal_subscribe(
        Some(sender),
        Some(interface),
        Some(member),
        path,
        arg0,
        gio::DBusSignalFlags::NONE,
        move |_, _, _, interface, member, params| heard_on(&heard, interface, member, params),
    );
    watch.subs.borrow_mut().push((bus.clone(), id));
}

/// A signal heard: a lock ends the call on the main loop, after this signal (ending the call drops
/// the watch), unless the watch went in between.
fn heard_on(inner: &Weak<Inner>, interface: &str, member: &str, params: &glib::Variant) {
    lock_heard(inner, read(interface, member, params).is_some_and(ends));
}

/// What ends the call does so on the main loop, after what said it (ending the call drops the
/// watch), unless the watch went in between.
fn lock_heard(inner: &Weak<Inner>, ends: bool) {
    if !ends {
        return;
    }
    let inner = inner.clone();
    glib::MainContext::ref_thread_default().spawn_local(async move {
        if let Some(w) = inner.upgrade().filter(|w| !w.gone.get()) {
            (w.on_lock)();
        }
    });
}

/// What a signal says, read only as each service says it: anything else is nothing.
fn read(interface: &str, member: &str, params: &glib::Variant) -> Option<LockSignal> {
    match (interface, member) {
        (LOGIND_SESSION, "Lock") => Some(LockSignal::SessionLock),
        (LOGIND_MANAGER, "PrepareForSleep") => params
            .get::<(bool,)>()
            .map(|(going,)| LockSignal::Sleep(going)),
        (PROPERTIES, "PropertiesChanged") => {
            let (of, changed, _): (
                String,
                std::collections::HashMap<String, glib::Variant>,
                Vec<String>,
            ) = params.get()?;
            (of == LOGIND_SESSION).then(|| LockSignal::SessionChanged {
                locked_hint: changed.get("LockedHint").and_then(|v| v.get::<bool>()),
                active: changed.get("Active").and_then(|v| v.get::<bool>()),
            })
        }
        (saver, "ActiveChanged") if SCREEN_SAVERS.contains(&saver) => params
            .get::<(bool,)>()
            .map(|(on,)| LockSignal::ScreenSaver(on)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    fn changed(pairs: &[(&str, bool)]) -> glib::Variant {
        let map: HashMap<String, glib::Variant> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_variant()))
            .collect();
        (LOGIND_SESSION, map, Vec::<String>::new()).to_variant()
    }

    #[test]
    fn the_signals_read_as_said() {
        assert_eq!(
            read(LOGIND_SESSION, "Lock", &().to_variant()),
            Some(LockSignal::SessionLock)
        );
        assert_eq!(read(LOGIND_SESSION, "Unlock", &().to_variant()), None);
        assert_eq!(
            read(LOGIND_MANAGER, "PrepareForSleep", &(true,).to_variant()),
            Some(LockSignal::Sleep(true))
        );
        assert_eq!(
            read(LOGIND_MANAGER, "PrepareForSleep", &(false,).to_variant()),
            Some(LockSignal::Sleep(false))
        );
        assert_eq!(
            read(
                PROPERTIES,
                "PropertiesChanged",
                &changed(&[("LockedHint", true)])
            ),
            Some(LockSignal::SessionChanged {
                locked_hint: Some(true),
                active: None
            })
        );
        assert_eq!(
            read(
                PROPERTIES,
                "PropertiesChanged",
                &changed(&[("Active", false), ("IdleHint", true)])
            ),
            Some(LockSignal::SessionChanged {
                locked_hint: None,
                active: Some(false)
            })
        );
        for saver in SCREEN_SAVERS {
            assert_eq!(
                read(saver, "ActiveChanged", &(true,).to_variant()),
                Some(LockSignal::ScreenSaver(true))
            );
        }
        assert_eq!(
            read(
                "org.gnome.ScreenSaver",
                "ActiveChanged",
                &(false,).to_variant()
            ),
            Some(LockSignal::ScreenSaver(false))
        );
    }

    #[test]
    fn a_signal_not_as_said_reads_as_nothing() {
        // Another type than the service's own, or another interface's properties.
        assert_eq!(
            read(
                "org.gnome.ScreenSaver",
                "ActiveChanged",
                &("on",).to_variant()
            ),
            None
        );
        assert_eq!(
            read("org.gnome.ScreenSaver", "ActiveChanged", &().to_variant()),
            None
        );
        assert_eq!(
            read("org.example.Other", "ActiveChanged", &(true,).to_variant()),
            None
        );
        let other = (
            "org.freedesktop.login1.User",
            HashMap::from([("LockedHint".to_string(), true.to_variant())]),
            Vec::<String>::new(),
        )
            .to_variant();
        assert_eq!(read(PROPERTIES, "PropertiesChanged", &other), None);
        // LockedHint served as another type than a bool is not read as set.
        let odd = (
            LOGIND_SESSION,
            HashMap::from([("LockedHint".to_string(), "yes".to_variant())]),
            Vec::<String>::new(),
        )
            .to_variant();
        assert_eq!(
            read(PROPERTIES, "PropertiesChanged", &odd),
            Some(LockSignal::SessionChanged {
                locked_hint: None,
                active: None
            })
        );
    }

    const SESSION: &str = "/org/freedesktop/login1/session/_3";

    async fn connect(address: &str) -> gio::DBusConnection {
        gio::DBusConnection::for_address_future(
            address,
            gio::DBusConnectionFlags::AUTHENTICATION_CLIENT
                | gio::DBusConnectionFlags::MESSAGE_BUS_CONNECTION,
            None,
        )
        .await
        .expect("the test bus")
    }

    async fn own(bus: &gio::DBusConnection, name: &str) {
        bus.call_future(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "RequestName",
            Some(&(name, 4u32).to_variant()),
            None,
            gio::DBusCallFlags::NONE,
            5000,
        )
        .await
        .expect("the name");
    }

    /// One trip to the bus and back: what this connection sent before (its match rules) is in
    /// place at the bus once it's answered.
    async fn trip(bus: &gio::DBusConnection) {
        bus.call_future(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "GetId",
            None,
            None,
            gio::DBusCallFlags::NONE,
            5000,
        )
        .await
        .expect("the bus's id");
    }

    async fn settle(locks: &Rc<Cell<u32>>, want: u32) {
        for _ in 0..200 {
            if locks.get() >= want {
                break;
            }
            glib::timeout_future(std::time::Duration::from_millis(10)).await;
        }
        // Anything more on its way lands too.
        glib::timeout_future(std::time::Duration::from_millis(100)).await;
    }

    /// The whole watch on a bus of its own, with a stand-in logind and screen saver: the
    /// session's object asked of logind, a lock on it heard, another session's and another
    /// sender's left, and nothing heard once the watch is gone.
    #[test]
    fn a_lock_on_the_bus_ends_the_call_and_nothing_else_does() {
        let bus = gio::TestDBus::new(gio::TestDBusFlags::NONE);
        bus.up();
        let address = bus
            .bus_address()
            .expect("the test bus's address")
            .to_string();
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            ctx.block_on(async {
                // The stand-in logind: GetSession("auto") gives _3.
                let logind = connect(&address).await;
                own(&logind, LOGIND).await;
                let node = gio::DBusNodeInfo::for_xml(&format!(
                    r#"<node><interface name="{LOGIND_MANAGER}"><method name="GetSession"><arg type="s" direction="in"/><arg type="o" direction="out"/></method></interface></node>"#
                ))
                .unwrap();
                let asked = Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
                let asked2 = asked.clone();
                let _reg = logind
                    .register_object(LOGIND_MANAGER_PATH, &node.lookup_interface(LOGIND_MANAGER).unwrap())
                    .method_call(move |_, _, _, _, method, params, invocation| {
                        let (id,): (String,) = params.get().unwrap();
                        asked2.borrow_mut().push(format!("{method}({id})"));
                        let path = glib::variant::ObjectPath::try_from(SESSION.to_string()).unwrap();
                        invocation.return_value(Some(&(path,).to_variant()));
                    })
                    .build()
                    .unwrap();
                let saver = connect(&address).await;
                own(&saver, "org.gnome.ScreenSaver").await;
                let stranger = connect(&address).await;

                let me = connect(&address).await;
                let locks = Rc::new(Cell::new(0u32));
                let l2 = locks.clone();
                let watch = Watch::new(move || l2.set(l2.get() + 1));
                listen(Rc::downgrade(&watch.inner), Some(me.clone()), Some(me.clone())).await;
                trip(&me).await;
                assert_eq!(*asked.borrow(), ["GetSession(auto)"]);

                let unit = ().to_variant();
                // Coming back, another session's lock, and a stranger's screen saver: nothing.
                saver
                    .emit_signal(None, "/org/gnome/ScreenSaver", "org.gnome.ScreenSaver", "ActiveChanged", Some(&(false,).to_variant()))
                    .unwrap();
                logind
                    .emit_signal(None, "/org/freedesktop/login1/session/_9", LOGIND_SESSION, "Lock", Some(&unit))
                    .unwrap();
                logind
                    .emit_signal(None, SESSION, PROPERTIES, "PropertiesChanged", Some(&changed(&[("LockedHint", false), ("Active", true)])))
                    .unwrap();
                stranger
                    .emit_signal(None, "/org/gnome/ScreenSaver", "org.gnome.ScreenSaver", "ActiveChanged", Some(&(true,).to_variant()))
                    .unwrap();
                stranger
                    .emit_signal(None, SESSION, LOGIND_SESSION, "Lock", Some(&unit))
                    .unwrap();
                trip(&saver).await;
                trip(&logind).await;
                trip(&stranger).await;
                settle(&locks, 1).await;
                assert_eq!(locks.get(), 0, "nothing that isn't a lock of this session ends it");

                saver
                    .emit_signal(None, "/org/gnome/ScreenSaver", "org.gnome.ScreenSaver", "ActiveChanged", Some(&(true,).to_variant()))
                    .unwrap();
                settle(&locks, 1).await;
                assert_eq!(locks.get(), 1, "the screen saver on");

                logind
                    .emit_signal(None, SESSION, LOGIND_SESSION, "Lock", Some(&unit))
                    .unwrap();
                settle(&locks, 2).await;
                assert_eq!(locks.get(), 2, "logind's lock");

                logind
                    .emit_signal(None, SESSION, PROPERTIES, "PropertiesChanged", Some(&changed(&[("LockedHint", true)])))
                    .unwrap();
                settle(&locks, 3).await;
                assert_eq!(locks.get(), 3, "the lock hint");

                logind
                    .emit_signal(None, SESSION, PROPERTIES, "PropertiesChanged", Some(&changed(&[("Active", false)])))
                    .unwrap();
                settle(&locks, 4).await;
                assert_eq!(locks.get(), 4, "the session leaving the screen");

                // Waking ends nothing, nor a sleep said on another object; going to sleep does.
                logind
                    .emit_signal(None, LOGIND_MANAGER_PATH, LOGIND_MANAGER, "PrepareForSleep", Some(&(false,).to_variant()))
                    .unwrap();
                logind
                    .emit_signal(None, SESSION, LOGIND_MANAGER, "PrepareForSleep", Some(&(true,).to_variant()))
                    .unwrap();
                stranger
                    .emit_signal(None, LOGIND_MANAGER_PATH, LOGIND_MANAGER, "PrepareForSleep", Some(&(true,).to_variant()))
                    .unwrap();
                trip(&logind).await;
                trip(&stranger).await;
                settle(&locks, 5).await;
                assert_eq!(locks.get(), 4, "waking, or a sleep not logind's own");
                logind
                    .emit_signal(None, LOGIND_MANAGER_PATH, LOGIND_MANAGER, "PrepareForSleep", Some(&(true,).to_variant()))
                    .unwrap();
                settle(&locks, 5).await;
                assert_eq!(locks.get(), 5, "going to sleep");

                // Gone with the call: a lock after it ends nothing, and every subscription lets go
                // of it (held here only to count them).
                let held = watch.inner.clone();
                assert_eq!(Rc::weak_count(&held), 7, "seven subscriptions");
                drop(watch);
                logind
                    .emit_signal(None, SESSION, LOGIND_SESSION, "Lock", Some(&unit))
                    .unwrap();
                saver
                    .emit_signal(None, "/org/gnome/ScreenSaver", "org.gnome.ScreenSaver", "ActiveChanged", Some(&(true,).to_variant()))
                    .unwrap();
                logind
                    .emit_signal(None, LOGIND_MANAGER_PATH, LOGIND_MANAGER, "PrepareForSleep", Some(&(true,).to_variant()))
                    .unwrap();
                trip(&logind).await;
                trip(&saver).await;
                settle(&locks, 6).await;
                assert_eq!(locks.get(), 5, "no watch, no call to end");
                assert_eq!(Rc::weak_count(&held), 0, "every subscription let go");
            })
        })
        .expect("the test's own main loop");
        bus.down();
    }

    /// logind's answer to `GetAll` on the session (`(a{sv})`): its `LockedHint` and `Active` as it
    /// says them, anything not a bool as not said, and an answer of another shape as nothing.
    #[test]
    fn the_session_as_it_is_now_reads_as_said() {
        let all = |pairs: Vec<(&str, glib::Variant)>| {
            let map: HashMap<String, glib::Variant> =
                pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            (map,).to_variant()
        };
        assert_eq!(
            read_now(&all(vec![
                ("LockedHint", true.to_variant()),
                ("Active", true.to_variant()),
                ("IdleHint", false.to_variant()),
            ])),
            Some(LockSignal::SessionChanged {
                locked_hint: Some(true),
                active: Some(true)
            })
        );
        assert_eq!(
            read_now(&all(vec![("Active", false.to_variant())])),
            Some(LockSignal::SessionChanged {
                locked_hint: None,
                active: Some(false)
            })
        );
        assert_eq!(
            read_now(&all(vec![
                ("LockedHint", "yes".to_variant()),
                ("Active", 0u32.to_variant()),
            ])),
            Some(LockSignal::SessionChanged {
                locked_hint: None,
                active: None
            })
        );
        assert_eq!(read_now(&().to_variant()), None);
        assert_eq!(read_now(&(true,).to_variant()), None);
    }

    /// The session is read only once its signals are subscribed, so a lock said between the two is
    /// heard one way or the other.
    #[test]
    fn the_session_is_read_after_its_signals_are_subscribed() {
        let code = include_str!("call_lock.rs");
        let listen =
            &code[code.find("async fn listen(").unwrap()..code.find("\nfn subscribe(").unwrap()];
        let lock = listen.find("\"Lock\",").expect("Lock subscribed");
        let changed = listen
            .find("\"PropertiesChanged\",")
            .expect("PropertiesChanged subscribed");
        let read = listen.find("\"GetAll\",").expect("the session read");
        assert!(read > lock && read > changed, "{listen}");
        assert!(
            listen.contains("lock_heard(&inner, ends(signal));"),
            "{listen}"
        );
    }

    /// A session already locked, or no longer on the screen, when the watch starts (the lock said
    /// before the subscription was in place) is read once the subscriptions are made, and ends the
    /// call once. A session unlocked and on the screen ends nothing, nor an answer that comes after
    /// the watch went.
    #[test]
    fn a_session_locked_before_the_watch_listens_ends_the_call() {
        let bus = gio::TestDBus::new(gio::TestDBusFlags::NONE);
        bus.up();
        let address = bus
            .bus_address()
            .expect("the test bus's address")
            .to_string();
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            ctx.block_on(async {
                // The stand-in logind: GetSession("auto") gives _3, whose LockedHint and Active
                // are as each case sets them.
                let logind = connect(&address).await;
                own(&logind, LOGIND).await;
                let node = gio::DBusNodeInfo::for_xml(&format!(
                    r#"<node><interface name="{LOGIND_MANAGER}"><method name="GetSession"><arg type="s" direction="in"/><arg type="o" direction="out"/></method></interface><interface name="{LOGIND_SESSION}"><property name="LockedHint" type="b" access="read"/><property name="Active" type="b" access="read"/></interface></node>"#
                ))
                .unwrap();
                let _manager = logind
                    .register_object(LOGIND_MANAGER_PATH, &node.lookup_interface(LOGIND_MANAGER).unwrap())
                    .method_call(move |_, _, _, _, _, _, invocation| {
                        let path = glib::variant::ObjectPath::try_from(SESSION.to_string()).unwrap();
                        invocation.return_value(Some(&(path,).to_variant()));
                    })
                    .build()
                    .unwrap();
                let state = Rc::new(Cell::new((false, true)));
                let reads = Rc::new(Cell::new(0u32));
                // A watch the read takes away as it's answered: End call in that moment.
                let goes: Rc<RefCell<Option<Watch>>> = Rc::new(RefCell::new(None));
                let (s2, r2, g2) = (state.clone(), reads.clone(), goes.clone());
                let _session = logind
                    .register_object(SESSION, &node.lookup_interface(LOGIND_SESSION).unwrap())
                    .property(move |_, _, _, _, name| {
                        r2.set(r2.get() + 1);
                        drop(g2.borrow_mut().take());
                        let (locked, active) = s2.get();
                        if name == "LockedHint" { locked } else { active }.to_variant()
                    })
                    .build()
                    .unwrap();

                let me = connect(&address).await;
                let case = |locked: bool, active: bool| {
                    state.set((locked, active));
                    let locks = Rc::new(Cell::new(0u32));
                    let l2 = locks.clone();
                    (Watch::new(move || l2.set(l2.get() + 1)), locks)
                };

                let (watch, locks) = case(false, true);
                listen(Rc::downgrade(&watch.inner), None, Some(me.clone())).await;
                settle(&locks, 1).await;
                assert!(reads.get() > 0, "the session is read once it's listened to");
                assert_eq!(locks.get(), 0, "unlocked and on the screen: the call goes on");
                drop(watch);

                let (watch, locks) = case(true, true);
                listen(Rc::downgrade(&watch.inner), None, Some(me.clone())).await;
                settle(&locks, 1).await;
                assert_eq!(locks.get(), 1, "already locked: the call ends once");
                drop(watch);

                let (watch, locks) = case(false, false);
                listen(Rc::downgrade(&watch.inner), None, Some(me.clone())).await;
                settle(&locks, 1).await;
                assert_eq!(locks.get(), 1, "another session on the screen: the call ends once");
                drop(watch);

                let (watch, locks) = case(true, false);
                let inner = Rc::downgrade(&watch.inner);
                *goes.borrow_mut() = Some(watch);
                listen(inner, None, Some(me.clone())).await;
                settle(&locks, 1).await;
                assert!(goes.borrow().is_none(), "the watch went as the read was answered");
                assert_eq!(locks.get(), 0, "no watch, no call to end");
            })
        })
        .expect("the test's own main loop");
        bus.down();
    }

    /// A lock heard just as the watch goes (End call tapped in the same moment) ends nothing more:
    /// the call it was for is already gone. Unlocking ends nothing either.
    #[test]
    fn a_lock_heard_as_the_watch_goes_ends_nothing() {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            ctx.block_on(async {
                let locks = Rc::new(Cell::new(0u32));
                let l2 = locks.clone();
                let watch = Watch::new(move || l2.set(l2.get() + 1));
                let held = watch.inner.clone();
                heard_on(
                    &Rc::downgrade(&held),
                    LOGIND_SESSION,
                    "Lock",
                    &().to_variant(),
                );
                drop(watch);
                glib::timeout_future(std::time::Duration::from_millis(50)).await;
                assert_eq!(locks.get(), 0);

                let watch = Watch::new({
                    let locks = locks.clone();
                    move || locks.set(locks.get() + 1)
                });
                let weak = Rc::downgrade(&watch.inner);
                heard_on(
                    &weak,
                    "org.gnome.ScreenSaver",
                    "ActiveChanged",
                    &(false,).to_variant(),
                );
                glib::timeout_future(std::time::Duration::from_millis(50)).await;
                assert_eq!(locks.get(), 0, "the screen saver off");
                heard_on(
                    &weak,
                    "org.gnome.ScreenSaver",
                    "ActiveChanged",
                    &(true,).to_variant(),
                );
                glib::timeout_future(std::time::Duration::from_millis(50)).await;
                assert_eq!(locks.get(), 1, "the screen saver on");
                drop(watch);
            })
        })
        .expect("the test's own main loop");
    }

    /// A watch gone before its buses answered subscribes to nothing.
    #[test]
    fn a_watch_gone_before_the_buses_answer_listens_to_nothing() {
        let bus = gio::TestDBus::new(gio::TestDBusFlags::NONE);
        bus.up();
        let address = bus
            .bus_address()
            .expect("the test bus's address")
            .to_string();
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            ctx.block_on(async {
                let saver = connect(&address).await;
                own(&saver, "org.gnome.ScreenSaver").await;
                let me = connect(&address).await;
                let locks = Rc::new(Cell::new(0u32));
                let l2 = locks.clone();
                let watch = Watch::new(move || l2.set(l2.get() + 1));
                // Held here only to count what subscribes to it.
                let held = watch.inner.clone();
                drop(watch);
                listen(Rc::downgrade(&held), Some(me.clone()), Some(me.clone())).await;
                assert_eq!(Rc::weak_count(&held), 0, "nothing subscribed");
                trip(&me).await;
                saver
                    .emit_signal(
                        None,
                        "/org/gnome/ScreenSaver",
                        "org.gnome.ScreenSaver",
                        "ActiveChanged",
                        Some(&(true,).to_variant()),
                    )
                    .unwrap();
                trip(&saver).await;
                settle(&locks, 1).await;
                assert_eq!(locks.get(), 0);
            })
        })
        .expect("the test's own main loop");
        bus.down();
    }

    /// The window put away or minimised ends the call as a lock does, on the main loop and only
    /// while the watch lasts; shown again, it ends nothing.
    #[test]
    fn the_window_out_of_view_ends_the_call_as_a_lock_does() {
        let ctx = glib::MainContext::new();
        ctx.with_thread_default(|| {
            ctx.block_on(async {
                let locks = Rc::new(Cell::new(0u32));
                let l2 = locks.clone();
                let watch = Watch::new(move || l2.set(l2.get() + 1));
                let weak = Rc::downgrade(&watch.inner);
                lock_heard(&weak, false);
                glib::timeout_future(std::time::Duration::from_millis(50)).await;
                assert_eq!(locks.get(), 0, "in view");
                lock_heard(&weak, true);
                assert_eq!(locks.get(), 0, "not before the main loop");
                glib::timeout_future(std::time::Duration::from_millis(50)).await;
                assert_eq!(locks.get(), 1, "out of view");
                lock_heard(&weak, true);
                drop(watch);
                glib::timeout_future(std::time::Duration::from_millis(50)).await;
                assert_eq!(locks.get(), 1, "the watch gone");
            })
        })
        .expect("the test's own main loop");
    }

    /// The window is heard where it says it changed: its `visible` (put away) and its surface's
    /// `state` (minimised), each read through `out_of_view`, which minimised or not shown ends and
    /// nothing else does; the watch gone, both handlers go.
    #[test]
    fn the_window_is_heard_while_the_watch_lasts() {
        let src = include_str!("call_lock.rs");
        let body = |name: &str| {
            let f = &src[src.find(name).unwrap()..];
            f[..f.find("\n    }\n").unwrap()].to_string()
        };
        let window = body("pub fn window(&self, widget: &gtk::Widget)");
        assert!(window.contains(
            "move || lock_heard(&inner, widget.upgrade().is_none_or(|w| out_of_view(&w)))"
        ));
        assert!(
            window.contains("native.connect_notify_local(Some(\"visible\"), move |_, _| shown());")
        );
        assert!(
            window.contains("surface.connect_notify_local(Some(\"state\"), move |_, _| heard());")
        );
        assert_eq!(window.matches("window.push(").count(), 2);
        let seen = &src[src
            .find("pub fn out_of_view(widget: &gtk::Widget)")
            .unwrap()..];
        let seen = &seen[..seen.find("\n}\n").unwrap()];
        assert!(seen.contains("t.state().contains(gtk::gdk::ToplevelState::MINIMIZED)"));
        assert!(
            !seen.contains("SUSPENDED"),
            "behind another app, the call goes on"
        );
        assert!(seen.contains("tafs_core::call_lock::out_of_view(minimised, native.is_visible())"));
        let dropped = body("fn drop(&mut self)");
        assert!(dropped.contains(
            "for (object, id) in self.inner.window.borrow_mut().drain(..) {\n            object.disconnect(id);"
        ));
    }
}
