//! The Record beside the sidebar (`RecordView`): every call each taf made, by day, newest first,
//! narrowed to one taf and a filter; a day's reads folded into one line.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use gtk::prelude::*;
use tafs_core::record::{days, spent, Entry, Filter, Kind, Tone};
use tafs_core::words::{upper, WordBook};

use crate::widgets::{one_line, text};

/// A taf as the chips and rows name it: its key, name and colour.
#[derive(Clone)]
pub struct Taf {
    pub key: String,
    pub name: String,
    pub color: i64,
}

/// What the page reads: the Record, the tafs, and which held calls KIFF still holds.
pub struct RecordData {
    pub entries: Vec<Entry>,
    /// Why what happened couldn't be read, if it couldn't.
    pub unread: Option<String>,
    /// Nothing is read yet: neither lines nor that there are none.
    pub reading: bool,
    pub tafs: Vec<Taf>,
    /// `isWaiting`: whether a held line's call is still held.
    pub waiting: Rc<dyn Fn(&Entry) -> bool>,
    /// Signed in with KIFF: the search across the person's tafs.
    pub search: Option<Rc<crate::record_search::SearchSource>>,
    /// Signed in, for whoever sees every taf's Record: the receipts export.
    pub receipts: Option<Rc<crate::receipts::ReceiptsSource>>,
    /// Signed in with KIFF: where a line's receipt is read, for its sheet.
    pub receipt: Option<Rc<crate::receipt_sheet::ReceiptSource>>,
}

/// What stands where no line does: why the Record couldn't be read, else that there's nothing: yet, or `chosen` as it is.
pub fn nothing(w: &WordBook, unread: Option<&str>, chosen: bool) -> String {
    match (unread, chosen) {
        (Some(why), _) => {
            let what = w.line("record.title").unwrap_or_default();
            w.get(
                "common.could_not_read_why",
                &[("what", &what), ("why", why)],
            )
        }
        (None, false) => w.line("common.nothing_yet"),
        (None, true) => w.line("record.nothing_here"),
    }
    .unwrap_or_default()
}

/// [`nothing`] on its page: with Try again beside a Record that couldn't be read, which reads the account's lists anew. The
/// page is drawn again with what comes (`shell::Now::outdates`).
fn nothing_box(w: &WordBook, unread: Option<&str>, chosen: bool) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
    b.append(&text(&nothing(w, unread, chosen), 14, 400, &["tafs-dim"]));
    if unread.is_some() {
        let again = crate::widgets::outline(&w.line("common.try_again").unwrap_or_default());
        again.set_widget_name("record.try-again");
        again.set_halign(gtk::Align::Start);
        again.set_hexpand(false);
        // A read that fails draws no page anew, so the button comes back by itself.
        again.connect_clicked(|b| {
            b.set_sensitive(false);
            crate::shell::home_moved();
            let b = b.downgrade();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_secs(30), move || {
                if let Some(b) = b.upgrade() {
                    b.set_sensitive(true);
                }
            });
        });
        b.append(&again);
    }
    b
}

/// Draws the chips and the days again, after a choice.
type Redraw = Rc<dyn Fn()>;

struct State {
    filter: Filter,
    taf: Option<String>,
    open_reads: BTreeSet<String>,
}

/// `open_taf`: a taf's page, by its key, for a receipt's "Open in the taf's chat".
pub fn page(w: Rc<WordBook>, data: Rc<RecordData>, open_taf: Rc<dyn Fn(String)>) -> gtk::Widget {
    // A screenshot's open receipt (`--page receipt:<id>`), once the page is on screen.
    let shot = data
        .receipt
        .as_ref()
        .and_then(|r| r.open.clone())
        .and_then(|id| data.entries.iter().find(|e| e.id == id).cloned())
        .map(|e| (e, open_taf.clone()));
    let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    let l = |k: &str| w.line(k).unwrap_or_default();
    let title = text(&l("record.title"), 34, 700, &["tafs-ink"]);
    title.set_width_chars(16);
    column.append(&title);
    column.append(&text(&l("record.lead"), 14, 400, &["tafs-soft"]));

    let tafs_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let tafs_scroll = gtk::ScrolledWindow::new();
    tafs_scroll.set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Never);
    tafs_scroll.set_child(Some(&tafs_row));
    let filters_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 10);
    // Signed in: the search box, and while a search is shown, it stands in for the list.
    if let Some(source) = &data.search {
        let (a, b, c) = (tafs_scroll.clone(), filters_row.clone(), list.clone());
        let showing: Rc<dyn Fn(bool)> = Rc::new(move |searching| {
            a.set_visible(!searching);
            b.set_visible(!searching);
            c.set_visible(!searching);
        });
        let ui = crate::record_search::build(w.clone(), source.clone(), showing);
        column.append(&ui.entry);
        if let Some(r) = &data.receipts {
            column.append(&crate::receipts::row(w.clone(), r.clone()));
        }
        column.append(&ui.results);
    }
    column.append(&tafs_scroll);
    column.append(&filters_row);
    column.append(&list);

    let state = Rc::new(RefCell::new(State {
        filter: Filter::All,
        taf: None,
        open_reads: BTreeSet::new(),
    }));
    let draw: Rc<RefCell<Option<Redraw>>> = Rc::new(RefCell::new(None));
    let redraw = {
        let draw = draw.clone();
        move || {
            let f = draw.borrow().clone();
            if let Some(f) = f {
                f();
            }
        }
    };
    let redraw: Rc<dyn Fn()> = Rc::new(redraw);

    *draw.borrow_mut() = Some(Rc::new({
        let (w, data, state, tafs_row, filters_row, list, redraw) = (
            w.clone(),
            data.clone(),
            state.clone(),
            tafs_row.clone(),
            filters_row.clone(),
            list.clone(),
            redraw.clone(),
        );
        move || {
            clear(&tafs_row);
            clear(&filters_row);
            clear(&list);
            let s = state.borrow();
            // "All tafs", then one chip a taf with its colour.
            let all = chip(
                &w.line("record.all_tafs").unwrap_or_default(),
                None,
                s.taf.is_none(),
            );
            {
                let (state, redraw) = (state.clone(), redraw.clone());
                all.connect_clicked(move |_| {
                    state.borrow_mut().taf = None;
                    redraw();
                });
            }
            tafs_row.append(&all);
            for t in &data.tafs {
                let c = chip(&t.name, Some(t.color), s.taf.as_deref() == Some(&t.key));
                let (state, redraw, key) = (state.clone(), redraw.clone(), t.key.clone());
                c.connect_clicked(move |_| {
                    state.borrow_mut().taf = Some(key.clone());
                    redraw();
                });
                tafs_row.append(&c);
            }
            for f in Filter::ALL {
                let c = chip(&f.title(&w).unwrap_or_default(), None, s.filter == f);
                let (state, redraw) = (state.clone(), redraw.clone());
                c.connect_clicked(move |_| {
                    state.borrow_mut().filter = f;
                    redraw();
                });
                filters_row.append(&c);
            }
            let now = chrono::Local::now();
            let shown =
                days(&w, &data.entries, s.filter, s.taf.as_deref(), now).unwrap_or_default();
            for day in &shown {
                let all: Vec<&Entry> = day.lines.iter().chain(day.reads.iter()).copied().collect();
                let heading = match spent(&w, &all).ok().flatten() {
                    Some(sum) => format!("{} · {sum}", day.title),
                    None => day.title.clone(),
                };
                let h = gtk::Label::new(Some(&upper(&heading)));
                h.set_xalign(0.0);
                h.add_css_class("tafs-day");
                crate::widgets::plain_if_ideographic(&h, &heading);
                h.set_margin_top(6);
                list.append(&h);
                for e in &day.lines {
                    list.append(&line(&w, &data, &open_taf, e));
                }
                if !day.reads.is_empty() {
                    let key = day.title.clone();
                    let open = s.open_reads.contains(&key);
                    if open {
                        for e in &day.reads {
                            list.append(&line(&w, &data, &open_taf, e));
                        }
                    }
                    let words = format!(
                        "· {} · {}",
                        w.count("record.reads", day.reads.len() as i64, &[])
                            .unwrap_or_default(),
                        w.line(if open { "record.hide" } else { "record.show" })
                            .unwrap_or_default()
                    );
                    let b = gtk::Button::with_label(&words);
                    b.add_css_class("tafs-reads");
                    b.set_halign(gtk::Align::Start);
                    let (state, redraw) = (state.clone(), redraw.clone());
                    b.connect_clicked(move |_| {
                        let mut s = state.borrow_mut();
                        if !s.open_reads.remove(&key) {
                            s.open_reads.insert(key.clone());
                        }
                        drop(s);
                        redraw();
                    });
                    list.append(&b);
                }
            }
            if data.reading {
                list.append(&crate::widgets::reading());
            } else if shown.is_empty() {
                let chosen = s.filter != Filter::All || s.taf.is_some();
                let e = nothing_box(&w, data.unread.as_deref(), chosen);
                e.set_margin_top(8);
                list.append(&e);
            }
        }
    }));
    redraw();

    column.set_valign(gtk::Align::Start);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_child(Some(&column));
    scroller.set_vexpand(true);
    crate::widgets::ground(&scroller);
    if let Some((e, open_taf)) = shot {
        let (w, data, done) = (w.clone(), data.clone(), std::cell::Cell::new(false));
        scroller.connect_map(move |s| {
            if done.replace(true) {
                return;
            }
            let name = data
                .tafs
                .iter()
                .find(|t| t.key == e.taf)
                .map(|t| t.name.clone());
            crate::receipt_sheet::present(
                w.clone(),
                data.receipt.clone(),
                e.clone(),
                name,
                open_taf.clone(),
                None,
                s,
            );
        });
    }
    scroller.upcast()
}

fn clear(b: &gtk::Box) {
    while let Some(c) = b.first_child() {
        b.remove(&c);
    }
}

/// A chip; the chosen one inverts: ink fill, the background's colour for its words.
pub(crate) fn chip(title: &str, dot: Option<i64>, selected: bool) -> gtk::Button {
    let b = gtk::Button::new();
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if let Some(color) = dot {
        let d = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        d.add_css_class("tafs-taf-dot");
        d.add_css_class(&crate::style::avatar_class(color));
        d.set_size_request(8, 8);
        d.set_valign(gtk::Align::Center);
        inner.append(&d);
    }
    inner.append(&gtk::Label::new(Some(title)));
    b.set_child(Some(&inner));
    b.add_css_class("tafs-chip-button");
    if selected {
        b.add_css_class("selected");
    }
    b.update_state(&[gtk::accessible::State::Selected(Some(selected))]);
    b
}

/// A line as the Record lists it: a button opening its receipt (`ReceiptView`), except a line
/// in tafs itself, which has none.
fn line(
    w: &Rc<WordBook>,
    data: &Rc<RecordData>,
    open_taf: &Rc<dyn Fn(String)>,
    e: &Entry,
) -> gtk::Widget {
    let (r, label) = row(w, data, e);
    if e.kind == Kind::InTafs {
        return r.upcast();
    }
    let b = gtk::Button::new();
    b.add_css_class("flat");
    b.add_css_class("tafs-record-line");
    b.set_child(Some(&r));
    b.update_property(&[gtk::accessible::Property::Label(&label)]);
    let (w, data, open_taf, e) = (w.clone(), data.clone(), open_taf.clone(), e.clone());
    b.connect_clicked(move |b| {
        let name = data
            .tafs
            .iter()
            .find(|t| t.key == e.taf)
            .map(|t| t.name.clone());
        crate::receipt_sheet::present(
            w.clone(),
            data.receipt.clone(),
            e.clone(),
            name,
            open_taf.clone(),
            None,
            b,
        );
    });
    b.upcast()
}

/// `RecordRow`: the kind's dot, "Taf · title · amount", its time, and what became of it.
fn row(w: &WordBook, data: &RecordData, e: &Entry) -> (gtk::Box, String) {
    let r = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    r.add_css_class("tafs-record-row");
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("tafs-kind-dot");
    dot.add_css_class(match e.kind.tone() {
        Tone::Ok => "ok",
        Tone::Amber => "amber",
        Tone::No => "no",
        Tone::Dim => "dim",
    });
    dot.set_size_request(9, 9);
    dot.set_valign(gtk::Align::Start);
    dot.set_margin_top(6);
    r.append(&dot);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 4);
    v.set_hexpand(true);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let title = e.title_with_amount(w).unwrap_or_else(|_| e.title.clone());
    let named = match data.tafs.iter().find(|t| t.key == e.taf) {
        Some(t) => {
            let d = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            d.add_css_class("tafs-taf-dot");
            d.add_css_class(&crate::style::avatar_class(t.color));
            d.set_size_request(8, 8);
            d.set_valign(gtk::Align::Center);
            head.append(&d);
            format!("{} · {title}", t.name)
        }
        None => title,
    };
    let t = one_line(&named, 14, 600, &["tafs-ink"]);
    t.set_hexpand(true);
    head.append(&t);
    // `zonedShortTime`: with the account zone's name when it isn't this computer's.
    let time = gtk::Label::new(Some(&tafs_core::account_time::zoned_short_time(
        w.language(),
        &e.at,
    )));
    time.add_css_class("tafs-mono");
    time.add_css_class("tafs-dim");
    time.add_css_class("tafs-time");
    head.append(&time);
    v.append(&head);
    let detail = e
        .row_detail(w, (data.waiting)(e))
        .unwrap_or_else(|_| e.detail.clone());
    v.append(&text(&detail, 13, 400, &["tafs-soft"]));
    // KIFF says its receipt is signed; the sheet's own check is what checks it.
    if e.receipt.as_ref().is_some_and(|r| r.status == "signed") {
        let mark = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        let icon = gtk::Image::from_icon_name(crate::widgets::icon_for("doc.text"));
        icon.set_pixel_size(12);
        icon.add_css_class("tafs-ok");
        mark.append(&icon);
        mark.append(&text(
            &w.line("receipt.kiff_receipt").unwrap_or_default(),
            12,
            400,
            &["tafs-ok"],
        ));
        v.append(&mark);
    }
    r.append(&v);
    let label = format!("{named}, {detail}");
    r.update_property(&[gtk::accessible::Property::Label(&label)]);
    (r, label)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Attack: Try again is pressed, the Record is read, and the page goes on saying that it couldn't be.
    #[test]
    fn a_record_read_after_all_is_drawn_and_one_in_use_stays() {
        let shell = include_str!("shell.rs");
        let rule = &shell[shell.find("fn outdates(").unwrap()..];
        let rule = &rule[..rule.find("\n    }\n").unwrap()];
        let record = &rule[rule.find("Selection::Record => {").unwrap()..];
        assert!(record
            .contains("was_.record.unread.is_some() && now.record.unread != was_.record.unread"));
    }

    /// Attack: KIFF doesn't answer with what happened, and the Record says "Nothing yet.", whatever is chosen above it.
    #[test]
    fn an_unread_record_never_says_that_nothing_happened() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let why = w.line("error.offline").unwrap();
        for chosen in [false, true] {
            let said = nothing(&w, Some(&why), chosen);
            assert!(said.contains(&why), "{said}");
            assert_ne!(said, nothing(&w, None, chosen));
        }
        assert_eq!(
            nothing(&w, None, false),
            w.line("common.nothing_yet").unwrap()
        );
        assert_eq!(
            nothing(&w, None, true),
            w.line("record.nothing_here").unwrap()
        );
    }
}
