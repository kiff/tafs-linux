//! The guide that adds a phone, for a yes that's wanted on a computer with no phone to ask: its steps in one sheet, as the shared
//! flow has them (`tafs_core::guide`). Later, on every step but the last, closes it with nothing approved. The phone added, the
//! account opens anew at the same place, and what wanted a yes goes on from its card there: never from the page before, whose
//! session has ended.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use tafs_core::guide::{self, Step, To};
use tafs_core::session::KeptSession;
use tafs_core::words::WordBook;

use crate::widgets::{primary, text};

type Added = Rc<dyn Fn(KeptSession)>;
/// Hears the line that says where a request went.
pub type Told = Rc<dyn Fn(String)>;
/// Sends what wanted a yes, once the phone is there.
pub type GoOn = Rc<dyn Fn(Told)>;
/// The step on screen, drawn.
type Draw = Rc<dyn Fn()>;

thread_local! {
    /// The window's own: the account opened with the new session, where the person was.
    static ADDED: RefCell<Option<Added>> = const { RefCell::new(None) };
    /// One guide at a time.
    static OPEN: Cell<bool> = const { Cell::new(false) };
}

/// What the window does with the session that a phone just gave this computer.
pub fn on_added(f: Added) {
    ADDED.with(|a| *a.borrow_mut() = Some(f));
}

/// The sheet: the step's Back and Later on top, its page, then its button.
struct Sheet {
    dialog: adw::Dialog,
    back: gtk::Button,
    leave: gtk::Button,
    page: gtk::Box,
    go: gtk::Button,
}

fn sheet() -> Sheet {
    let dialog = adw::Dialog::new();
    dialog.set_content_width(520);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 16);
    root.set_margin_start(24);
    root.set_margin_end(24);
    root.set_margin_top(16);
    root.set_margin_bottom(24);
    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let back = gtk::Button::new();
    back.add_css_class("tafs-link");
    let leave = gtk::Button::new();
    leave.add_css_class("tafs-link");
    leave.set_hexpand(true);
    leave.set_halign(gtk::Align::End);
    leave.set_widget_name("guide.later");
    top.append(&back);
    top.append(&leave);
    root.append(&top);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 20);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_propagate_natural_height(true);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&page));
    root.append(&scroller);
    let go = primary("");
    go.set_widget_name("guide.go");
    root.append(&go);
    let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    frame.append(&root);
    crate::widgets::ground(&frame);
    dialog.set_child(Some(&frame));
    Sheet {
        dialog,
        back,
        leave,
        page,
        go,
    }
}

/// The taf in one of its moods, still.
fn taf(mood: &str, size: i32) -> gtk::Image {
    let taf = gtk::Image::from_resource(&format!("/dev/kiff/tafs/mascot/{mood}.png"));
    taf.set_pixel_size(size);
    taf.set_accessible_role(gtk::AccessibleRole::Presentation);
    taf
}

/// Which step of how many, as dots over the button.
fn dots(at: usize, of: usize) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_halign(gtk::Align::Center);
    row.set_accessible_role(gtk::AccessibleRole::Presentation);
    for i in 0..of {
        let dot = gtk::Label::new(Some("\u{25cf}"));
        dot.add_css_class(if i == at {
            "tafs-guide-dot-here"
        } else {
            "tafs-guide-dot"
        });
        row.append(&dot);
    }
    row
}

/// The step's picture, on the ground the first pages have.
fn picture(step: &Step) -> Option<gtk::Widget> {
    let art: gtk::Widget = match step.picture.as_str() {
        // The step's own code to scan stands in its picture's place.
        "pairing_code" => return None,
        "computer_and_phone" => crate::connected::computer_and_phone_art(150).upcast(),
        "fingerprint" => {
            let both = gtk::Overlay::new();
            both.set_halign(gtk::Align::Center);
            both.set_child(Some(&taf("needs-you", 180)));
            let finger = crate::connected::finger_art(64);
            finger.set_halign(gtk::Align::End);
            finger.set_valign(gtk::Align::End);
            both.add_overlay(&finger);
            both.upcast()
        }
        _ => taf("success", 180).upcast(),
    };
    let ground = gtk::Box::new(gtk::Orientation::Vertical, 0);
    ground.add_css_class("tafs-first-picture");
    ground.add_css_class("guide");
    ground.add_css_class(&step.picture);
    ground.set_size_request(-1, 220);
    art.set_vexpand(true);
    art.set_valign(gtk::Align::Center);
    ground.append(&art);
    Some(ground.upcast())
}

/// The step's title, lines and numbered list, in the file's words.
fn words_of(w: &WordBook, step: &Step) -> gtk::Box {
    let l = |k: &str| w.line(k).unwrap_or_default();
    let said = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let title = text(&l(&step.title), 26, 700, &["tafs-ink"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    said.append(&title);
    for line in &step.body {
        said.append(&text(&l(line), 16, 400, &["tafs-soft"]));
    }
    for (n, line) in step.list.iter().enumerate() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let number = gtk::Label::new(Some(&(n + 1).to_string()));
        number.add_css_class("tafs-guide-number");
        number.set_valign(gtk::Align::Start);
        row.append(&number);
        let line = text(&line.said(w).unwrap_or_default(), 15, 400, &["tafs-soft"]);
        line.set_hexpand(true);
        row.append(&line);
        said.append(&row);
    }
    said
}

/// Whether the session a phone just gave is the same person's on the same account: what wanted a yes never moves to another.
fn same_person(before: Option<&KeptSession>, now: &KeptSession) -> bool {
    before.is_some_and(|b| {
        b.tenant.is_some()
            && b.tenant == now.tenant
            && b.subject.is_some()
            && b.subject == now.subject
    })
}

/// The guide over `parent`. `go_on` sends what wanted a yes, once the phone is there, and is told the line that says where it
/// went. `last` runs at the last step's button.
pub fn open(
    w: &Rc<WordBook>,
    parent: &impl IsA<gtk::Widget>,
    languages: Vec<&'static str>,
    read_just_now: bool,
    go_on: GoOn,
    last: Rc<dyn Fn()>,
) {
    // Over the window and not over the card that asked: the account is drawn anew under it.
    let Some(window) = parent.root() else { return };
    if OPEN.with(|o| o.replace(true)) {
        return;
    }
    let steps = guide::steps(read_just_now);
    let s = Rc::new(sheet());
    let at = Rc::new(Cell::new(0));
    let pairing: Rc<RefCell<Option<crate::pairing::Pairing>>> = Rc::default();
    let went = Rc::new(RefCell::new(None::<String>));
    let draw: Rc<RefCell<Option<Draw>>> = Rc::default();
    let again = {
        let draw = Rc::downgrade(&draw);
        move || {
            let now = draw.upgrade().and_then(|d| d.borrow().clone());
            if let Some(now) = now {
                now();
            }
        }
    };
    *draw.borrow_mut() = Some({
        let (w, s, at, steps) = (w.clone(), Rc::downgrade(&s), at.clone(), steps.clone());
        let (pairing, went, again) = (pairing.clone(), went.clone(), again.clone());
        Rc::new(move || {
            let Some(s) = s.upgrade() else { return };
            let step = steps[at.get()];
            // A code on screen is claimed only while it's shown.
            if let Some(p) = pairing.borrow_mut().take() {
                p.stop();
            }
            while let Some(child) = s.page.first_child() {
                s.page.remove(&child);
            }
            if let Some(art) = picture(step) {
                s.page.append(&art);
            }
            if step.waits.is_none() {
                s.page.append(&words_of(&w, step));
            }
            let l = |k: &str| w.line(k).unwrap_or_default();
            s.back.set_label(&l("common.back"));
            // Back only to a step this guide showed.
            s.back.set_visible(
                step.back
                    .as_ref()
                    .is_some_and(|b| steps.iter().any(|x| x.id == *b)),
            );
            s.leave.set_visible(step.leave.is_some());
            if let Some(b) = &step.leave {
                s.leave.set_label(&l(&b.words));
            }
            s.go.set_visible(step.go.is_some());
            if let Some(b) = &step.go {
                s.go.set_label(&l(&b.words));
                s.dialog.set_default_widget(Some(&s.go));
            }
            if step.waits.is_some() {
                let before = crate::ask_phone::kept();
                let (at, again, went, go_on) =
                    (at.clone(), again.clone(), went.clone(), go_on.clone());
                let dialog = s.dialog.downgrade();
                let old = before.clone();
                let done: Rc<dyn Fn(KeptSession)> = Rc::new(move |kept| {
                    let same = same_person(old.as_ref(), &kept);
                    let added = ADDED.with(|a| a.borrow().clone());
                    if let Some(added) = added {
                        added(kept);
                    }
                    // Another person's phone: the account that opened is theirs, and nothing of the one before is asked there.
                    if !same {
                        if let Some(d) = dialog.upgrade() {
                            d.close();
                        }
                        return;
                    }
                    at.set(at.get() + 1);
                    again();
                    let (went, again) = (went.clone(), again.clone());
                    go_on(Rc::new(move |line| {
                        *went.borrow_mut() = Some(line);
                        again();
                    }));
                });
                let p = crate::pairing::body(
                    w.clone(),
                    languages.clone(),
                    before,
                    done,
                    false,
                    crate::pairing::Look::Guide,
                );
                p.middle.append(&words_of(&w, step));
                s.page.append(&p.root);
                *pairing.borrow_mut() = Some(p);
            }
            if step.waited.is_some() {
                if let Some(line) = went.borrow().as_ref() {
                    let said = text(line, 15, 600, &["tafs-ok"]);
                    said.set_widget_name("guide.goes-on");
                    let panel = crate::widgets::panel(false);
                    panel.append(&said);
                    s.page.append(&panel);
                }
            }
            s.page.append(&dots(at.get(), steps.len()));
        })
    });
    again();
    {
        let (at, steps, again, d) = (at.clone(), steps.clone(), again.clone(), s.dialog.clone());
        s.go.connect_clicked(move |_| match steps[at.get()].go.as_ref().map(|b| b.to) {
            Some(To::Next) => {
                at.set((at.get() + 1).min(steps.len() - 1));
                again();
            }
            _ => {
                d.close();
                last();
            }
        });
    }
    {
        let d = s.dialog.clone();
        s.leave.connect_clicked(move |_| {
            d.close();
        });
    }
    {
        let (at, steps, again) = (at.clone(), steps.clone(), again.clone());
        s.back.connect_clicked(move |_| {
            let to = steps[at.get()].back.as_ref();
            if let Some(i) = to.and_then(|b| steps.iter().position(|x| x.id == *b)) {
                at.set(i);
                again();
            }
        });
    }
    // The sheet and what draws it live as long as the dialog does.
    let kept = RefCell::new(Some((s.clone(), draw, pairing)));
    s.dialog.connect_closed(move |_| {
        OPEN.with(|o| o.set(false));
        if let Some((_, _, pairing)) = kept.borrow_mut().take() {
            if let Some(p) = pairing.borrow_mut().take() {
                p.stop();
            }
        }
    });
    s.dialog.present(Some(&window));
}

/// `--page guide:<step>`: the guide at one step, for its picture. Its code is made here and never claimed.
pub fn drawn(w: &Rc<WordBook>, id: &str, languages: Vec<&'static str>) -> Option<adw::Dialog> {
    let step = guide::steps(false).into_iter().find(|s| s.id == id)?;
    let l = |k: &str| w.line(k).unwrap_or_default();
    let s = sheet();
    if let Some(art) = picture(step) {
        s.page.append(&art);
    }
    if step.waits.is_none() {
        s.page.append(&words_of(w, step));
    }
    s.back.set_label(&l("common.back"));
    s.back.set_visible(step.back.is_some());
    s.leave.set_visible(step.leave.is_some());
    s.leave
        .set_label(&step.leave.as_ref().map(|b| l(&b.words)).unwrap_or_default());
    s.go.set_visible(step.go.is_some());
    s.go.set_label(&step.go.as_ref().map(|b| l(&b.words)).unwrap_or_default());
    if step.waits.is_some() {
        let look = crate::pairing::Look::Guide;
        let p = crate::pairing::body(w.clone(), languages, None, Rc::new(|_| {}), true, look);
        p.middle.append(&words_of(w, step));
        s.page.append(&p.root);
    }
    let all = guide::steps(false);
    let at = all.iter().position(|s| s.id == id)?;
    s.page.append(&dots(at, all.len()));
    Some(s.dialog)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tafs_core::keys::DeviceKey;
    use tafs_core::signin::DeviceToken;

    fn session(tenant: Option<&str>, subject: Option<&str>) -> KeptSession {
        let token: DeviceToken = serde_json::from_value(serde_json::json!({
            "access_token": "x", "expires_in": 100, "tenant": tenant, "subject": subject,
            "approval_mode": "view_only"
        }))
        .unwrap();
        KeptSession::from_token(&token, &DeviceKey::generate(), 0)
    }

    /// Attack: somebody scans with a phone that's signed in to another account, and a yes wanted on the first is asked of
    /// the second.
    #[test]
    fn what_wanted_a_yes_never_goes_to_another_account_or_person() {
        let me = session(Some("t1"), Some("u1"));
        assert!(same_person(Some(&me), &session(Some("t1"), Some("u1"))));
        for other in [
            session(Some("t2"), Some("u1")),
            session(Some("t1"), Some("u2")),
            session(Some("t1"), None),
            session(None, Some("u1")),
        ] {
            assert!(!same_person(Some(&me), &other));
        }
        let nobody = session(None, None);
        assert!(!same_person(Some(&nobody), &session(None, None)));
        assert!(!same_person(None, &me));
    }
}
