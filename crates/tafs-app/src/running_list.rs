//! What a taf is handling (the running list): one line above its chat, the words tafs cloud
//! serves whole ("Handling 11 · 2 need you"), none when nothing is open or in a trial. A tap opens
//! the whole list in the thread's place, with Back and no composer: tafs cloud's groups (Needs
//! you, Today, This week, Earlier), newest first, the rest of Earlier read as the list is scrolled
//! near its end. A row opens its case, or the run, on Activity.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use tafs_core::handling::{self, HandlingItem, HandlingList, HandlingOpen};
use tafs_core::taf_chat::HandlingCount;
use tafs_core::words::WordBook;

use crate::widgets::{eyebrow, panel, symbol, text};

/// What a row opens from the taf's page: its Activity tab, and a run's own page there; Needs you,
/// at a hold's card when tafs cloud names one, for a run waiting on the person. A case opens
/// through the taf's doors, which its Activity draws.
#[derive(Clone)]
pub struct ChatActivity {
    pub show: Rc<dyn Fn()>,
    /// Where its runs are read, for a run's own page; none where tafs cloud keeps no runs.
    pub runs: Option<crate::runs_panel::Opening>,
    /// Needs you, with the hold whose card to bring into view, if any.
    pub needs_you: Rc<dyn Fn(Option<String>)>,
}

/// Where the list is read: tafs cloud, as the session, and what a session tafs cloud says is over
/// does; or a screenshot's file (`--handling`, the page as tafs cloud answers it), one page, whose
/// rows open nothing, the list opened at once with `open`.
pub enum ListSource {
    Cloud {
        token: String,
        languages: Vec<&'static str>,
        signed_out: Rc<dyn Fn()>,
    },
    File {
        path: std::path::PathBuf,
        open: bool,
    },
}

#[derive(Default)]
struct State {
    open: bool,
    list: Option<HandlingList>,
    why: Option<String>,
    reading: bool,
    /// The chat's last count, for its line when the list closes.
    count: Option<HandlingCount>,
}

pub struct RunningList {
    w: Rc<WordBook>,
    taf: String,
    source: Option<ListSource>,
    activity: Option<ChatActivity>,
    doors: Option<crate::doors::DoorsModel>,
    /// The chat's line, above the thread.
    pub line: gtk::Button,
    line_words: gtk::Label,
    line_mark: gtk::Box,
    /// The list, in the thread's place while it's open.
    pub page: gtk::ScrolledWindow,
    column: gtk::Box,
    /// The thread's own widgets, hidden while the list shows.
    hides: RefCell<Vec<gtk::Widget>>,
    state: RefCell<State>,
    watched: Cell<bool>,
    /// A screenshot's list was opened at once.
    at_once: Cell<bool>,
    /// Back: the chat draws again, its error as it is.
    on_close: RefCell<Option<Rc<dyn Fn()>>>,
}

impl RunningList {
    pub fn new(
        w: Rc<WordBook>,
        taf: String,
        source: Option<ListSource>,
        activity: Option<ChatActivity>,
        doors: Option<crate::doors::DoorsModel>,
    ) -> Rc<RunningList> {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let line_mark = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        line_mark.add_css_class("tafs-dot");
        line_mark.set_size_request(8, 8);
        line_mark.set_valign(gtk::Align::Center);
        row.append(&line_mark);
        let line_words = text("", 14, 400, &["tafs-ink"]);
        row.append(&line_words);
        let chevron = symbol("go-next-symbolic", 12);
        chevron.set_valign(gtk::Align::Center);
        row.append(&chevron);
        let line = gtk::Button::new();
        line.add_css_class("flat");
        line.set_child(Some(&row));
        line.set_halign(gtk::Align::Start);
        line.set_margin_start(12);
        line.set_margin_top(6);
        line.set_widget_name("chat.handling");
        line.set_visible(false);
        let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
        column.set_margin_start(16);
        column.set_margin_end(16);
        column.set_margin_top(12);
        column.set_margin_bottom(16);
        column.set_valign(gtk::Align::Start);
        column.set_widget_name("chat.handling.list");
        let clamp = adw::Clamp::new();
        clamp.set_maximum_size(720);
        clamp.set_tightening_threshold(720);
        clamp.set_child(Some(&column));
        let page = gtk::ScrolledWindow::new();
        page.set_hscrollbar_policy(gtk::PolicyType::Never);
        page.set_vexpand(true);
        page.set_child(Some(&clamp));
        page.set_visible(false);
        let me = Rc::new(RunningList {
            w,
            taf,
            source,
            activity,
            doors,
            line,
            line_words,
            line_mark,
            page,
            column,
            hides: RefCell::new(vec![]),
            state: RefCell::new(State::default()),
            watched: Cell::new(false),
            at_once: Cell::new(false),
            on_close: RefCell::new(None),
        });
        let m = Rc::downgrade(&me);
        me.line.connect_clicked(move |_| {
            if let Some(m) = m.upgrade() {
                m.open();
            }
        });
        me
    }

    /// The thread's widgets the list stands in place of: its scroller, its error, its composer.
    pub fn stands_for(&self, widgets: Vec<gtk::Widget>) {
        *self.hides.borrow_mut() = widgets;
    }

    /// What Back does after the thread's widgets show again.
    pub fn on_close(&self, f: Rc<dyn Fn()>) {
        *self.on_close.borrow_mut() = Some(f);
    }

    /// The chat's line as its thread says it, none in a trial or with nothing open; hidden while
    /// the list shows.
    pub fn show_line(&self, count: Option<&HandlingCount>, trial: bool) {
        let mut s = self.state.borrow_mut();
        s.count = count.filter(|_| !trial && self.source.is_some()).cloned();
        match &s.count {
            Some(c) => {
                self.line_words.set_label(&c.line);
                self.line_mark.set_visible(c.needs_you());
                self.line
                    .update_property(&[gtk::accessible::Property::Label(&c.line)]);
                self.line.set_visible(!s.open);
            }
            None => self.line.set_visible(false),
        }
    }

    /// A screenshot's list asked open at once (`--open-handling`): opened the first time its line
    /// is drawn, as a click on it would.
    pub fn open_if_asked(self: &Rc<Self>) {
        let asked = matches!(self.source, Some(ListSource::File { open: true, .. }));
        if asked && self.state.borrow().count.is_some() && !self.at_once.replace(true) {
            self.open();
        }
    }

    /// Whether the list shows in the thread's place.
    pub fn is_open(&self) -> bool {
        self.state.borrow().open
    }

    fn open(self: &Rc<Self>) {
        {
            let mut s = self.state.borrow_mut();
            (s.open, s.list, s.why) = (true, None, None);
        }
        for h in self.hides.borrow().iter() {
            h.set_visible(false);
        }
        self.line.set_visible(false);
        self.page.set_visible(true);
        self.page.vadjustment().set_value(0.0);
        if !self.watched.replace(true) {
            let m = Rc::downgrade(self);
            self.page.vadjustment().connect_value_changed(move |_| {
                if let Some(m) = m.upgrade() {
                    m.more_if_at_end();
                }
            });
        }
        self.draw();
        self.load(None);
    }

    fn close(self: &Rc<Self>) {
        let count = {
            let mut s = self.state.borrow_mut();
            (s.open, s.list, s.why, s.reading) = (false, None, None, false);
            s.count.clone()
        };
        self.page.set_visible(false);
        for h in self.hides.borrow().iter() {
            h.set_visible(true);
        }
        self.show_line(count.as_ref(), false);
        let after = self.on_close.borrow().clone();
        if let Some(after) = after {
            after();
        }
    }

    /// A page of the list: the first, or the one after `cursor`, joined to what's shown.
    fn load(self: &Rc<Self>, cursor: Option<String>) {
        let Some(source) = &self.source else { return };
        if self.state.borrow().reading {
            return;
        }
        let (token, languages) = match source {
            ListSource::Cloud {
                token, languages, ..
            } => (token.clone(), languages.clone()),
            // A screenshot's list: its one page, as tafs cloud answers it (`answer`, else the
            // whole file).
            ListSource::File { path, .. } => {
                if cursor.is_none() {
                    let page = std::fs::read(path)
                        .ok()
                        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                        .and_then(|v| serde_json::to_vec(v.get("answer").unwrap_or(&v)).ok())
                        .and_then(|b| HandlingList::read(&b));
                    let mut s = self.state.borrow_mut();
                    match page {
                        Some(page) => s.list = Some(HandlingList { next: None, ..page }),
                        None => s.why = self.w.line("error.ours").ok(),
                    }
                }
                self.draw();
                return;
            }
        };
        self.state.borrow_mut().reading = true;
        self.draw();
        let path = handling::path(&self.taf, cursor.as_deref());
        let words = (*self.w).clone();
        let me = self.clone();
        glib::spawn_future_local(async move {
            let read = gtk::gio::spawn_blocking(move || {
                let a = crate::kiff::cloud(&token, &languages, &path)
                    .map_err(|e| Some(e.words(&words).unwrap_or_default()))?;
                if a.status == 401 {
                    return Err(None);
                }
                if !(200..300).contains(&a.status) {
                    return Err(Some(
                        tafs_core::signin::refusal(&a, Some(&words))
                            .words(&words)
                            .unwrap_or_default(),
                    ));
                }
                HandlingList::read(&a.body).ok_or_else(|| {
                    Some(tafs_core::signin::plain_words(&words, 200).unwrap_or_default())
                })
            })
            .await
            .unwrap_or_else(|_| Err(Some(String::new())));
            {
                let mut s = me.state.borrow_mut();
                s.reading = false;
                // A list closed since drops the answer.
                if !s.open {
                    return;
                }
                match read {
                    Err(None) => {
                        drop(s);
                        if let Some(ListSource::Cloud { signed_out, .. }) = &me.source {
                            signed_out();
                        }
                        return;
                    }
                    Ok(page) => {
                        s.list = Some(match (cursor.is_some(), s.list.take()) {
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

    /// The next page when the list's end is in view, none is being read and none failed: also
    /// after each page lands, laid out first, so a page that doesn't fill the window brings the
    /// next.
    fn more_if_at_end(self: &Rc<Self>) {
        let next = {
            let s = self.state.borrow();
            if !s.open || s.reading || s.why.is_some() {
                return;
            }
            match s.list.as_ref().and_then(|l| l.next.clone()) {
                Some(n) => n,
                None => return,
            }
        };
        let me = self.clone();
        glib::idle_add_local_once(move || {
            let same = me
                .state
                .borrow()
                .list
                .as_ref()
                .is_some_and(|l| l.next.as_deref() == Some(next.as_str()));
            let a = me.page.vadjustment();
            if same && a.upper() - (a.value() + a.page_size()) < 240.0 {
                me.load(Some(next));
            }
        });
    }

    fn draw(self: &Rc<Self>) {
        while let Some(c) = self.column.first_child() {
            self.column.remove(&c);
        }
        let w = &self.w;
        let back_words = w.line("common.back").unwrap_or_default();
        let back = gtk::Button::new();
        back.set_child(Some(&symbol("go-previous-symbolic", 20)));
        back.add_css_class("tafs-round-back");
        back.set_halign(gtk::Align::Start);
        back.set_tooltip_text(Some(&back_words));
        back.update_property(&[gtk::accessible::Property::Label(&back_words)]);
        back.set_widget_name("chat.handling.back");
        let m = Rc::downgrade(self);
        back.connect_clicked(move |_| {
            if let Some(m) = m.upgrade() {
                m.close();
            }
        });
        self.column.append(&back);
        let title = text(
            &w.line("chat.handling.title").unwrap_or_default(),
            22,
            700,
            &["tafs-ink"],
        );
        title.set_xalign(0.0);
        title.update_property(&[gtk::accessible::Property::Level(1)]);
        self.column.append(&title);
        let s = self.state.borrow();
        for group in s.list.iter().flat_map(|l| &l.groups) {
            let head = eyebrow(&group.title, false);
            head.set_margin_top(12);
            self.column.append(&head);
            let rows = panel(false);
            rows.set_spacing(4);
            for item in &group.items {
                rows.append(&self.row(item));
            }
            self.column.append(&rows);
        }
        if s.reading {
            // One quiet row while the next page is read (frame 7: "Loading…", no button).
            let loading = text(
                &w.line("common.loading").unwrap_or_default(),
                14,
                400,
                &["tafs-dim"],
            );
            loading.set_xalign(0.0);
            loading.set_margin_top(12);
            loading.set_widget_name("chat.handling.loading");
            self.column.append(&loading);
        } else if let Some(why) = &s.why {
            let line = text(why, 14, 400, &["tafs-dim"]);
            line.set_xalign(0.0);
            self.column.append(&line);
            let again = gtk::Button::with_label(&w.line("common.try_again").unwrap_or_default());
            again.add_css_class("flat");
            again.set_halign(gtk::Align::Start);
            let m = Rc::downgrade(self);
            again.connect_clicked(move |_| {
                if let Some(m) = m.upgrade() {
                    let next = {
                        let mut s = m.state.borrow_mut();
                        s.why = None;
                        s.list.as_ref().and_then(|l| l.next.clone())
                    };
                    m.load(next);
                }
            });
            self.column.append(&again);
        }
    }

    /// A row: its title ("From email", "A scheduled run") over tafs cloud's line; a tap opens it
    /// on Activity. Only this taf's rows open here.
    fn row(&self, item: &HandlingItem) -> gtk::Widget {
        let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
        let title = item.title(&self.w);
        if let Some(t) = &title {
            let l = text(t, 12, 400, &["tafs-dim"]);
            l.set_xalign(0.0);
            v.append(&l);
        }
        let line = text(&item.line, 15, 400, &["tafs-ink"]);
        line.set_xalign(0.0);
        line.set_wrap(true);
        v.append(&line);
        let b = gtk::Button::new();
        b.add_css_class("flat");
        b.set_child(Some(&v));
        let name = match &title {
            Some(t) => format!("{t}, {}", item.line),
            None => item.line.clone(),
        };
        b.update_property(&[gtk::accessible::Property::Label(&name)]);
        let opens = match &item.open {
            HandlingOpen::Case { taf, case } if *taf == self.taf => self
                .doors
                .clone()
                .zip(self.activity.clone())
                .map(|(doors, a)| {
                    let case = case.clone();
                    Rc::new(move |_: &gtk::Button| {
                        (a.show)();
                        doors.open_case(&case);
                    }) as Rc<dyn Fn(&gtk::Button)>
                }),
            // A run waiting on the person: Needs you, where its answer is (Activity has no buttons).
            HandlingOpen::NeedsYou { taf, hold, .. } if *taf == self.taf => {
                self.activity.clone().map(|a| {
                    let hold = hold.clone();
                    Rc::new(move |_: &gtk::Button| (a.needs_you)(hold.clone()))
                        as Rc<dyn Fn(&gtk::Button)>
                })
            }
            HandlingOpen::Run { taf, run } if *taf == self.taf => {
                self.activity.clone().and_then(|a| {
                    let opening = a.runs.clone()?;
                    let run = run.clone();
                    Some(Rc::new(move |b: &gtk::Button| {
                        (a.show)();
                        crate::runs_panel::request_sheet(opening.clone(), run.clone(), b);
                    }) as Rc<dyn Fn(&gtk::Button)>)
                })
            }
            _ => None,
        };
        match opens {
            Some(open) => {
                b.connect_clicked(move |b| open(b));
            }
            None => b.set_sensitive(false),
        }
        b.upcast()
    }
}

#[cfg(test)]
mod tests {
    const SRC: &str = include_str!("running_list.rs");
    const CHAT: &str = include_str!("taf_chat.rs");

    /// The body of `fn name` in `src`, to its closing brace at the start of a line.
    fn body(src: &'static str, name: &str) -> &'static str {
        let start = src
            .find(&format!("fn {name}("))
            .unwrap_or_else(|| panic!("fn {name}"));
        let end = src[start..].find("\n    }\n").expect("its end") + start;
        &src[start..end]
    }

    #[test]
    fn the_list_stands_in_the_thread_s_place_with_no_composer() {
        let pane = CHAT;
        let stands = pane
            .find("running.stands_for(vec![")
            .expect("what it hides");
        let list = &pane[stands..stands + 200];
        for hidden in ["jump.overlay", "error", "composer.bar"] {
            assert!(list.contains(hidden), "{hidden} hides under the list");
        }
        // Opening hides them, Back shows them again and the thread draws as it is.
        assert!(body(SRC, "open").contains("h.set_visible(false)"));
        let close = body(SRC, "close");
        assert!(close.contains("h.set_visible(true)"));
        assert!(close.contains("after()"));
        assert!(pane.contains("p.drawn.replace(None);"));
    }

    #[test]
    fn the_line_is_none_in_a_trial_or_without_tafs_cloud() {
        let line = body(SRC, "show_line");
        assert!(line.contains("filter(|_| !trial && self.source.is_some())"));
        // Hidden while the list shows.
        assert!(line.contains("self.line.set_visible(!s.open)"));
        // tafs cloud's words, whole: the app joins none.
        assert!(line.contains("set_label(&c.line)"));
    }

    #[test]
    fn a_page_lands_only_on_an_open_list_and_joins_what_is_shown() {
        let load = body(SRC, "load");
        let gate = load.find("if !s.open {").expect("a closed list drops it");
        let took = load.find("shown.then(page)").expect("the next page joins");
        assert!(gate < took);
        // One read at a time, and the next only while none failed.
        assert!(load.contains("if self.state.borrow().reading {"));
        assert!(body(SRC, "more_if_at_end").contains("s.why.is_some()"));
        // While a page is read, one quiet "Loading…" row, never a button or a page number.
        let draw = body(SRC, "draw");
        assert!(draw.contains(r#"w.line("common.loading")"#));
        assert!(!draw.contains("gtk::Spinner"));
    }

    #[test]
    fn only_this_taf_s_rows_open_and_each_on_activity() {
        let row = body(SRC, "row");
        assert!(row.contains("HandlingOpen::Case { taf, case } if *taf == self.taf"));
        assert!(row.contains("HandlingOpen::Run { taf, run } if *taf == self.taf"));
        assert!(row.contains("HandlingOpen::NeedsYou { taf, hold, .. } if *taf == self.taf"));
        assert!(row.contains("(a.needs_you)(hold.clone())"));
        assert_eq!(row.matches("(a.show)();").count(), 2);
        assert!(row.contains("doors.open_case(&case)"));
        assert!(row.contains("crate::runs_panel::request_sheet("));
        assert!(row.contains("None => b.set_sensitive(false)"));
    }

    /// The screenshots' list and chat read as tafs cloud's: every row drawn, a run waiting on the
    /// person opening Needs you at its hold, one page with no next, and the chat's line whole.
    #[test]
    fn the_screenshots_list_and_line_read_as_tafs_clouds() {
        let answer = |name: &str| {
            let path = format!("{}/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
            let v: serde_json::Value =
                serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
            serde_json::to_vec(&v["answer"]).unwrap()
        };
        let list = super::HandlingList::read(&answer("taf-handling.json")).unwrap();
        let groups: Vec<_> = list.groups.iter().map(|g| g.group.as_str()).collect();
        assert_eq!(groups, ["need_you", "today", "this_week", "earlier"]);
        assert_eq!(list.groups.iter().map(|g| g.items.len()).sum::<usize>(), 6);
        assert!(list.next.is_none());
        assert!(list.groups[0].items.iter().any(|i| matches!(
            &i.open,
            super::HandlingOpen::NeedsYou { hold: Some(h), .. } if !h.is_empty()
        )));
        let thread =
            tafs_core::taf_chat::TafThread::read(&answer("taf-chat-handling.json")).unwrap();
        let count = thread.handling.unwrap();
        assert_eq!(count.line, "Handling 6 · 2 need you");
        assert!(count.needs_you());
        // A file's list is one page: no cursor is ever read from it.
        let load = body(SRC, "load");
        assert!(load.contains("s.list = Some(HandlingList { next: None, ..page })"));
    }
}
