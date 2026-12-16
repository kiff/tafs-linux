//! Activity as the record: its Cases and Unknown senders sections, as tafs cloud serves them
//! (`tafs_core::record_sections`), above its runs. Each is a header, its rows under their day's
//! title, and nothing else: a row says what happened and when, in tafs cloud's words, and the
//! whole row only opens where its item is (a case's thread, or the door's page, where a knock is
//! answered). 20 at a time, the next 20 read as the section's end scrolls into view, with one
//! quiet "Loading…" line; a page that can't be read says why with Try again and keeps what was
//! shown. A section tafs cloud doesn't serve yet, or one with no rows, isn't drawn.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use tafs_core::record_sections::{self, Section, SectionEntry, SectionKind, SectionOpen};
use tafs_core::words::WordBook;

use crate::widgets::{eyebrow, panel, text};

/// Where the sections are read: tafs cloud, as the session, and what a session tafs cloud says
/// is over does; or a screenshot's file (`--sections`: `{cases, unknown}`, each as tafs cloud
/// answers it), whose rows open nothing.
#[derive(Clone)]
pub enum SectionsSource {
    Cloud {
        token: String,
        languages: Vec<&'static str>,
        signed_out: Rc<dyn Fn()>,
    },
    File(std::path::PathBuf),
    None,
}

/// Opens a door's page (its id) over the widget pressed.
pub type OpenDoor = Rc<dyn Fn(&str, &gtk::Widget)>;

/// What a row opens: a case's thread on Activity, or a door's page over it; and what's told
/// once a section is served with rows, so nothing else lists them too.
#[derive(Clone)]
pub struct SectionOpens {
    pub case: Rc<dyn Fn(&str)>,
    pub door: OpenDoor,
    pub served: Rc<dyn Fn()>,
}

#[derive(Default)]
struct State {
    section: Option<Section>,
    why: Option<String>,
    reading: bool,
}

struct Part {
    w: Rc<WordBook>,
    taf: String,
    kind: SectionKind,
    source: SectionsSource,
    opens: SectionOpens,
    root: gtk::Box,
    state: RefCell<State>,
    watched: Cell<bool>,
}

/// The two sections for the taf `taf` (tafs cloud's id), in tafs cloud's order, each read once
/// it's shown.
pub fn panel_for(
    w: Rc<WordBook>,
    taf: String,
    source: SectionsSource,
    opens: SectionOpens,
) -> gtk::Box {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    for kind in SectionKind::ALL {
        let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
        root.set_widget_name(&format!("activity.section.{}", kind.key()));
        root.set_visible(false);
        column.append(&root);
        let part = Rc::new(Part {
            w: w.clone(),
            taf: taf.clone(),
            kind,
            source: source.clone(),
            opens: opens.clone(),
            root: root.clone(),
            state: RefCell::new(State::default()),
            watched: Cell::new(false),
        });
        // Read once the page is shown, and kept with the section's widget.
        let once = Cell::new(Some(part));
        column.connect_map(move |_| {
            if let Some(part) = once.take() {
                part.watch();
                part.load(None);
            }
        });
    }
    column
}

impl Part {
    /// The next page as the section's end scrolls into view.
    fn watch(self: &Rc<Self>) {
        if self.watched.replace(true) {
            return;
        }
        let Some(scroller) = self
            .root
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|s| s.downcast::<gtk::ScrolledWindow>().ok())
        else {
            return;
        };
        let me = Rc::downgrade(self);
        scroller.vadjustment().connect_value_changed(move |_| {
            if let Some(me) = me.upgrade() {
                me.more_if_at_end();
            }
        });
    }

    /// A page: the first, or the one after `cursor`, joined to what's shown.
    fn load(self: &Rc<Self>, cursor: Option<String>) {
        if self.state.borrow().reading {
            return;
        }
        let (token, languages) = match &self.source {
            SectionsSource::Cloud {
                token, languages, ..
            } => (token.clone(), languages.clone()),
            // A screenshot's: its first page, whole.
            SectionsSource::File(file) => {
                let page = std::fs::read(file)
                    .ok()
                    .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                    .and_then(|v| v.get(self.kind.key()).map(|s| s.to_string()))
                    .and_then(|s| Section::read(self.kind, s.as_bytes()));
                self.state.borrow_mut().section = page.map(|p| Section { next: None, ..p });
                self.draw();
                return;
            }
            SectionsSource::None => return,
        };
        self.state.borrow_mut().reading = true;
        self.draw();
        let path = record_sections::path(&self.taf, self.kind, cursor.as_deref());
        let (words, kind) = ((*self.w).clone(), self.kind);
        let me = self.clone();
        glib::spawn_future_local(async move {
            // Ok(None): tafs cloud doesn't serve this section yet; Err(None): signed out.
            let read = gtk::gio::spawn_blocking(move || {
                let a = crate::kiff::cloud(&token, &languages, &path)
                    .map_err(|e| Some(e.words(&words).unwrap_or_default()))?;
                match a.status {
                    401 => Err(None),
                    404 => Ok(None),
                    200..=299 => Section::read(kind, &a.body).map(Some).ok_or_else(|| {
                        Some(tafs_core::signin::plain_words(&words, 200).unwrap_or_default())
                    }),
                    _ => Err(Some(
                        tafs_core::signin::refusal(&a, Some(&words))
                            .words(&words)
                            .unwrap_or_default(),
                    )),
                }
            })
            .await
            .unwrap_or_else(|_| Err(Some(String::new())));
            {
                let mut s = me.state.borrow_mut();
                s.reading = false;
                match read {
                    Err(None) => {
                        drop(s);
                        if let SectionsSource::Cloud { signed_out, .. } = &me.source {
                            signed_out();
                        }
                        return;
                    }
                    Ok(None) => (s.section, s.why) = (None, None),
                    Ok(Some(page)) => {
                        s.section = Some(match (cursor.is_some(), s.section.take()) {
                            (true, Some(shown)) => shown.then(page),
                            _ => page,
                        });
                        s.why = None;
                    }
                    Err(Some(why)) => {
                        s.why = Some(if why.trim().is_empty() {
                            me.w.line("error.ours").unwrap_or_default()
                        } else {
                            why
                        })
                    }
                }
            }
            me.draw();
            me.more_if_at_end();
        });
    }

    /// The next page when the section's end is in view, none is being read and none failed:
    /// also after each page lands, laid out first, so a page that doesn't fill the window brings
    /// the next.
    fn more_if_at_end(self: &Rc<Self>) {
        let next = {
            let s = self.state.borrow();
            if s.reading || s.why.is_some() {
                return;
            }
            match s.section.as_ref().and_then(|x| x.next.clone()) {
                Some(n) => n,
                None => return,
            }
        };
        let me = self.clone();
        glib::idle_add_local_once(move || {
            let same = me
                .state
                .borrow()
                .section
                .as_ref()
                .is_some_and(|x| x.next.as_deref() == Some(next.as_str()));
            if same && me.end_in_view() {
                me.load(Some(next));
            }
        });
    }

    /// Whether the section's last row is within 240 px of the scroller's bottom edge.
    fn end_in_view(&self) -> bool {
        let Some(scroller) = self
            .root
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_then(|s| s.downcast::<gtk::ScrolledWindow>().ok())
        else {
            return true;
        };
        let end = gtk::graphene::Point::new(0.0, self.root.height() as f32);
        match self.root.compute_point(&scroller, &end) {
            Some(p) => (p.y() as f64) < scroller.height() as f64 + 240.0,
            None => false,
        }
    }

    fn draw(self: &Rc<Self>) {
        let root = &self.root;
        while let Some(c) = root.first_child() {
            root.remove(&c);
        }
        let s = self.state.borrow();
        if s.section.as_ref().is_some_and(|x| !x.entries.is_empty()) {
            (self.opens.served)();
        }
        let Some(section) = s.section.as_ref().filter(|x| !x.entries.is_empty()) else {
            // Nothing shown yet: a failed first read says why, with Try again.
            if let Some(why) = &s.why {
                root.append(&self.failed(why));
            }
            root.set_visible(root.first_child().is_some());
            return;
        };
        let header = eyebrow(&section.title, false);
        header.update_property(&[gtk::accessible::Property::Level(2)]);
        header.set_accessible_role(gtk::AccessibleRole::Heading);
        root.append(&header);
        for (day, rows) in section.days() {
            let d = text(day, 12, 600, &["tafs-dim"]);
            d.set_xalign(0.0);
            d.set_margin_top(4);
            root.append(&d);
            let p = panel(false);
            for e in rows {
                p.append(&self.row(e));
            }
            root.append(&p);
        }
        // The next page, read: a quiet line, no spinner.
        if s.reading {
            let l = text(
                &self.w.line("common.loading").unwrap_or_default(),
                14,
                400,
                &["tafs-dim"],
            );
            l.set_widget_name("activity.section.loading");
            root.append(&l);
        } else if let Some(why) = &s.why {
            root.append(&self.failed(why));
        }
        root.set_visible(true);
    }

    /// Why a page wasn't read, and Try again; what was shown stays.
    fn failed(self: &Rc<Self>, why: &str) -> gtk::Widget {
        let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let l = text(why, 13, 400, &["tafs-no"]);
        l.set_xalign(0.0);
        l.set_wrap(true);
        b.append(&l);
        let again = gtk::Button::with_label(&self.w.line("common.try_again").unwrap_or_default());
        again.add_css_class("flat");
        again.set_halign(gtk::Align::Start);
        let me = Rc::downgrade(self);
        again.connect_clicked(move |_| {
            if let Some(me) = me.upgrade() {
                let next = {
                    let mut s = me.state.borrow_mut();
                    s.why = None;
                    s.section.as_ref().and_then(|x| x.next.clone())
                };
                me.load(next);
            }
        });
        b.append(&again);
        b.upcast()
    }

    /// A row: its title (a case's handle, its subject beside it), then tafs cloud's line, where
    /// it came in and its time, and for a case waiting on the person where its answer is, in
    /// amber. The whole row is the target; there's no button inside it.
    fn row(&self, e: &SectionEntry) -> gtk::Widget {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let title = text(&e.title, 15, 600, &["tafs-ink"]);
        title.set_xalign(0.0);
        top.append(&title);
        if let Some(subject) = &e.subject {
            let l = text(subject, 15, 400, &["tafs-dim"]);
            l.set_xalign(0.0);
            l.set_hexpand(true);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            top.append(&l);
        } else {
            title.set_hexpand(true);
        }
        let time = text(&e.time, 13, 400, &["tafs-dim"]);
        top.append(&time);
        v.append(&top);
        let second: Vec<&str> = [e.line.as_deref(), e.source_line.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        if !second.is_empty() {
            let l = text(&second.join(" · "), 13, 400, &["tafs-dim"]);
            l.set_xalign(0.0);
            l.set_wrap(true);
            v.append(&l);
        }
        if let Some(link) = &e.link {
            let l = text(link, 13, 600, &["tafs-amber-text"]);
            l.set_xalign(0.0);
            v.append(&l);
        }
        let b = gtk::Button::new();
        b.add_css_class("flat");
        b.set_child(Some(&v));
        let name: Vec<&str> = [Some(e.title.as_str()), e.subject.as_deref()]
            .into_iter()
            .flatten()
            .chain(second.iter().copied())
            .chain([e.time.as_str()])
            .chain(e.link.as_deref())
            .collect();
        b.update_property(&[gtk::accessible::Property::Label(&name.join(", "))]);
        // Only this taf's rows open here.
        match &e.open {
            SectionOpen::Case { taf, case } if *taf == self.taf => {
                let (open, case) = (self.opens.case.clone(), case.clone());
                b.connect_clicked(move |_| open(&case));
            }
            SectionOpen::Door { taf, door } if *taf == self.taf => {
                let (open, door) = (self.opens.door.clone(), door.clone());
                b.connect_clicked(move |b| open(&door, b.upcast_ref()));
            }
            _ => b.set_sensitive(false),
        }
        b.upcast()
    }
}

#[cfg(test)]
mod tests {
    const SRC: &str = include_str!("activity_sections.rs");

    fn body(name: &str) -> &'static str {
        let at = SRC
            .find(&format!("fn {name}("))
            .unwrap_or_else(|| panic!("no fn {name}"));
        let rest = &SRC[at..];
        &rest[..rest.find("\n    }\n").map_or(rest.len(), |e| e + 6)]
    }

    #[test]
    fn a_row_only_opens_this_taf_s_item_and_has_no_button_inside() {
        let row = body("row");
        assert!(row.contains("SectionOpen::Case { taf, case } if *taf == self.taf"));
        assert!(row.contains("SectionOpen::Door { taf, door } if *taf == self.taf"));
        assert!(row.contains("_ => b.set_sensitive(false)"));
        assert_eq!(row.matches("gtk::Button::").count(), 1);
    }

    #[test]
    fn the_next_page_reads_as_a_quiet_line_and_a_failure_keeps_what_was_shown() {
        let draw = body("draw");
        assert!(draw.contains("\"common.loading\""));
        assert!(!SRC.contains(&["gtk::", "Spinner"].concat()));
        assert!(draw.contains("section.days()"));
        let load = body("load");
        assert!(load.contains("shown.then(page)"));
        assert!(load.contains("404 => Ok(None)"));
    }
}
