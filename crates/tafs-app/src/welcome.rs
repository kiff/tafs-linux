//! The first window, before anyone is signed in, in two halves of the whole window as the Mac's
//! `SignInView`. On the left, **Sign in with KIFF**: its drawing, the one tick for the terms with
//! the privacy links and the age line, Continue (KIFF's sign-in in the browser, `app_sign_in`) and
//! the sample. On the right, **Sign in with your phone**, whose code waits on the same tick.

use adw::prelude::*;
use tafs_core::words::WordBook;

use crate::widgets::{outline, primary, text};

pub struct Welcome {
    pub root: adw::BreakpointBin,
    /// Why the welcome is open, when it's not the first time: KIFF ended the session.
    pub problem: gtk::Label,
    /// "The Terms changed since you ticked the box…", once KIFF said so.
    pub terms_changed: gtk::Label,
    /// The one tick: Continue and the phone wait on it; the sample never does.
    pub tick: gtk::CheckButton,
    /// Continue: KIFF's sign-in in the browser. Off until the box is ticked.
    pub sign_in: gtk::Button,
    pub sample: gtk::Button,
    /// While the browser has the sign-in: "Waiting for your browser…", in Continue's place.
    pub waiting: gtk::Box,
    /// "Open the browser again": the same attempt's page.
    pub open_again: gtk::Button,
    pub cancel: gtk::Button,
    /// The phone's half before there's a code: its drawing, its title and `pair`.
    pub phone_waits: gtk::Box,
    /// The phone's Continue: off until the tick, which shows the code by itself.
    pub pair: gtk::Button,
    /// Where the phone's code goes, once there's one (`pairing::body`).
    pub phone: gtk::Box,
}

impl Welcome {
    /// Continue, or the wait for the browser in its place.
    pub fn wait_for_browser(&self, waits: bool) {
        self.waiting.set_visible(waits);
        self.sign_in.set_visible(!waits);
    }
}

thread_local! {
    /// The welcome on screen's tick and "terms changed" line, for a screenshot that shows them.
    static LAST: std::cell::RefCell<Option<(gtk::CheckButton, gtk::Label, gtk::Button)>> =
        const { std::cell::RefCell::new(None) };
}

/// For a screenshot: the welcome ticked (`--page welcome-ticked`), or as KIFF left it when the
/// terms changed (`--page welcome-terms-changed`).
pub fn show_as(ticked: bool, terms_changed: bool) {
    LAST.with(|l| {
        if let Some((tick, changed, _)) = l.borrow().as_ref() {
            tick.set_active(ticked);
            changed.set_visible(terms_changed);
        }
    });
}

/// For a screenshot: ticked and Continue pressed (`--page welcome-waiting`), with nothing opened.
pub fn show_waiting() {
    show_as(true, false);
    let sign_in = LAST.with(|l| l.borrow().as_ref().map(|(_, _, b)| b.clone()));
    if let Some(b) = sign_in {
        b.emit_clicked();
    }
}

pub fn build(w: &WordBook) -> Welcome {
    let l = |k: &str| w.line(k).unwrap_or_else(|e| panic!("{e}"));
    let centred = |label: gtk::Label| {
        label.set_xalign(0.5);
        label.set_justify(gtk::Justification::Center);
        label
    };
    // Each half's content is centred, at most 400 wide.
    let column = |spacing: i32| {
        let c = gtk::Box::new(gtk::Orientation::Vertical, spacing);
        c.set_valign(gtk::Align::Center);
        c.set_halign(gtk::Align::Center);
        c.set_size_request(380, -1);
        c.set_margin_top(32);
        c.set_margin_bottom(32);
        c
    };

    // Sign in with KIFF. Board 1, first run (`Illustration.firstRun`): a card opening.
    let root = column(18);
    // Clear of the window's edge and of the phone's half, however wide the words are.
    root.set_margin_start(32);
    root.set_margin_end(32);
    root.append(&crate::illustrations::first_run());
    root.append(&centred(text(
        &l("sign_in.with_kiff"),
        30,
        700,
        &["tafs-ink"],
    )));

    // One tick for both Terms, each name a link; privacy as links below it, never ticked; and the
    // age line for this computer's country. The box is its own control, so a link opens its page
    // and never ticks it.
    let consent = gtk::Box::new(gtk::Orientation::Vertical, 10);
    let terms_changed = text(
        &l("onboarding.terms_changed"),
        14,
        600,
        &["tafs-amber-text"],
    );
    terms_changed.set_visible(false);
    consent.append(&terms_changed);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let tick = gtk::CheckButton::new();
    tick.set_valign(gtk::Align::Start);
    tick.update_property(&[gtk::accessible::Property::Label(
        &w.get(
            "onboarding.consent_tick",
            &[
                ("kiff_terms", &l("onboarding.kiff_terms")),
                ("tafs_terms", &l("onboarding.tafs_terms")),
            ],
        )
        .unwrap_or_else(|e| panic!("{e}")),
    )]);
    row.append(&tick);
    let language = w.language();
    let agree = linked(
        &w.get(
            "onboarding.consent_tick",
            &[("kiff_terms", "\u{1}"), ("tafs_terms", "\u{2}")],
        )
        .unwrap_or_else(|e| panic!("{e}")),
        &[
            (
                l("onboarding.kiff_terms"),
                tafs_core::onboarding::kiff_page(language, "terms"),
            ),
            (
                l("onboarding.tafs_terms"),
                tafs_core::account::terms_url(language),
            ),
        ],
        14,
        &["tafs-ink"],
    );
    agree.set_hexpand(true);
    row.append(&agree);
    consent.append(&row);
    consent.append(&linked(
        &w.get(
            "onboarding.privacy_links",
            &[("kiff_privacy", "\u{1}"), ("tafs_privacy", "\u{2}")],
        )
        .unwrap_or_else(|e| panic!("{e}")),
        &[
            (
                l("onboarding.kiff_privacy"),
                tafs_core::onboarding::kiff_page(language, "privacy"),
            ),
            (
                l("onboarding.tafs_privacy"),
                tafs_core::account::privacy_url(language),
            ),
        ],
        13,
        &["tafs-soft"],
    ));
    let ages = tafs_core::onboarding::MinimumAge::load(&WordBook::default_root());
    let region = tafs_core::onboarding::region_from_env();
    consent.append(&text(
        &tafs_core::onboarding::age_line(w, &ages, region.as_deref())
            .unwrap_or_else(|e| panic!("{e}")),
        12,
        400,
        &["tafs-dim"],
    ));
    root.append(&consent);

    let problem = text("", 14, 400, &["tafs-no"]);
    problem.set_visible(false);
    root.append(&problem);

    let sign_in = primary(&l("common.continue"));
    sign_in.set_sensitive(false);
    root.append(&sign_in);
    // The browser has the sign-in: said, with the page again for one opened out of sight, and
    // Cancel. A link that never comes back leaves this, never a silent Continue.
    let waiting = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.set_halign(gtk::Align::Center);
    let spinner = gtk::Spinner::new();
    spinner.start();
    row.append(&spinner);
    row.append(&text(
        &l("needs_you.waiting_for_browser"),
        14,
        400,
        &["tafs-soft"],
    ));
    waiting.append(&row);
    let open_again = outline(&l("connect.open_browser_again"));
    waiting.append(&open_again);
    let cancel = gtk::Button::with_label(&l("common.cancel"));
    cancel.add_css_class("tafs-link");
    cancel.set_halign(gtk::Align::Center);
    waiting.append(&cancel);
    waiting.set_visible(false);
    root.append(&waiting);
    let sample = outline(&l("sample.try_it"));
    root.append(&sample);

    // Sign in with your phone, on the raised colour. Its claim carries the version the tick agreed
    // to, so its code waits on the tick; until then its Continue is off.
    let phone_waits = column(18);
    let art = crate::connected::phone_art(150);
    art.set_halign(gtk::Align::Center);
    phone_waits.append(&art);
    phone_waits.append(&centred(text(
        &l("sign_in.with_phone"),
        30,
        700,
        &["tafs-ink"],
    )));
    let pair = primary(&l("common.continue"));
    pair.set_sensitive(false);
    phone_waits.append(&pair);
    let phone = gtk::Box::new(gtk::Orientation::Vertical, 0);
    phone.set_valign(gtk::Align::Center);
    phone.set_halign(gtk::Align::Center);
    phone.set_visible(false);
    let phone_half = gtk::Box::new(gtk::Orientation::Vertical, 0);
    phone_half.add_css_class("tafs-raised");
    phone_waits.set_vexpand(true);
    phone.set_vexpand(true);
    phone_half.append(&phone_waits);
    phone_half.append(&phone);
    {
        let (sign_in, pair) = (sign_in.clone(), pair.clone());
        tick.connect_toggled(move |t| {
            sign_in.set_sensitive(t.is_active());
            pair.set_sensitive(t.is_active());
        });
    }

    // Side by side, each half as wide as the other and the window's whole height; a narrow window
    // stacks them, and a short one scrolls.
    let halves = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    halves.set_homogeneous(true);
    halves.append(&root);
    halves.append(&phone_half);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_child(Some(&halves));
    crate::widgets::ground(&scroller);
    let root = adw::BreakpointBin::new();
    root.set_size_request(320, 400);
    root.set_child(Some(&scroller));
    let narrow = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        // Below both halves' least, with room to spare, as the sign-in sheet's.
        920.0,
        adw::LengthUnit::Px,
    ));
    narrow.add_setter(
        &halves,
        "orientation",
        Some(&gtk::Orientation::Vertical.to_value()),
    );
    narrow.add_setter(&halves, "homogeneous", Some(&false.to_value()));
    root.add_breakpoint(narrow);
    LAST.with(|l| *l.borrow_mut() = Some((tick.clone(), terms_changed.clone(), sign_in.clone())));
    Welcome {
        problem,
        terms_changed,
        tick,
        root,
        sign_in,
        sample,
        waiting,
        open_again,
        cancel,
        phone_waits,
        pair,
        phone,
    }
}

/// A line with links where its language puts them (`Legal.linked`): each `\u{1}`, `\u{2}`… in
/// `line` is the link of that number, drawn with its words, in the amber.
pub fn linked(line: &str, links: &[(String, String)], size: u32, classes: &[&str]) -> gtk::Label {
    let mut markup = String::new();
    for c in line.chars() {
        let n = c as usize;
        if (1..=links.len()).contains(&n) {
            let (words, url) = &links[n - 1];
            markup.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                gtk::glib::markup_escape_text(url),
                gtk::glib::markup_escape_text(words)
            ));
        } else {
            markup.push_str(&gtk::glib::markup_escape_text(&c.to_string()));
        }
    }
    let label = text("", size, 400, classes);
    label.set_markup(&format!("<span font=\"{size}px\">{markup}</span>"));
    label
}

#[cfg(test)]
mod tests {
    /// `App::show_welcome`, on one line each space, from main.rs.
    fn wiring() -> String {
        let main = include_str!("main.rs");
        let start = main.find("fn show_welcome(").unwrap();
        let body = &main[start..start + main[start..].find("\n    }\n").unwrap()];
        body.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// The phone's code is made only under the tick, with the version it agreed to, and taking the
    /// tick back ends both ways in: no claim or link back waits on terms no longer agreed to.
    #[test]
    fn the_phones_code_waits_on_the_tick_and_the_terms_it_agreed_to() {
        let body = wiring();
        let at = |what: &str| body.find(what).unwrap_or_else(|| panic!("{what}"));
        let ticked = at("if !ui.tick.is_active() || pairing.borrow().is_some() { return; }");
        let version = at("let Some(version) = agreed() else { return; };");
        assert!(ticked < version && version < at("pairing::after_tick("));
        assert!(at("pairing::after_tick(") < at("pairing::body("));
        assert_eq!(body.matches("pairing::body(").count(), 1);
        at("} else { // The tick taken back: nothing waits on terms no longer agreed to. stop_phone(); app_sign_in::stop(); ui.wait_for_browser(false); }");
    }

    /// Continue puts the phone's code aside and says it waits before the browser opens; Cancel and
    /// a sign-in that ended put Continue back, and Cancel's link back is never used.
    #[test]
    fn continue_says_it_waits_for_the_browser_and_one_way_waits_at_a_time() {
        let body = wiring();
        let at = |what: &str| body.find(what).unwrap_or_else(|| panic!("{what}"));
        let (aside, waits, begins) = (
            at("p.pause();"),
            at("ui.wait_for_browser(true);"),
            at("app_sign_in::begin("),
        );
        assert!(aside < waits && waits < begins);
        at("ui.cancel.connect_clicked(move |_| { app_sign_in::forget(); u.wait_for_browser(false); });");
        at("p.connect_restarted(move || { app_sign_in::forget(); u.wait_for_browser(false); });");
        at("ui.sign_in.set_sensitive(ui.tick.is_active()); ui.wait_for_browser(false);");
        at("app_sign_in::open_again(me.window.upcast_ref())");
    }

    /// Both ways in take the terms version from the tick itself, never from what a button looks like, and no
    /// page the command line names ticks it or starts one but for a screenshot.
    #[test]
    fn only_the_person_ticks_the_terms() {
        let main = include_str!("main.rs");
        let squashed = main.split_whitespace().collect::<Vec<_>>().join(" ");
        let body = &squashed[squashed.find("fn show_welcome(").unwrap()..];
        let body = &body[..body.find("fn present_pairing(").unwrap()];
        assert!(body.contains("if !ui.tick.is_active() { return None; } terms.borrow().clone()"));
        assert_eq!(
            body.matches("let Some(version) = agreed() else {").count(),
            2,
            "Continue, and the phone's"
        );
        assert_eq!(
            body.matches("let Some(version)").count(),
            2,
            "and no other way to one"
        );
        // The pages that tick, press or pair, each under the screenshot's own branch.
        let gate = squashed
            .find("app_state.show_welcome(); // A screenshot's alone")
            .unwrap();
        let shots = &squashed[gate..];
        let shots = &shots[..shots.find("(_, Some(kept)) =>").unwrap()];
        let opens = shots
            .find("if screenshot { match o.page.as_deref() {")
            .unwrap();
        for way in [
            "welcome::show_as(",
            "welcome::show_waiting(",
            "present_pairing(true)",
        ] {
            assert!(shots.find(way).unwrap() > opens, "{way}");
            assert_eq!(
                squashed.matches(way).count(),
                shots.matches(way).count(),
                "{way} elsewhere"
            );
        }
        // Each sign-in keeps its session in one of these two, and nowhere else.
        for (file, code) in [
            ("app_sign_in.rs", include_str!("app_sign_in.rs")),
            ("pairing.rs", include_str!("pairing.rs")),
        ] {
            assert_eq!(code.matches("crate::store::save(").count(), 1, "{file}");
        }
        for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if ["app_sign_in.rs", "pairing.rs", "store.rs", "welcome.rs"].contains(&name.as_str()) {
                continue;
            }
            assert!(
                !std::fs::read_to_string(&path)
                    .unwrap()
                    .contains("store::save("),
                "{name}"
            );
        }
    }
}
