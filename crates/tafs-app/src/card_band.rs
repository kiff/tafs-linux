//! The Card tab as the owner chose it ("Your hands, then its own", `design/card-tab-three-ways`, 28 December): the job, then the band with
//! what asks its person and what's left of each limit, then what goes ahead, then the foot. KIFF's lines and figures, drawn and never
//! worked out ([`InForce`]). A KIFF that can't say it leaves the tab as it was.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use gtk::{gio, glib};
use tafs_core::card_in_force::{folded, path, InForce};
use tafs_core::drafts::MayDoGroup;
use tafs_core::words::WordBook;

use crate::setup_pane::SetupSource;
use crate::taf::TafPage;
use crate::widgets::{outline, text};

thread_local! {
    /// `--card-lines <file>`: KIFF's answer for a screenshot. Nothing is asked.
    pub static FILE: RefCell<Option<std::path::PathBuf>> = const { RefCell::new(None) };
}

/// A column's least width: two stand side by side only where both have it.
const COLUMN: i32 = 330;

async fn read(source: &SetupSource, agent: &str) -> Option<InForce> {
    if let Some(file) = FILE.with(|f| f.borrow().clone()) {
        return InForce::read(200, &crate::setup_pane::file_answer(&file)?);
    }
    let SetupSource::Cloud {
        token, languages, ..
    } = source
    else {
        return None;
    };
    let (token, languages, path) = (token.clone(), languages.clone(), path(agent)?);
    let answer = gio::spawn_blocking(move || crate::kiff::kiff_get(&token, &languages, &path).ok())
        .await
        .ok()
        .flatten()?;
    InForce::read(answer.status, &answer.body)
}

/// The tab's top, hidden until KIFF's answer is there and can be drawn; `drawn` then takes the wallet's place away.
pub(crate) fn place(
    w: &Rc<WordBook>,
    t: &TafPage,
    open_coach: &Rc<dyn Fn()>,
    drawn: impl Fn() + 'static,
) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 14);
    b.set_widget_name("card.band");
    b.set_visible(false);
    if t.sample && FILE.with(|f| f.borrow().is_none()) {
        return b;
    }
    let says = Says {
        job: t.job.clone(),
        hours: t.next_run_line.clone(),
        manages: t.manages,
        issued_by: t.issued_by.clone(),
        ends: t
            .cards
            .first()
            .filter(|_| t.cards.len() == 1)
            .and_then(|c| c.ends(w, t.revoked).ok()),
        coach: (t.manages && t.may_use_coach).then(|| open_coach.clone()),
    };
    let (weak, w) = (b.downgrade(), w.clone());
    let (source, agent, cloud_id) = (t.setup.clone(), t.kiff_agent.clone(), t.cloud_id.clone());
    glib::spawn_future_local(async move {
        let Some(card) = read(&source, &agent).await else {
            return;
        };
        let Some(b) = weak.upgrade() else { return };
        let apps = draw(&w, &b, &card, &says);
        b.set_visible(true);
        drawn();
        // Its apps come from Setup's own read, after: the band waits for nothing else.
        if let Some(id) = cloud_id {
            if let Some(names) = crate::setup_pane::apps_of(&w, &source, &id).await {
                if !names.is_empty() {
                    let label = w.line("setup.connected_apps").unwrap_or_default();
                    foot_row(&apps, &label, &names.join(" · "));
                }
            }
        }
    });
    b
}

/// What the page knows of the taf beside KIFF's lines.
struct Says {
    job: String,
    hours: Option<String>,
    manages: bool,
    issued_by: String,
    /// "Ends" and its date, for a taf with one Card: two may end on two days.
    ends: Option<(String, String)>,
    coach: Option<Rc<dyn Fn()>>,
}

/// Every line under `v` wraps from a column's width on, and still takes all the room there is.
fn narrow_enough(v: &gtk::Widget) {
    if let Some(l) = v.downcast_ref::<gtk::Label>() {
        l.set_max_width_chars(24);
    }
    let mut c = v.first_child();
    while let Some(w) = c {
        narrow_enough(&w);
        c = w.next_sibling();
    }
}

fn foot_row(into: &gtk::Box, label: &str, words: &str) {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let l = gtk::Label::new(Some(label));
    l.set_valign(gtk::Align::Start);
    l.add_css_class("tafs-foot-label");
    row.append(&l);
    let v = text(words, 13, 400, &["tafs-soft"]);
    v.set_hexpand(true);
    row.append(&v);
    into.append(&row);
}

/// Draws it, and gives the place where its apps go.
fn draw(w: &Rc<WordBook>, b: &gtk::Box, card: &InForce, says: &Says) -> gtk::Box {
    let l = |k: &str| w.line(k).unwrap_or_default();
    let heading = |g: MayDoGroup| {
        card.heading(g).map(str::to_string).unwrap_or_else(|| {
            l(match g {
                MayDoGroup::GoesAhead => "may_do.goes_ahead",
                MayDoGroup::AsksFirst => "may_do.asks_first",
                MayDoGroup::HandsToYou => "may_do.hands_to_you",
                MayDoGroup::Cant => "may_do.cant",
            })
        })
    };
    if !says.job.is_empty() {
        b.append(&text(&says.job, 15, 600, &["tafs-ink"]));
    }
    if let Some(hours) = &says.hours {
        b.append(&text(hours, 14, 400, &["tafs-soft"]));
    }
    let columns = gtk::FlowBox::new();
    columns.set_selection_mode(gtk::SelectionMode::None);
    columns.set_min_children_per_line(1);
    columns.set_max_children_per_line(2);
    columns.set_column_spacing(20);
    columns.set_row_spacing(14);
    let put = |v: &gtk::Box| {
        v.set_size_request(COLUMN, -1);
        v.set_valign(gtk::Align::Start);
        // A long line wraps in its column. By its own whole length it would push the other column below it.
        narrow_enough(v.upcast_ref());
        crate::widgets::in_row(&columns, v);
    };

    // The band: never gone, and calm where nothing asks.
    let band = gtk::Box::new(gtk::Orientation::Vertical, 8);
    band.add_css_class("tafs-band");
    let calm = card.calm();
    if calm {
        band.add_css_class("calm");
    }
    let head = |words: &str, tone: &str| {
        let t = text(words, 13, 700, &[tone]);
        t.set_accessible_role(gtk::AccessibleRole::Heading);
        t
    };
    if let Some(unread) = &card.unread {
        band.append(&text(unread, 17, 600, &["tafs-ink"]));
    }
    if let Some(none) = &card.asks_none {
        band.append(&text(none, 19, 700, &["tafs-ink"]));
    }
    for group in [MayDoGroup::AsksFirst, MayDoGroup::HandsToYou] {
        let mut lines = card.of(group).peekable();
        if lines.peek().is_none() {
            continue;
        }
        if !calm {
            band.append(&head(&heading(group).to_uppercase(), "tafs-amber-text"));
        }
        for line in lines {
            // What a line folds is still a line of what asks: it stands, smaller.
            let (size, weight, tone) = if line.folded || calm {
                (13, 400, "tafs-soft")
            } else {
                (19, 700, "tafs-ink")
            };
            band.append(&text(&line.words, size, weight, &[tone]));
        }
    }
    if let Some(only) = &card.only_reads {
        band.append(&text(only, 15, 500, &["tafs-ink"]));
    }
    for left in &card.left {
        let m = gtk::Box::new(gtk::Orientation::Vertical, 6);
        m.add_css_class("tafs-band-meter");
        m.append(&text(&left.words, 19, 700, &["tafs-ok"]));
        let bar = gtk::ProgressBar::new();
        bar.add_css_class("tafs-meter");
        bar.set_fraction(left.share);
        // The words above say it; the bar is their picture.
        bar.set_accessible_role(gtk::AccessibleRole::Presentation);
        m.append(&bar);
        if let Some(of) = &left.of {
            m.append(&text(of, 13, 400, &["tafs-soft"]));
        }
        band.append(&m);
    }
    if says.manages && card.asks_none.is_some() {
        band.append(&text(
            &l("taf.halt_any_time_below"),
            13,
            400,
            &["tafs-soft"],
        ));
    }
    put(&band);

    let own = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let ahead: Vec<_> = card.of(MayDoGroup::GoesAhead).collect();
    if !ahead.is_empty() {
        own.append(&head(
            &heading(MayDoGroup::GoesAhead).to_uppercase(),
            "tafs-soft",
        ));
        let (stand, more) = folded(ahead.len());
        let rest = gtk::Box::new(gtk::Orientation::Vertical, 6);
        for (i, line) in ahead.iter().enumerate() {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            let dot = gtk::Label::new(Some("•"));
            dot.set_valign(gtk::Align::Start);
            dot.set_accessible_role(gtk::AccessibleRole::Presentation);
            row.append(&dot);
            row.append(&text(&line.words, 15, 400, &["tafs-ink"]));
            if i < stand {
                own.append(&row);
            } else {
                rest.append(&row);
            }
        }
        if more > 0 {
            let open = gtk::Button::with_label(
                &w.count("card.more", more as i64, &[]).unwrap_or_default(),
            );
            open.add_css_class("tafs-link");
            open.set_halign(gtk::Align::Start);
            open.set_widget_name("card.more");
            rest.set_visible(false);
            let shown = rest.clone();
            open.connect_clicked(move |b| {
                shown.set_visible(true);
                b.set_visible(false);
            });
            own.append(&rest);
            own.append(&open);
        }
        own.append(&crate::connect::separator());
    }
    let foot = gtk::Box::new(gtk::Orientation::Vertical, 4);
    for line in card.of(MayDoGroup::Cant) {
        foot_row(&foot, &heading(MayDoGroup::Cant), &line.words);
    }
    let apps = gtk::Box::new(gtk::Orientation::Vertical, 0);
    foot.append(&apps);
    foot_row(&foot, &l("card.issued_by"), &says.issued_by);
    if let Some((label, when)) = &says.ends {
        foot_row(&foot, label, when);
    }
    own.append(&foot);
    if let Some(coach) = &says.coach {
        let change = outline(&l("taf.change_with_coach"));
        change.set_widget_name("card.change");
        change.set_margin_top(8);
        let coach = coach.clone();
        change.connect_clicked(move |_| coach());
        own.append(&change);
    }
    put(&own);
    b.append(&columns);
    apps
}

#[cfg(test)]
mod tests {
    /// Attack: the app says by itself that nothing asks, or takes the wallet away with nothing in its place.
    #[test]
    fn it_says_only_what_kiff_says() {
        let this = include_str!("card_band.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        assert!(this.contains("if let Some(none) = &card.asks_none {"));
        assert!(this.contains("if let Some(only) = &card.only_reads {"));
        let (stops, takes) = (
            this.find("read(&source, &agent).await else {").unwrap(),
            this.find("        drawn();").unwrap(),
        );
        assert!(stops < takes);
        assert_eq!(this.matches("drawn();").count(), 1);
        // The band is put before any question of what's in it.
        assert_eq!(this.matches("put(&band);").count(), 1);
    }
}
