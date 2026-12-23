//! The first two screens after signing in ("Hi, I'm a taf", "Coach gets me ready"), and again from
//! How tafs works (`HowTafsWorksView`, in Account). The pages, their order and their words are the
//! shared flow's (`tafs_core::first_pages`); here is only how Linux draws them.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use tafs_core::first_pages::{self, Button, Page, Signer, To, When};
use tafs_core::words::WordBook;

use crate::widgets::{eyebrow, panel, primary, text};

/// The two pages over the window, from the one called `start`. `done` runs once, however they're
/// left: the last button, Skip, Escape or the window's own close.
pub fn present(
    window: &impl IsA<gtk::Widget>,
    w: Rc<WordBook>,
    start: &str,
    done: impl Fn() + 'static,
) {
    let pages = first_pages::at(When::SignedIn);
    let at = Rc::new(Cell::new(
        pages.iter().position(|p| p.id == start).unwrap_or(0),
    ));
    let dialog = adw::Dialog::new();
    dialog.set_content_width(520);
    dialog.set_content_height(720);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 20);
    root.set_margin_start(24);
    root.set_margin_end(24);
    root.set_margin_top(16);
    root.set_margin_bottom(24);
    // The ground fills the dialog to its edges, margins and all.
    let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
    frame.append(&root);
    crate::widgets::ground(&frame);

    let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let back = gtk::Button::with_label(&w.line("common.back").unwrap_or_default());
    back.add_css_class("tafs-link");
    let leave = gtk::Button::new();
    leave.add_css_class("tafs-link");
    leave.set_hexpand(true);
    leave.set_halign(gtk::Align::End);
    top.append(&back);
    top.append(&leave);
    root.append(&top);

    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.set_vexpand(true);
    root.append(&page);

    let dots = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    dots.set_halign(gtk::Align::Center);
    dots.set_accessible_role(gtk::AccessibleRole::Presentation);
    let dot_widgets: Vec<gtk::Box> = pages
        .iter()
        .map(|_| {
            let d = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            d.add_css_class("tafs-point");
            d.set_size_request(8, 8);
            dots.append(&d);
            d
        })
        .collect();
    root.append(&dots);
    let go = primary("");
    root.append(&go);

    let show: Rc<dyn Fn()> = {
        let (w, at, pages) = (w.clone(), at.clone(), pages.clone());
        let (page, back, leave, go) = (page.clone(), back.clone(), leave.clone(), go.clone());
        Rc::new(move || {
            let p = pages[at.get()];
            while let Some(c) = page.first_child() {
                page.remove(&c);
            }
            // These two pages say the same whatever will sign.
            page.append(&drawn(&w, p, Signer::Phone, None));
            back.set_visible(p.back.is_some());
            leave.set_label(&said(&w, &p.leave));
            go.set_label(&said(&w, &p.go));
            for (i, d) in dot_widgets.iter().enumerate() {
                let (on, off) = if i == at.get() {
                    ("amber", "dim")
                } else {
                    ("dim", "amber")
                };
                d.add_css_class(on);
                d.remove_css_class(off);
            }
        })
    };
    show();

    // A button leads to another page of these two, or out of them, to Coach.
    let follow: Rc<dyn Fn(&To)> = {
        let (dialog, at, pages, show) = (dialog.clone(), at.clone(), pages.clone(), show.clone());
        Rc::new(move |to| {
            let next = match to {
                To::Page(id) => pages.iter().position(|p| p.id == *id),
                _ => None,
            };
            match next {
                Some(i) => {
                    at.set(i);
                    show();
                }
                None => {
                    dialog.close();
                }
            }
        })
    };
    {
        let (follow, at, pages) = (follow.clone(), at.clone(), pages.clone());
        go.connect_clicked(move |_| follow(&pages[at.get()].go.to));
    }
    {
        let (follow, at, pages) = (follow.clone(), at.clone(), pages.clone());
        leave.connect_clicked(move |_| follow(&pages[at.get()].leave.to));
    }
    back.connect_clicked(move |_| {
        if let Some(id) = &pages[at.get()].back {
            follow(&To::Page(id.clone()));
        }
    });
    dialog.set_default_widget(Some(&go));
    dialog.connect_closed(move |_| done());
    dialog.set_child(Some(&frame));
    dialog.present(Some(window));
}

fn said(w: &WordBook, b: &Button) -> String {
    b.words
        .as_ref()
        .and_then(|k| w.line(k).ok())
        .unwrap_or_default()
}

/// A page: its picture on its own ground, its title, its paragraphs and its note, in the words for
/// the device that will sign. `own`: the taf's own Card, in the picture's place.
pub fn drawn(w: &WordBook, p: &Page, signer: Signer, own: Option<gtk::Widget>) -> gtk::Box {
    let l = |k: &str| w.line(k).unwrap_or_else(|e| panic!("{e}"));
    let page = gtk::Box::new(gtk::Orientation::Vertical, 20);
    let ground = gtk::Box::new(gtk::Orientation::Vertical, 0);
    ground.add_css_class("tafs-first-picture");
    ground.add_css_class(&p.picture);
    let picture: gtk::Widget = if let Some(own) = own {
        own
    } else if p.when == When::FirstYes {
        match signer {
            Signer::Key => crate::connected::key_art(180).upcast(),
            Signer::Phone => crate::connected::phone_art(180).upcast(),
        }
    } else if p.chat.is_empty() {
        // The taf at its happiest (Success's still), as the approved picture has it.
        let taf = gtk::Image::from_resource("/dev/kiff/tafs/mascot/success.png");
        taf.set_pixel_size(220);
        taf.set_accessible_role(gtk::AccessibleRole::Presentation);
        taf.upcast()
    } else {
        chat(p, &l).upcast()
    };
    if p.when != When::FirstCard {
        ground.set_size_request(-1, 280);
        picture.set_vexpand(true);
        picture.set_valign(gtk::Align::Center);
    }
    ground.append(&picture);
    page.append(&ground);
    let said = p.words(signer);
    let words = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let title = text(&l(&said.title), 28, 700, &["tafs-ink"]);
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    words.append(&title);
    for line in &said.body {
        words.append(&text(&l(line), 16, 400, &["tafs-soft"]));
    }
    if let Some(note) = &said.note {
        let p = panel(false);
        p.append(&text(&l(&note.title), 15, 600, &["tafs-ok"]));
        p.append(&text(&l(&note.body), 14, 400, &["tafs-ink"]));
        words.append(&p);
    }
    page.append(&words);
    page
}

/// The example chat: the person's lines at the end, Coach's at the start under its name.
fn chat(p: &Page, l: &dyn Fn(&str) -> String) -> gtk::Box {
    let lines = gtk::Box::new(gtk::Orientation::Vertical, 10);
    for s in &p.chat {
        let coach = s.from == "coach";
        let bubble = gtk::Box::new(gtk::Orientation::Vertical, 2);
        bubble.add_css_class("tafs-first-said");
        bubble.add_css_class(if coach { "coach" } else { "person" });
        bubble.set_halign(if coach {
            gtk::Align::Start
        } else {
            gtk::Align::End
        });
        if coach {
            bubble.append(&text(&l("coach.title"), 12, 600, &["tafs-amber-text"]));
        }
        let ink: &[&str] = if coach { &["tafs-ink"] } else { &[] };
        let line = text(&l(&s.words), 15, 400, ink);
        line.set_max_width_chars(30);
        bubble.append(&line);
        lines.append(&bubble);
    }
    lines
}

thread_local! {
    /// Where How tafs works reads whether Chrome and code sign-in apply: the shell's sources, set
    /// as it's built (`help_reads`). None before, or signed out: neither section shows.
    static HELP_READS: std::cell::RefCell<Option<HelpReads>> = const { std::cell::RefCell::new(None) };
}

/// The reads How tafs works makes when it opens (the iPad's `.task`: `loadCodeSignIn`,
/// `refreshChromes`).
#[derive(Clone)]
pub struct HelpReads {
    pub chrome: crate::chrome::ChromeSource,
    pub code: Option<crate::ai_consent::Source>,
}

/// The shell's planque source (this computer's kept session), for reads made outside Account:
/// the tools' titles in a taf's chat. None before the shell, or signed out.
pub fn chrome_source() -> Option<crate::chrome::ChromeSource> {
    HELP_READS.with(|h| h.borrow().as_ref().map(|r| r.chrome.clone()))
}

/// The shell's sources, for How tafs works wherever it opens.
pub fn help_reads(r: HelpReads) {
    HELP_READS.with(|h| *h.borrow_mut() = Some(r));
}

/// One of How tafs works' sections: the iPad's list header, then a panel with its two lines.
fn help_section(s: &tafs_core::onboarding::HelpSection, name: &str) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    section.set_widget_name(name);
    section.append(&eyebrow(&s.title, false));
    let p = panel(false);
    p.append(&text(&s.lead, 15, 400, &["tafs-soft"]));
    p.append(&text(&s.more, 14, 400, &["tafs-dim"]));
    section.append(&p);
    section
}

/// How tafs works' section on approving with a security key: its title, then the two lines.
fn security_key_section(w: &WordBook) -> gtk::Box {
    let l = |k: &str| w.line(k).unwrap_or_else(|e| panic!("{e}"));
    let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    section.set_widget_name("how-it-works.security-key");
    // The iPad's section header, as Linux draws one.
    section.append(&eyebrow(&l("help.security_key_title"), false));
    let p = panel(false);
    p.append(&text(&l("help.security_key_lead"), 15, 400, &["tafs-soft"]));
    p.append(&text(&l("help.security_key_use"), 14, 400, &["tafs-dim"]));
    section.append(&p);
    section
}

/// How tafs works (Account): the first two pages again, each opening where it's tapped, and the
/// privacy and terms pages, KIFF's and tafs's, each titled as its page is.
pub fn how_it_works(window: &impl IsA<gtk::Widget>, w: Rc<WordBook>) {
    let l = |k: &str| w.line(k).unwrap_or_else(|e| panic!("{e}"));
    let dialog = adw::Dialog::new();
    dialog.set_title(&l("onboarding.how_it_works"));
    dialog.set_content_width(480);
    dialog.set_content_height(560);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 18);
    root.set_margin_start(20);
    root.set_margin_end(20);
    root.set_margin_top(12);
    root.set_margin_bottom(20);
    let cards = gtk::ListBox::new();
    cards.add_css_class("tafs-group");
    cards.set_selection_mode(gtk::SelectionMode::None);
    for page in first_pages::at(When::SignedIn) {
        let row = adw::ActionRow::builder()
            .title(l(&page.words(Signer::Phone).title))
            .activatable(true)
            .build();
        row.add_suffix(&gtk::Image::from_icon_name("go-next-symbolic"));
        let (w, window) = (w.clone(), window.clone().upcast::<gtk::Widget>());
        row.connect_activated(move |_| present(&window, w.clone(), &page.id, || {}));
        cards.append(&row);
    }
    root.append(&cards);
    // Chrome's and code sign-in's sections, each once its read says it applies, in the iPad's
    // order; until then (and when neither does) nothing holds their place.
    let chrome_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let code_slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&chrome_slot);
    root.append(&code_slot);
    if let Some(reads) = HELP_READS.with(|h| h.borrow().clone()) {
        let w = w.clone();
        let (chrome_slot, code_slot) = (chrome_slot.downgrade(), code_slot.downgrade());
        gtk::glib::spawn_future_local(async move {
            let words = (*w).clone();
            let (chrome, code) = (reads.chrome.clone(), reads.code.clone());
            let read = gtk::gio::spawn_blocking(move || {
                (
                    crate::chrome::offered(&words, &chrome),
                    code.is_some_and(|c| crate::code_sign_in::available(&c, &words)),
                )
            })
            .await;
            let Ok((chrome, code)) = read else {
                return;
            };
            if let (true, Some(slot), Ok(s)) = (
                chrome,
                chrome_slot.upgrade(),
                tafs_core::onboarding::chrome_help(&w),
            ) {
                slot.append(&help_section(&s, "how-it-works.chrome"));
            }
            if let (true, Some(slot), Ok(s)) = (
                code,
                code_slot.upgrade(),
                tafs_core::onboarding::code_help(&w),
            ) {
                slot.append(&help_section(&s, "how-it-works.code"));
            }
        });
    }
    // Approving here needs a security key on Linux (tafs#1848's Help): its title, what it is,
    // and how it's used. The iPad has no section of its own: it approves with Face ID.
    root.append(&security_key_section(&w));
    let legal = gtk::ListBox::new();
    legal.add_css_class("tafs-group");
    legal.set_selection_mode(gtk::SelectionMode::None);
    let lang = w.language();
    for (key, url) in [
        (
            "onboarding.row_kiff_privacy",
            tafs_core::onboarding::kiff_page(lang, "privacy"),
        ),
        (
            "onboarding.row_tafs_privacy",
            tafs_core::account::privacy_url(lang),
        ),
        (
            "onboarding.row_kiff_terms",
            tafs_core::onboarding::kiff_page(lang, "terms"),
        ),
        (
            "onboarding.row_tafs_terms",
            tafs_core::account::terms_url(lang),
        ),
    ] {
        let title = tafs_core::account::legal_label(&w, key).unwrap_or_else(|e| panic!("{e}"));
        let row = adw::ActionRow::builder()
            .title(title)
            .activatable(true)
            .build();
        row.add_css_class("amber");
        row.connect_activated(move |r| {
            let window = r.root().and_then(|r| r.downcast::<gtk::Window>().ok());
            gtk::UriLauncher::new(&url).launch(
                window.as_ref(),
                gtk::gio::Cancellable::NONE,
                |_| {},
            );
        });
        legal.append(&row);
    }
    root.append(&legal);
    let header = adw::HeaderBar::new();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    // With the security key's section, the page can be taller than the dialog: it scrolls.
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&root));
    toolbar.set_content(Some(&scroller));
    crate::widgets::ground(&toolbar);
    dialog.set_child(Some(&toolbar));
    dialog.present(Some(window));
}
