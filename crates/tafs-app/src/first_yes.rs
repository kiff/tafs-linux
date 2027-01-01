//! "First you understand. Then you're asked.": the page on the yes, before the first one this
//! person gives, with a key here or on their phone, on any device (`contracts/flows/welcome.json`, `yes`). Every yes signed
//! here passes [`before`]. "Why?", on the key's sheet, opens the same page alone. The Card of a
//! person's first taf has its page too ([`card`]), when Approve is pressed on it, whatever they've read.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gio, glib};
use tafs_core::first_pages::{self, Page, Signer, To, When};
use tafs_core::first_welcome::yes_shows;
use tafs_core::words::WordBook;

use crate::widgets::{outline, primary};

/// How long a yes waits for tafs cloud to say whether the page was read. Past it, it shows.
const WAIT: Duration = Duration::from_millis(1500);

thread_local! {
    /// The session tafs cloud has said has read the page: not asked again at its next yes.
    static READ: RefCell<Option<String>> = const { RefCell::new(None) };
    /// The session tafs cloud has said has approved a Card (`first_card.show` false): its later
    /// yeses show no first Card's page, and don't wait to ask again.
    static FIRST_DONE: RefCell<Option<String>> = const { RefCell::new(None) };
    /// A yes is on its way through here: a second click meanwhile opens nothing.
    static BUSY: Cell<bool> = const { Cell::new(false) };
    /// When somebody last went on from the page on the yes: the guide after it doesn't say the same again.
    static WENT_ON: Cell<Option<std::time::Instant>> = const { Cell::new(None) };
}

/// Whether they read the page on the yes a moment ago, on their way to what they're approving now. Said once.
pub fn just_read() -> bool {
    WENT_ON
        .take()
        .is_some_and(|at| at.elapsed() < Duration::from_secs(60))
}

/// How the pages closed.
enum End {
    /// On to what they were about to approve.
    Approve,
    /// To Coach, to change it.
    Coach,
    /// Where they were, with nothing approved.
    Back,
}

/// `go`, the key's own sheet, at once when this person has read the page; else after its button.
/// Not now, or closing it, runs `not_now`: nothing is recorded, and nothing was asked of the key.
pub fn before(
    w: &Rc<WordBook>,
    parent: &impl IsA<gtk::Widget>,
    token: &str,
    languages: &[&'static str],
    signer: Signer,
    not_now: impl FnOnce() + 'static,
    go: impl FnOnce() + 'static,
) {
    first(
        w,
        parent,
        token,
        languages,
        signer,
        None,
        false,
        move |end| match end {
            End::Approve => go(),
            End::Coach | End::Back => not_now(),
        },
    );
}

/// Approve on the Card of their first taf: its `own` Card, then the page on the yes when it isn't
/// read, then `go`. `change` is the Card's second button, to Coach's box. Whether it's their first
/// is tafs cloud's word (`first_card`); `list_first`, this app's own list, counts only where tafs
/// cloud gave none.
#[allow(clippy::too_many_arguments)]
pub fn card(
    w: &Rc<WordBook>,
    parent: &impl IsA<gtk::Widget>,
    token: &str,
    languages: &[&'static str],
    signer: Signer,
    own: gtk::Widget,
    list_first: bool,
    change: impl FnOnce() + 'static,
    go: impl FnOnce() + 'static,
) {
    first(
        w,
        parent,
        token,
        languages,
        signer,
        Some(own),
        list_first,
        move |end| match end {
            End::Approve => go(),
            End::Coach => change(),
            End::Back => {}
        },
    );
}

/// What goes on once the pages closed; none for a yes while the internet is gone, since it may go as they're read.
fn through(end: End, here: bool) -> Option<End> {
    (here || !matches!(end, End::Approve)).then_some(end)
}

/// Why nothing was asked: "Approve works again when the internet is back."
fn no_internet(w: &WordBook, parent: &gtk::Widget) {
    let why = tafs_core::waiting::approve_off(false).and_then(|key| w.line(key).ok());
    let said = adw::AlertDialog::new(None, why.as_deref());
    said.add_response("ok", &w.line("common.ok").unwrap_or_default());
    said.present(Some(parent));
}

/// Asks tafs cloud whether the page on the yes was read, and shows what comes before it when not.
#[allow(clippy::too_many_arguments)]
fn first(
    w: &Rc<WordBook>,
    parent: &impl IsA<gtk::Widget>,
    token: &str,
    languages: &[&'static str],
    signer: Signer,
    own: Option<gtk::Widget>,
    list_first: bool,
    end: impl FnOnce(End) + 'static,
) {
    // An approval never waits and never goes by itself: with no internet nothing is asked, and it's said.
    if !crate::internet::here() {
        no_internet(w, parent.upcast_ref());
        return end(End::Back);
    }
    if BUSY.with(|b| b.replace(true)) {
        return end(End::Back);
    }
    let end = {
        let (w, parent) = (w.clone(), parent.clone().upcast::<gtk::Widget>());
        move |e| {
            BUSY.with(|b| b.set(false));
            let now = through(e, crate::internet::here());
            if now.is_none() {
                no_internet(&w, &parent);
            }
            end(now.unwrap_or(End::Back))
        }
    };
    // tafs cloud has said this session's person approved a Card: no first Card's page, and no read
    // for it; a key's yes page comes with its own sheet.
    let had_card = own.is_some();
    let own = own.filter(|_| FIRST_DONE.with(|f| f.borrow().as_deref() != Some(token)));
    if had_card && own.is_none() && signer == Signer::Key {
        return end(End::Approve);
    }
    // With no Card to show, a yes read already needs no read; with one, tafs cloud is asked
    // whether it's their first.
    if own.is_none() && READ.with(|r| r.borrow().as_deref() == Some(token)) {
        return end(End::Approve);
    }
    let (w, parent) = (w.clone(), parent.clone().upcast::<gtk::Widget>());
    let (token, languages) = (token.to_string(), languages.to_vec());
    let asked = {
        let (token, languages) = (token.clone(), languages.clone());
        gio::spawn_blocking(move || crate::kiff::welcome(&token, &languages))
    };
    glib::spawn_future_local(async move {
        let read = glib::future_with_timeout(WAIT, asked)
            .await
            .ok()
            .and_then(Result::ok);
        let yes_read =
            !yes_shows(read.as_ref()) || READ.with(|r| r.borrow().as_deref() == Some(&*token));
        let had_card = own.is_some();
        let said = tafs_core::first_welcome::first_card(read.as_ref());
        if said == tafs_core::first_welcome::FirstCard::Done {
            FIRST_DONE.with(|f| *f.borrow_mut() = Some(token.clone()));
        }
        let own = own.filter(|_| tafs_core::first_welcome::first_card_goes(said, list_first));
        // Not their first: a key's yes page comes with the key's own sheet, after this.
        if had_card && own.is_none() && signer == Signer::Key {
            return end(End::Approve);
        }
        if yes_read {
            READ.with(|r| *r.borrow_mut() = Some(token.clone()));
            if own.is_none() {
                return end(End::Approve);
            }
        }
        // The window it was asked over has gone: nothing is asked.
        if parent.root().is_none() {
            return end(End::Back);
        }
        show(&w, &parent, signer, own, yes_read, move |e| {
            if matches!(e, End::Approve) && !yes_read {
                WENT_ON.set(Some(std::time::Instant::now()));
                READ.with(|r| *r.borrow_mut() = Some(token.clone()));
                drop(gio::spawn_blocking(move || {
                    crate::kiff::yes_read(&token, &languages)
                }));
            }
            end(e);
        });
    });
}

/// `--page first:yes`: the page as it shows before a key, for its picture.
pub fn picture(w: &Rc<WordBook>, parent: &impl IsA<gtk::Widget>) {
    show(w, parent, Signer::Key, None, false, |_| {});
}

/// `--page coach-first-card`: the same with a taf's own Card before it.
/// `change`, as in [`card`]: Coach's box, so that where the keyboard goes can be tried by hand.
pub fn picture_card(
    w: &Rc<WordBook>,
    parent: &impl IsA<gtk::Widget>,
    own: gtk::Widget,
    change: impl FnOnce() + 'static,
) {
    show(w, parent, Signer::Key, Some(own), false, |end| {
        if matches!(end, End::Coach) {
            change();
        }
    });
}

/// The pages in one sheet: the taf's `own` Card when there is one, then the yes when it isn't read.
/// `end` hears once, as it closes.
fn show(
    w: &Rc<WordBook>,
    parent: &impl IsA<gtk::Widget>,
    signer: Signer,
    own: Option<gtk::Widget>,
    yes_read: bool,
    end: impl FnOnce(End) + 'static,
) {
    let pages: Vec<&'static Page> = own
        .iter()
        .flat_map(|_| first_pages::at(When::FirstCard))
        .chain(
            first_pages::at(When::FirstYes)
                .into_iter()
                .filter(|_| !yes_read),
        )
        .collect();
    let sheet = Sheet::new();
    let ended = Rc::new(Cell::new(End::Back));
    let at = Rc::new(Cell::new(0));
    let other = outline("");
    let go = primary("");
    go.set_widget_name("first-yes.go");
    sheet.foot.append(&other);
    sheet.foot.append(&go);
    sheet.dialog.set_default_widget(Some(&go));

    let draw: Rc<dyn Fn()> = {
        let (w, at, pages, s) = (w.clone(), at.clone(), pages.clone(), sheet.clone());
        let (go, other) = (go.clone(), other.clone());
        Rc::new(move || {
            let p = pages[at.get()];
            let words =
                |k: Option<&str>| w.line(k.unwrap_or("common.continue")).unwrap_or_default();
            let own = own.clone().filter(|_| p.when == When::FirstCard);
            s.draw(&w, p, signer, own);
            s.back.set_visible(at.get() > 0);
            s.leave.set_label(&words(p.leave.words.as_deref()));
            go.set_label(&words(p.go.words.as_deref()));
            other.set_visible(p.other.is_some());
            if let Some(o) = &p.other {
                other.set_label(&words(o.words.as_deref()));
            }
        })
    };
    draw();
    let follow: Rc<dyn Fn(&To)> = {
        let (at, pages, dialog) = (at.clone(), pages.clone(), sheet.dialog.clone());
        let (ended, draw) = (ended.clone(), draw.clone());
        Rc::new(move |to| {
            ended.set(match to {
                To::Page(id) => {
                    if let Some(i) = pages.iter().position(|p| p.id == *id) {
                        at.set(i);
                        draw();
                    }
                    return;
                }
                To::Approve => End::Approve,
                To::Coach => End::Coach,
                To::Back => End::Back,
            });
            dialog.close();
        })
    };
    {
        let (follow, at, pages) = (follow.clone(), at.clone(), pages.clone());
        go.connect_clicked(move |_| follow(pages[at.get()].go.leads(yes_read)));
    }
    {
        let (follow, at, pages) = (follow.clone(), at.clone(), pages.clone());
        other.connect_clicked(move |_| {
            if let Some(o) = &pages[at.get()].other {
                follow(&o.to);
            }
        });
    }
    {
        let (follow, at, pages) = (follow.clone(), at.clone(), pages.clone());
        sheet
            .leave
            .connect_clicked(move |_| follow(&pages[at.get()].leave.to));
    }
    sheet.back.connect_clicked(move |_| {
        if let Some(id) = &pages[at.get()].back {
            follow(&To::Page(id.clone()));
        }
    });
    let end = RefCell::new(Some(end));
    sheet.dialog.connect_closed(move |_| {
        if let Some(end) = end.borrow_mut().take() {
            end(ended.replace(End::Back));
        }
    });
    sheet.dialog.present(Some(parent));
}

/// "Why?": the page alone, over what they were doing. A way back, no button that approves, and
/// nothing recorded.
pub fn why(w: &Rc<WordBook>, parent: &impl IsA<gtk::Widget>) {
    let sheet = Sheet::new();
    sheet.back.set_visible(false);
    sheet
        .leave
        .set_label(&w.line("common.back").unwrap_or_default());
    for page in first_pages::at(When::FirstYes) {
        sheet.draw(w, page, Signer::Key, None);
    }
    let dialog = sheet.dialog.clone();
    sheet.leave.connect_clicked(move |_| {
        dialog.close();
    });
    sheet.dialog.present(Some(parent));
}

/// Back and the way out over the page, which scrolls, and its buttons under it.
#[derive(Clone)]
struct Sheet {
    dialog: adw::Dialog,
    back: gtk::Button,
    leave: gtk::Button,
    page: gtk::ScrolledWindow,
    foot: gtk::Box,
}

impl Sheet {
    fn new() -> Sheet {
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
        top.append(&back);
        top.append(&leave);
        root.append(&top);
        let page = gtk::ScrolledWindow::new();
        page.set_hscrollbar_policy(gtk::PolicyType::Never);
        page.set_propagate_natural_height(true);
        page.set_vexpand(true);
        root.append(&page);
        let foot = gtk::Box::new(gtk::Orientation::Vertical, 10);
        root.append(&foot);
        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.append(&root);
        crate::widgets::ground(&frame);
        dialog.set_child(Some(&frame));
        Sheet {
            dialog,
            back,
            leave,
            page,
            foot,
        }
    }

    /// The page in the words for what signs: a security key here, or the person's phone.
    fn draw(&self, w: &WordBook, page: &Page, signer: Signer, own: Option<gtk::Widget>) {
        // The Card is drawn again on the way back: out of the page it was in first.
        self.page.set_child(gtk::Widget::NONE);
        if let Some(from) = own.as_ref().and_then(|o| o.parent()) {
            if let Ok(from) = from.downcast::<gtk::Box>() {
                from.remove(own.as_ref().expect("own"));
            }
        }
        self.back
            .set_label(&w.line("common.back").unwrap_or_default());
        self.page
            .set_child(Some(&crate::onboarding::drawn(w, page, signer, own)));
        self.page.vadjustment().set_value(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: a yes given while the internet is gone, to go later or nowhere. Every yes passes `first`, which stops one before
    /// the pages and after them.
    #[test]
    fn no_yes_goes_on_with_no_internet() {
        assert!(through(End::Approve, false).is_none());
        assert!(matches!(through(End::Approve, true), Some(End::Approve)));
        assert!(matches!(through(End::Coach, false), Some(End::Coach)));
        assert!(matches!(through(End::Back, false), Some(End::Back)));
        let this = include_str!("first_yes.rs");
        let first = &this[this.find("\nfn first(").unwrap()..];
        let stop = first.find("if !crate::internet::here()").unwrap();
        assert!(stop < first.find("BUSY.with(").unwrap());
        assert!(first.contains("through(e, crate::internet::here())"));
    }

    /// Attack: a yes asked of the key with no word of what it does. Each of the three ways a yes is
    /// signed here opens the key's sheet only from inside `before`.
    #[test]
    fn no_yes_is_asked_of_the_key_before_the_page() {
        let this = include_str!("key_approval.rs");
        let code = &this[..this.find("#[cfg(test)]").unwrap()];
        let sheets: Vec<usize> = code
            .match_indices("crate::pin_sheet::present")
            .map(|(i, _)| i)
            .collect();
        assert_eq!(sheets.len(), 3);
        for at in sheets {
            let before = code[..at].rfind("crate::first_yes::before(").unwrap();
            assert!(
                !code[before..at].contains("\npub fn "),
                "a sheet opened with no page before it"
            );
        }
    }

    /// Attack: a new taf's Card approved from Coach without its own page. Its button goes only
    /// through `first_card`, which hands over the Card it showed.
    #[test]
    fn a_cards_approve_goes_through_its_own_page() {
        let this = include_str!("coach.rs");
        let calls: Vec<usize> = this
            .match_indices(".approve_card(")
            .map(|(i, _)| i)
            .collect();
        let start = this.find("    fn first_card(").unwrap();
        let end = start + this[start..].find("\n    }\n").unwrap();
        // The two others tell tafs cloud of a Card the phone has signed, as it answers or when Coach opens again: they
        // sign nothing.
        let told: Vec<&str> = calls
            .iter()
            .filter(|c| !(start..end).contains(c))
            .map(|c| &this[*c..*c + this[*c..].find(';').unwrap()])
            .collect();
        assert_eq!((calls.len(), told.len()), (5, 2));
        assert!(told.iter().all(|c| c.ends_with("Tap::Signed)")), "{told:?}");
    }

    /// Attack: a press that goes on without asking whether the Card is still the one drawn. It's compared before tafs cloud
    /// is asked, and whatever isn't the same ends there.
    #[test]
    fn a_press_is_compared_with_the_card_as_it_stands_before_anything_is_asked() {
        let this = include_str!("coach.rs");
        let start = this.find("    fn approve_card(").unwrap();
        let body = &this[start..start + this[start..].find("\n    }\n").unwrap()];
        let flat = body.split_whitespace().collect::<Vec<_>>().join(" ");
        let compared = flat
            .find("if now != Some(drawn) {")
            .expect("compared at the press");
        let ends = compared + flat[compared..].find("return;").unwrap();
        assert!(
            !flat[compared..ends].contains("setup_approval_ask"),
            "asks nothing"
        );
        for asks in [
            "crate::kiff::setup_approval_ask(",
            "crate::key_approval::approve(",
            ".ask_phone_for(",
        ] {
            assert!(ends < flat.find(asks).unwrap(), "{asks}");
        }
        // What was drawn is taken from the button's own Card, at each way to the press.
        assert_eq!(this.matches("Tap::Drawn(drawn)").count(), 3);
        assert_eq!(this.matches("Tap::Drawn(shown.cloned())").count(), 1);
    }

    /// Attack: the first Card's page decided by this app's own count where tafs cloud said, or
    /// before tafs cloud was asked; a key's yes page shown twice once the Card's page drops out.
    #[test]
    fn the_first_cards_page_waits_for_tafs_clouds_word() {
        let code = include_str!("first_yes.rs");
        let code = &code[..code.find("#[cfg(test)]").unwrap()];
        let start = code.find("fn first(").unwrap();
        let first = &code[start..];
        let read = first
            .find("let read = glib::future_with_timeout(WAIT, asked)")
            .unwrap();
        let said = first
            .find("let said = tafs_core::first_welcome::first_card(read.as_ref());")
            .unwrap();
        let goes = first
            .find("let own = own.filter(|_| tafs_core::first_welcome::first_card_goes(said, list_first));")
            .unwrap();
        assert!(read < said && said < goes);
        assert!(first.contains("if had_card && own.is_none() && signer == Signer::Key {\n            return end(End::Approve);"));
        // Once tafs cloud said "done", the session asks no more, before any read.
        let mark = first.find("let own = own.filter(|_| FIRST_DONE.with(|f| f.borrow().as_deref() != Some(token)));").unwrap();
        assert!(mark < read);
        assert!(first.contains("if said == tafs_core::first_welcome::FirstCard::Done {\n            FIRST_DONE.with(|f| *f.borrow_mut() = Some(token.clone()));"));
        // With a Card to show, no shortcut skips the read.
        assert!(first
            .contains("if own.is_none() && READ.with(|r| r.borrow().as_deref() == Some(token)) {"));
        // Coach hands its count over, and no longer decides by it.
        let coach = include_str!("coach.rs");
        let coach = &coach[coach.find("    fn first_card(").unwrap()..];
        let coach = &coach[..coach.find("\n    }\n").unwrap()];
        assert!(coach.contains(".and_then(|d| own_card(&self.w, d)),"));
        // A draft with no Card to issue gets no page, whoever's first it is.
        assert!(coach.contains(".filter(|_| first_pages_shows(self.no_card(id)))"));
        assert_eq!(coach.matches("card_goes(").count(), 1);
    }
}
