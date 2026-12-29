//! The window once signed in, or in the sample: the iPad's one sidebar for the whole app
//! (`HomeSplitView` with `tab` set, an iPad's full width) and the chosen screen beside it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;
use tafs_core::account::AccountLines;
use tafs_core::needs_you::NeedsYouLines;
use tafs_core::overview::OverviewLines;
use tafs_core::sidebar::{Selection, SidebarLines, SidebarModel};
use tafs_core::words::WordBook;

use crate::widgets::{eyebrow, icon_for, mascot, one_line, outline, symbol, text};

/// What opens a screen beside the sidebar.
type Opener = Rc<dyn Fn(Selection)>;

/// The sidebar's width: the iPad's at full width.
pub const SIDEBAR_WIDTH: i32 = 320;

/// An open trial's sidebar row is named this, then its taf's key.
const TRIAL_ROW: &str = "trial:";

/// Reads Home again: `true` after something done here.
pub type Reread = Rc<dyn Fn(bool)>;

thread_local! {
    /// Home read again for the sidebar, in place (`refresh`): set while signed in with KIFF. Told whether somebody did something
    /// here, so what was read before it is no answer any more.
    static HOME_REREAD: RefCell<Option<Reread>> = RefCell::new(None);
    /// The sidebar pulled (`.refreshable { await model.refresh() }`): set while signed in with
    /// KIFF.
    static HOME_PULL: RefCell<Option<Rc<dyn Fn()>>> = RefCell::new(None);
}

/// What reads Home again for the sidebar, or none.
pub fn set_home_reread(reread: Option<Reread>) {
    HOME_REREAD.with(|h| *h.borrow_mut() = reread);
}

/// `refresh`: Home read again and the sidebar drawn from it, in place, when signed in with KIFF, after something done here: a
/// read that began before it is dropped, since it would undo what the person just did on their screen.
pub fn reread_home() {
    if let Some(f) = HOME_REREAD.with(|h| h.borrow().clone()) {
        f(true);
    }
}

/// The same once something moved by itself: a chat's answer ended, a hold came. A read that's under way goes on and is shown,
/// and Home is read once more after it: begun anew at each move, it would never end on an account where it takes long.
pub fn home_moved() {
    if let Some(f) = HOME_REREAD.with(|h| h.borrow().clone()) {
        f(false);
    }
}

/// What a pull of the sidebar does, or none.
pub fn set_home_pull(pull: Option<Rc<dyn Fn()>>) {
    HOME_PULL.with(|h| *h.borrow_mut() = pull);
}

/// What takes a read of Home: the sidebar's model and every screen.
type HomeRead = Rc<dyn Fn(&SidebarModel, Screens)>;

pub struct Shell {
    pub root: gtk::Box,
    /// What's open beside the sidebar, for a redraw to open it again.
    pub selection: Rc<RefCell<Option<Selection>>>,
    /// Where the Unreachable line goes, at the sidebar's foot.
    unreachable: Rc<RefCell<gtk::Box>>,
    /// Opens a screen, as its row in the sidebar does.
    route: Rc<dyn Fn(Selection)>,
    /// Home read again: every screen's words, and the sidebar in place.
    redraw: HomeRead,
}

impl Shell {
    /// `UnreachableLine`: KIFF can't be reached just now (with "trying again" while the app tries
    /// by itself), and Status, which opens KIFF's status page; nothing when all is well.
    pub fn set_unreachable(&self, line: Option<&tafs_core::sidebar::UnreachableLine>) {
        unreachable_line(&self.unreachable.borrow(), line);
    }

    pub fn open(&self, s: Selection) {
        (self.route)(s);
    }

    /// Home read again (`refresh`): the sidebar's rows, counts and NEEDS YOU drawn anew, its
    /// choice kept, and each screen opens on what was read. What's open beside it is drawn again
    /// only where it would say something that's no longer so (`Now::outdates`).
    pub fn home_read(&self, model: &SidebarModel, screens: Screens) {
        let tafs = screens.tafs.clone();
        (self.redraw)(model, screens);
        crate::taf::cards_read(&tafs);
        crate::taf_chat::home_read(&tafs);
    }
}

fn unreachable_line(slot: &gtk::Box, line: Option<&tafs_core::sidebar::UnreachableLine>) {
    while let Some(c) = slot.first_child() {
        slot.remove(&c);
    }
    slot.set_visible(line.is_some());
    let Some(line) = line else {
        return;
    };
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("tafs-dot");
    dot.add_css_class("tafs-dot7");
    dot.set_valign(gtk::Align::Center);
    slot.append(&dot);
    let words = text(&line.words, 12, 400, &["tafs-dim"]);
    words.set_hexpand(false);
    slot.append(&words);
    let status = gtk::LinkButton::with_label(line.url, &line.status);
    status.add_css_class("tafs-unreachable-status");
    status.set_valign(gtk::Align::Center);
    slot.append(&status);
    slot.update_property(&[gtk::accessible::Property::Label(&format!(
        "{}, {}",
        line.words, line.status
    ))]);
}

/// The screens ported so far, as they read now, and what Account's actions do.
pub struct Screens {
    /// Whether the account's first read ended: before, every screen says what it can without it.
    pub read: bool,
    pub overview: OverviewLines,
    pub needs_you: NeedsYouLines,
    pub account: AccountLines,
    /// What Account reads when it opens (Coach's suggestions, the AI-data consent), signed in.
    pub account_reads: Option<Rc<crate::ai_consent::Reads>>,
    pub record: Rc<crate::record::RecordData>,
    /// Each taf's page, by its key.
    pub tafs: Rc<Vec<crate::taf::TafPage>>,
    pub actions: Rc<dyn Fn(tafs_core::account::Action)>,
    /// Where Plan & usage reads, and tafs cloud's tafs by id for their runs' title.
    pub usage: crate::usage::UsageSource,
    pub cloud_names: crate::usage::Names,
    /// Where Connect apps reads.
    pub connect: crate::connect::ConnectSource,
    /// Where Account › Devices reads.
    pub devices: crate::devices::DevicesSource,
    /// Account › Alerts: signed in with KIFF, whether this person may answer held calls.
    pub alerts: crate::alerts::AlertsSource,
    /// Where Account › Buying reads and sends, signed in with KIFF.
    pub buying: crate::buying::BuyingSource,
    /// Where Files reads, signed in with KIFF.
    pub files: crate::files::FilesSource,
    /// Where Account › Chrome reads, signed in with KIFF from a kept session.
    pub chrome: crate::chrome::ChromeSource,
    /// Where People & groups reads, and what it knows besides.
    pub people: crate::people::PeopleSource,
    pub people_known: Rc<crate::people::Known>,
    /// Where the time zones are read.
    pub zones: crate::zones::ZonesSource,
    /// Where a halt is read and sent, signed in with KIFF: the halt screens and the taf page's row.
    pub halt: Option<Rc<crate::halt::HaltSource>>,
    /// Where Export my chats reads, signed in with KIFF from a kept session.
    pub export: Option<Rc<crate::kiff_account::ExportSource>>,
    /// The jobs' gallery, signed in with KIFF: "Explore jobs" and, with tafs, the strip.
    pub gallery: Option<Rc<crate::recipes::GalleryPane>>,
    /// Home with no taf, when tafs cloud lists its recipes (`homeListsRecipes`): they take the
    /// Overview's place.
    pub recipes: Option<Rc<crate::recipes::RecipesPane>>,
    /// Where the calendar reads, and the state a screenshot opens it in.
    pub calendar: crate::calendar::CalendarSource,
    pub calendar_first: tafs_core::calendar::State,
    /// Where Coach's conversation is read, and the account's tafs a result can open.
    pub coach: crate::coach::CoachSource,
    pub coach_listed: Rc<Vec<tafs_core::coach_lines::Listed>>,
    /// "Your brief", in Needs you's place once tafs cloud sends one.
    pub brief: Option<Rc<crate::brief::BriefPane>>,
    /// Signed in with KIFF: where a taf's shares are read, each taf's KIFF agent by its key, and
    /// the account's email, for `ShareLine` on a taf's page.
    pub share: Option<crate::share::ShareSource>,
    pub share_agents: Rc<std::collections::BTreeMap<String, String>>,
    pub account_email: Option<String>,
    /// Signed in with KIFF from a kept session: where Coach's waiting chats are set aside.
    pub set_aside: Option<Rc<crate::needs_you::SetAsideSource>>,
    /// Signed in with KIFF from a kept session: where Get tafs ready is read.
    pub ready: Option<crate::ready::ReadySource>,
}

/// What every screen opens on, as the account was last read: one copy for the whole window, replaced
/// whenever Home is read again. No screen keeps its own.
struct Now {
    screens: Screens,
    lines: SidebarLines,
    /// Each taf's name by its key, for a screen's title.
    names: Vec<(String, String)>,
    /// The record's lines, for a taf's page.
    entries: Rc<Vec<tafs_core::record::Entry>>,
}

impl Now {
    fn of(model: &SidebarModel, lines: SidebarLines, screens: Screens) -> Rc<Now> {
        Rc::new(Now {
            names: model
                .tafs
                .iter()
                .map(|(t, _)| (t.key.clone(), t.name.clone()))
                .collect(),
            entries: Rc::new(screens.record.entries.clone()),
            lines,
            screens,
        })
    }

    fn lists(&self, key: &str) -> bool {
        self.screens.tafs.iter().any(|t| t.key == key)
    }

    /// Whether a screen opened on `was` says something this read says otherwise: the Overview, what
    /// waits for the person, and a taf that wasn't there. The others read for themselves, or keep
    /// what the person is doing in them.
    fn outdates(&self, was: &Now, open: &Selection) -> bool {
        let (now, was_) = (&self.screens, &was.screens);
        // Opened while the account was still being read, it said so, or drew what it had: now there's more, once.
        if now.read && !was_.read {
            return true;
        }
        let brief = |s: &Screens| s.brief.as_ref().map(|b| b.brief.clone());
        match open {
            Selection::Overview => {
                now.overview != was_.overview || now.recipes.is_some() != was_.recipes.is_some()
            }
            Selection::NeedsYou => now.needs_you != was_.needs_you || brief(now) != brief(was_),
            // Only a Record that couldn't be read: one somebody reads or searches in stays as it is.
            Selection::Record => {
                was_.record.unread.is_some() && now.record.unread != was_.record.unread
            }
            Selection::Taf(key) | Selection::Held { taf: key, .. } => {
                self.lists(key) && !was.lists(key)
            }
            _ => false,
        }
    }
}

/// Builds the shell. `view_only` shows the notice that this computer can't approve yet.
pub fn build(
    w: Rc<WordBook>,
    model: &SidebarModel,
    screens: Screens,
    view_only: Option<ViewOnly>,
    first: Selection,
) -> Shell {
    let sample = model.mode == tafs_core::sidebar::Mode::Sample;
    let lines = model
        .lines(&w, chrono::Local::now())
        .unwrap_or_else(|e| panic!("{e}"));
    let now = Rc::new(RefCell::new(Now::of(model, lines, screens)));
    let first_read = now.borrow().clone();
    let lines = &first_read.lines;
    let Screens {
        account_reads,
        chrome,
        coach,
        gallery,
        ..
    } = &first_read.screens;
    // How tafs works reads whether Chrome and code sign-in apply, wherever it opens.
    crate::onboarding::help_reads(crate::onboarding::HelpReads {
        chrome: chrome.clone(),
        code: account_reads.as_ref().map(|r| r.source.clone()),
    });
    let has_coach = !matches!(coach, crate::coach::CoachSource::None);
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    crate::widgets::ground(&root);
    let screens = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    screens.set_hexpand(true);
    screens.set_vexpand(true);
    // Coach mode over whatever is open (`CoachPanel`), signed in with KIFF.
    let mode = crate::coach_mode::CoachMode::new(&w, &screens);
    root.append(&mode.widget());

    let detail = gtk::Box::new(gtk::Orientation::Vertical, 0);
    detail.set_hexpand(true);
    crate::widgets::ground(&detail);
    if let Some(why) = view_only {
        detail.append(&view_only_notice(&w, why));
    }
    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    stack.set_hexpand(true);
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(250);
    detail.append(&stack);

    let selection: Rc<RefCell<Option<Selection>>> = Rc::new(RefCell::new(None));
    let rows: Rc<RefCell<Vec<(gtk::ListBoxRow, Selection)>>> = Rc::new(RefCell::new(Vec::new()));
    let has_tafs = !model.tafs.is_empty();
    let finishes: Rc<RefCell<Vec<(gtk::ListBoxRow, String)>>> = Rc::default();
    let foot = sidebar(&w, lines, &rows, &finishes, gallery.as_ref(), has_tafs);
    let Foot {
        pane: sidebar,
        list,
        account_icon,
        account: account_button,
        coach: coach_button,
        plan: plan_button,
        unreachable,
    } = foot;
    screens.append(&sidebar);
    screens.append(&detail);
    // What the sidebar is now: drawn again in place when Home is read again.
    let side = Rc::new(RefCell::new(sidebar.clone()));
    let list_now = Rc::new(RefCell::new(list.clone()));
    let icon_now = Rc::new(RefCell::new(account_icon.clone()));
    let unreachable = Rc::new(RefCell::new(unreachable));

    // What a screen opens goes through the sidebar's own choice, once it exists.
    let holder: Rc<RefCell<Option<Opener>>> = Rc::new(RefCell::new(None));
    let open: Rc<dyn Fn(Selection)> = {
        let holder = holder.clone();
        Rc::new(move |s| {
            let f = holder.borrow().clone();
            if let Some(f) = f {
                f(s);
            }
        })
    };
    {
        let (w, now, open) = (w.clone(), now.clone(), open.clone());
        mode.set_page(Rc::new(move |chrome| {
            let at = now.borrow().clone();
            // What Coach opens is behind it: from the whole window it goes back to its width first, or nothing seems to happen.
            let open: Rc<dyn Fn(Selection)> = {
                let (open, full, narrow) = (
                    open.clone(),
                    chrome.full.clone(),
                    chrome.toggle_full.clone(),
                );
                Rc::new(move |s| {
                    if full() {
                        narrow();
                    }
                    open(s);
                })
            };
            crate::coach::page(
                w.clone(),
                at.screens.coach.clone(),
                at.screens.coach_listed.clone(),
                open,
                Some(chrome),
            )
        }));
    }
    let select: Rc<dyn Fn(Selection)> = {
        let (open, now) = (open.clone(), now.clone());
        let (w, stack, selection, rows) =
            (w.clone(), stack.clone(), selection.clone(), rows.clone());
        let (list_now, icon_now) = (list_now.clone(), icon_now.clone());
        Rc::new(move |s: Selection| {
            if selection.borrow().as_ref() == Some(&s) {
                return;
            }
            *selection.borrow_mut() = Some(s.clone());
            mark_chosen(&rows, &list_now.borrow(), &icon_now.borrow(), &s);
            // As the account was last read, not as it was at sign-in.
            let at = now.borrow().clone();
            let Screens {
                overview,
                needs_you,
                account,
                account_reads,
                record,
                tafs,
                actions,
                usage,
                cloud_names,
                connect,
                devices,
                alerts,
                buying,
                calendar,
                calendar_first,
                people,
                people_known,
                zones,
                files,
                chrome,
                recipes,
                halt,
                export,
                coach,
                coach_listed,
                brief,
                share,
                share_agents,
                account_email,
                set_aside,
                ready,
                ..
            } = &at.screens;
            let entries = &at.entries;
            let title = title_of(&w, &at.lines, &at.names, &s);
            // `tafOnScreen`: none, unless a taf's page this person manages is built below.
            crate::coach_start::on_screen(None);
            let page = match s {
                // Get tafs ready over Home, read again each time Home is drawn.
                Selection::Overview => {
                    let top = crate::ready::checklist(w.clone(), ready.as_ref(), open.clone());
                    match &recipes {
                        Some(pane) => crate::recipes::page(pane.clone(), top.upcast_ref()),
                        None => crate::overview::page(
                            overview,
                            open.clone(),
                            w.clone(),
                            top.upcast_ref(),
                        ),
                    }
                }
                // "Your brief" in its place once there is one; Needs you, as today, otherwise.
                Selection::NeedsYou => {
                    let list: Rc<dyn Fn() -> gtk::Widget> = {
                        let (w, needs_you, open, aside, alerts) = (
                            w.clone(),
                            needs_you.clone(),
                            open.clone(),
                            set_aside.clone(),
                            alerts.clone(),
                        );
                        Rc::new(move || {
                            crate::needs_you::page(
                                w.clone(),
                                &needs_you,
                                open.clone(),
                                aside.clone(),
                                &alerts,
                            )
                        })
                    };
                    match &brief {
                        Some(pane) => {
                            crate::brief::page(w.clone(), pane.clone(), open.clone(), list)
                        }
                        None => {
                            if !needs_you.reading && needs_you.held_unread.is_none() {
                                crate::brief::list_shown();
                            }
                            list()
                        }
                    }
                }
                Selection::Record => {
                    let open = open.clone();
                    crate::record::page(
                        w.clone(),
                        record.clone(),
                        Rc::new(move |key: String| open(Selection::Taf(key))),
                    )
                }
                Selection::Calendar => {
                    // A taf's work opens its page, by tafs cloud's id.
                    let known: Vec<String> =
                        tafs.iter().filter_map(|t| t.cloud_id.clone()).collect();
                    let by_cloud: Vec<(String, String)> = tafs
                        .iter()
                        .filter_map(|t| Some((t.cloud_id.clone()?, t.key.clone())))
                        .collect();
                    let open = open.clone();
                    crate::calendar::page(
                        w.clone(),
                        calendar.clone(),
                        Rc::new(crate::calendar::Opening {
                            known,
                            open: Rc::new(move |cloud: String| {
                                if let Some((_, key)) = by_cloud.iter().find(|(c, _)| *c == cloud) {
                                    open(Selection::Taf(key.clone()));
                                }
                            }),
                        }),
                        calendar_first.clone(),
                    )
                }
                Selection::KiffAccount => {
                    let open = open.clone();
                    let to_zone = open.clone();
                    crate::kiff_account::page(
                        w.clone(),
                        people_known.account.clone(),
                        Rc::new(move || open(Selection::Account)),
                        Rc::new(move || to_zone(Selection::TimeZone)),
                        export.clone(),
                    )
                }
                Selection::TimeZone => {
                    let open = open.clone();
                    crate::zones::page(
                        w.clone(),
                        zones.clone(),
                        people_known
                            .account
                            .as_ref()
                            .map(|a| a.time_zone.clone().unwrap_or_else(|| "UTC".into())),
                        Rc::new(move || open(Selection::Account)),
                    )
                }
                Selection::Language => {
                    let open = open.clone();
                    crate::language_picker::page(
                        w.clone(),
                        crate::store::language().map(str::to_string),
                        Rc::new(move || open(Selection::Account)),
                        actions.clone(),
                    )
                }
                Selection::Files(taf) => crate::files::page(w.clone(), files.clone(), taf.clone()),
                Selection::Chrome => crate::chrome::page(
                    w.clone(),
                    chrome.clone(),
                    people_known
                        .account
                        .as_ref()
                        .and_then(|a| a.capabilities.clone()),
                ),
                Selection::People => {
                    let open = open.clone();
                    crate::people::page(
                        w.clone(),
                        people.clone(),
                        people_known.clone(),
                        Rc::new(move || open(Selection::Account)),
                    )
                }
                Selection::Buying => {
                    let open = open.clone();
                    crate::buying::page(
                        w.clone(),
                        buying.clone(),
                        Rc::new(move || open(Selection::Account)),
                    )
                }
                Selection::Alerts => {
                    let open = open.clone();
                    crate::alerts::page(
                        w.clone(),
                        alerts.clone(),
                        Rc::new(move || open(Selection::Account)),
                    )
                }
                Selection::Devices => {
                    let open = open.clone();
                    crate::devices::page(
                        w.clone(),
                        devices.clone(),
                        Rc::new(move || open(Selection::Account)),
                    )
                }
                Selection::ConnectApps => {
                    let to_coach = open.clone();
                    let to_chrome = open.clone();
                    crate::connect::page(
                        w.clone(),
                        connect.clone(),
                        Rc::new(move || to_coach(Selection::Coach)),
                        // No Chrome paired: Account › Chrome, where planque offers it.
                        (!sample).then(|| {
                            (
                                chrome.clone(),
                                Rc::new(move || to_chrome(Selection::Chrome)) as Rc<dyn Fn()>,
                            )
                        }),
                    )
                }
                Selection::Usage => {
                    crate::usage::page(w.clone(), usage.clone(), cloud_names.clone())
                }
                // The sample's Coach: its intro, with Start only signed in with KIFF.
                Selection::Coach if sample => crate::coach::sample_intro(&w),
                // Coach, read only, signed in with KIFF.
                Selection::Coach if !matches!(coach, crate::coach::CoachSource::None) => {
                    crate::coach::page(
                        w.clone(),
                        coach.clone(),
                        coach_listed.clone(),
                        open.clone(),
                        None,
                    )
                }
                // A halt: every taf's, or one taf's by tafs cloud's id.
                Selection::HaltAll | Selection::Halt(_) => match &halt {
                    Some(source) => {
                        let id = match &s {
                            Selection::Halt(id) => Some(id.clone()),
                            _ => None,
                        };
                        let taf = id.as_ref().and_then(|id| {
                            tafs.iter()
                                .find(|t| t.cloud_id.as_deref() == Some(id.as_str()))
                        });
                        let name = taf.map(|t| t.name.clone());
                        let agent = taf.and_then(|t| share_agents.get(&t.key).cloned());
                        crate::halt::page(
                            w.clone(),
                            source.clone(),
                            crate::halt::Whose { id, name, agent },
                        )
                    }
                    None => screen_page(&title).upcast::<gtk::Widget>(),
                },
                // A taf, or a held call on its taf's page.
                Selection::Taf(key) | Selection::Held { taf: key, .. } => {
                    match tafs.iter().find(|t| t.key == *key) {
                        Some(t) => {
                            if let (true, false, Some(id)) = (t.manages, t.revoked, &t.cloud_id) {
                                crate::coach_start::on_screen(Some((id.clone(), t.name.clone())));
                            }
                            // Halting is a job of its own too: its row opens its screen, for a
                            // tafs cloud taf this person manages that isn't revoked.
                            let halt_row = match (&halt, &t.cloud_id) {
                                (Some(source), Some(id)) if t.manages && !t.revoked => {
                                    Some(crate::halt::row(
                                        w.clone(),
                                        source.clone(),
                                        crate::halt::Whose {
                                            id: Some(id.clone()),
                                            name: Some(t.name.clone()),
                                            agent: share_agents.get(&t.key).cloned(),
                                        },
                                        open.clone(),
                                    ))
                                }
                                _ => None,
                            };
                            let (o1, o2, o3, o4) =
                                (open.clone(), open.clone(), open.clone(), open.clone());
                            let files_entry = match (files, &t.cloud_id) {
                                (crate::files::FilesSource::None, _) | (_, None) => None,
                                (source, Some(id)) => {
                                    let (open, id) = (open.clone(), id.clone());
                                    let to: Rc<dyn Fn()> =
                                        Rc::new(move || open(Selection::Files(Some(id.clone()))));
                                    Some((source.clone(), to))
                                }
                            };
                            let page = crate::taf::page(
                                w.clone(),
                                t,
                                entries.clone(),
                                halt_row,
                                files_entry,
                                Rc::new(move || o1(Selection::Usage)),
                                Rc::new(move || o2(Selection::Coach)),
                                Rc::new(move || o3(Selection::ConnectApps)),
                                // The running list's run waiting on the person: Needs you, its
                                // hold's card brought into view once it's listed.
                                Rc::new(move |hold: Option<String>| {
                                    if let Some(hold) = hold {
                                        crate::needs_you::request_hold(&hold);
                                    }
                                    o4(Selection::NeedsYou)
                                }),
                            );
                            // Who it's shared with, and Share, under the head row and its version
                            // (`headerLine`'s `ShareLine`): the taf's manager's to see, signed in with KIFF.
                            if let (Some(source), Some(agent), true) =
                                (&share, share_agents.get(&t.key), t.manages)
                            {
                                let taf = crate::share::ShareTaf {
                                    agent: agent.clone(),
                                    name: t.name.clone(),
                                    manages: t.manages,
                                    email: account_email.clone(),
                                };
                                let line = crate::share::line(
                                    w.clone(),
                                    source.clone(),
                                    taf.clone(),
                                    tafs_core::sidebar::Mode::Kiff,
                                );
                                // After its version line where there's one, as `headerLine` has them.
                                if let Some(outer) = crate::taf::column(&page) {
                                    let head = outer.first_child();
                                    let after = head
                                        .as_ref()
                                        .and_then(|h| h.next_sibling())
                                        .filter(|v| v.widget_name() == "taf.versions")
                                        .or(head);
                                    outer.insert_child_after(&line, after.as_ref());
                                }
                                // `--page share:<key>`: its sheet open, for a screenshot.
                                if crate::share::OPEN
                                    .with(|o| o.borrow().as_deref() == Some(&t.key))
                                {
                                    crate::share::OPEN.with(|o| o.borrow_mut().take());
                                    let (w, source) = (w.clone(), source.clone());
                                    gtk::glib::idle_add_local_once(move || {
                                        crate::share::sheet(
                                            w,
                                            source,
                                            taf,
                                            tafs_core::sidebar::Mode::Kiff,
                                            &line,
                                            Rc::new(|| {}),
                                        );
                                    });
                                }
                            }
                            page
                        }
                        None => screen_page(&title).upcast::<gtk::Widget>(),
                    }
                }
                Selection::Account => {
                    let open = open.clone();
                    let (sheet_over, sheet_words) = (stack.clone(), w.clone());
                    crate::account::page(
                        account,
                        &crate::account::Actions {
                            export: export.clone(),
                            chrome: chrome.clone(),
                            reads: account_reads.clone(),
                            words: w.clone(),
                            act: actions.clone(),
                            open: Rc::new(move |screen, _title| {
                                open(match screen {
                                    tafs_core::account::Screen::Devices => Selection::Devices,
                                    tafs_core::account::Screen::People => Selection::People,
                                    tafs_core::account::Screen::KiffAccount => {
                                        Selection::KiffAccount
                                    }
                                    tafs_core::account::Screen::TimeZone => Selection::TimeZone,
                                    tafs_core::account::Screen::Language => Selection::Language,
                                    tafs_core::account::Screen::ConnectApps => {
                                        Selection::ConnectApps
                                    }
                                    tafs_core::account::Screen::Usage => Selection::Usage,
                                    tafs_core::account::Screen::Buying => Selection::Buying,
                                    tafs_core::account::Screen::Files => Selection::Files(None),
                                    tafs_core::account::Screen::Chrome => Selection::Chrome,
                                    tafs_core::account::Screen::Alerts => Selection::Alerts,
                                    // A sheet over Account, as the cards are.
                                    tafs_core::account::Screen::HowItWorks => {
                                        if let Some(root) = sheet_over.root() {
                                            crate::onboarding::how_it_works(
                                                &root,
                                                sheet_words.clone(),
                                            );
                                        }
                                        return;
                                    }
                                })
                            }),
                        },
                    )
                }
                _ => screen_page(&title).upcast::<gtk::Widget>(),
            };
            stack.add_child(&page);
            stack.set_visible_child(&page);
            // Each pick starts its own screen: nothing kept from the last (`.id(selection)`).
            let old: Vec<gtk::Widget> = {
                let mut v = Vec::new();
                let mut c = stack.first_child();
                while let Some(child) = c {
                    c = child.next_sibling();
                    if child != page {
                        v.push(child);
                    }
                }
                v
            };
            let stack2 = stack.clone();
            gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
                for child in old {
                    if child.parent().is_some() && stack2.visible_child().as_ref() != Some(&child) {
                        stack2.remove(&child);
                    }
                }
            });
        })
    };

    // Coach, signed in with KIFF, opens Coach mode over what's on screen; anything else is a
    // screen beside the sidebar. In the sample, Coach is its intro.
    let route: Rc<dyn Fn(Selection)> = {
        let (select, mode, selection) = (select.clone(), mode.clone(), selection.clone());
        Rc::new(move |s: Selection| {
            if s == Selection::Coach && has_coach {
                // Nothing on screen yet: the Overview behind it.
                if selection.borrow().is_none() {
                    select(Selection::Overview);
                }
                mode.open();
            } else {
                select(s);
            }
        })
    };
    // The sidebar's rows and buttons, as drawn now and when drawn again.
    let wire: Wire = {
        let (select, route, rows, finishes, chosen) = (
            select.clone(),
            route.clone(),
            rows.clone(),
            finishes.clone(),
            selection.clone(),
        );
        Rc::new(move |list, account, coach, plan| {
            {
                let (select, rows, finishes) = (select.clone(), rows.clone(), finishes.clone());
                let selection = chosen.clone();
                list.connect_row_activated(move |_, row| {
                    // An open trial's row: its taf's page, drawn again with the trial's sheet
                    // over it, even when that page is open already.
                    if let Some(key) = row.widget_name().strip_prefix(TRIAL_ROW) {
                        crate::versions::OPEN.with(|o| *o.borrow_mut() = Some("trial"));
                        selection.borrow_mut().take();
                        select(Selection::Taf(key.to_string()));
                        return;
                    }
                    // Finish setting up: Coach on the chat where the setup stopped
                    // (`finishSetup`).
                    if let Some((_, session)) = finishes.borrow().iter().find(|(r, _)| r == row) {
                        crate::coach_start::finish(session);
                        return;
                    }
                    let chosen = rows
                        .borrow()
                        .iter()
                        .find(|(r, _)| r == row)
                        .map(|(_, s)| s.clone());
                    if let Some(s) = chosen {
                        select(s);
                    }
                });
            }
            {
                let select = select.clone();
                account.connect_clicked(move |_| select(Selection::Account));
            }
            if let Some(coach) = coach {
                let route = route.clone();
                coach.connect_clicked(move |_| route(Selection::Coach));
            }
            if let Some(plan) = plan {
                let select = select.clone();
                plan.connect_clicked(move |_| select(Selection::Usage));
            }
        })
    };
    wire(
        &list,
        &account_button,
        coach_button.as_ref(),
        plan_button.as_ref(),
    );
    let redraw: HomeRead = {
        let (select, now, stack) = (select.clone(), now.clone(), stack.clone());
        let (w, rows, finishes, selection) =
            (w.clone(), rows.clone(), finishes.clone(), selection.clone());
        // The place being put back, and on which page: drawn again before it's there, that page has no place of its own yet.
        type GoingBack = Option<(
            gtk::glib::WeakRef<gtk::ScrolledWindow>,
            crate::widgets::Reading,
        )>;
        let going_back: Rc<RefCell<GoingBack>> = Rc::default();
        let side_down: Rc<Cell<Option<f64>>> = Rc::default();
        let (side, list_now, icon_now, unreachable, screens) = (
            side.clone(),
            list_now.clone(),
            icon_now.clone(),
            unreachable.clone(),
            screens.clone(),
        );
        Rc::new(move |model: &SidebarModel, read: Screens| {
            let Ok(lines) = model.lines(&w, chrono::Local::now()) else {
                return;
            };
            let at = Now::of(model, lines, read);
            let was = now.replace(at.clone());
            let (lines, gallery) = (&at.lines, &at.screens.gallery);
            // What the Unreachable line said stays, until the window says otherwise.
            let line = unreachable.borrow().first_child();
            // Whether the focus was in the sidebar: it goes back there once it's drawn again, so
            // a second Ctrl+R or F5 still reaches it.
            let old_side = side.borrow().clone();
            let focused = old_side.root().and_then(|r| r.focus()).is_some_and(|f| {
                f.is_ancestor(&old_side) || &f == old_side.upcast_ref::<gtk::Widget>()
            });
            // Where the list of tafs was scrolled to: it jumped to its top at each read of Home, under the person's hand.
            // Drawn twice in a row, where it was at the first: the second one hasn't come to its place yet.
            let down = side_down
                .take()
                .or_else(|| scroller_in(old_side.upcast_ref()).map(|s| s.vadjustment().value()));
            rows.borrow_mut().clear();
            finishes.borrow_mut().clear();
            let foot = self::sidebar(
                &w,
                lines,
                &rows,
                &finishes,
                gallery.as_ref(),
                !model.tafs.is_empty(),
            );
            screens.remove(&*side.borrow());
            screens.prepend(&foot.pane);
            if let (Some(s), Some(down)) = (scroller_in(foot.pane.upcast_ref()), down) {
                side_down.set(Some(down));
                let there = side_down.clone();
                crate::widgets::read_on(&s, crate::widgets::Reading::down(down), move || {
                    there.set(None)
                });
            }
            if let Some(line) = line {
                line.unparent();
                foot.unreachable.append(&line);
            }
            wire(
                &foot.list,
                &foot.account,
                foot.coach.as_ref(),
                foot.plan.as_ref(),
            );
            *side.borrow_mut() = foot.pane;
            *list_now.borrow_mut() = foot.list;
            *icon_now.borrow_mut() = foot.account_icon;
            *unreachable.borrow_mut() = foot.unreachable;
            if let Some(s) = selection.borrow().as_ref() {
                mark_chosen(&rows, &list_now.borrow(), &icon_now.borrow(), s);
            }
            if focused {
                let list = list_now.borrow().clone();
                match list.selected_row() {
                    Some(row) => row.grab_focus(),
                    None => list.grab_focus(),
                };
            }
            // Coach's results open the tafs there are now.
            crate::coach::home_read(at.screens.coach_listed.clone());
            crate::versions::home_read();
            let open = selection.borrow().clone();
            if let Some(open) = open.filter(|s| at.outdates(&was, s)) {
                // Drawn again by itself, it stays where the person was reading; drawn twice in a row, where they were at the first.
                let scroller = || stack.visible_child().and_then(|p| scroller_in(&p));
                let place = scroller().map(|s| {
                    going_back
                        .take()
                        .filter(|(page, _)| page.upgrade().as_ref() == Some(&s))
                        .map_or_else(|| crate::widgets::reading_at(&s), |(_, place)| place)
                });
                selection.borrow_mut().take();
                if open == Selection::NeedsYou {
                    crate::brief::stay();
                }
                select(open.clone());
                if let (Some(s), Some(place)) = (scroller(), place) {
                    going_back.replace(Some((s.downgrade(), place.clone())));
                    let going_back = going_back.clone();
                    let page = s.downgrade();
                    crate::widgets::read_on(&s, place, move || {
                        // Its own, and not a newer page's.
                        going_back.borrow_mut().take_if(|(of, _)| *of == page);
                    });
                }
            }
        })
    };
    *holder.borrow_mut() = Some(route.clone());
    // Coach opened from elsewhere (a new taf, a job handed over, a setup to finish): Coach mode
    // afresh, even when it's open already, so it opens on what was asked.
    if has_coach {
        let (select, mode, selection) = (select.clone(), mode.clone(), selection.clone());
        crate::coach_start::set_opener(Some(Rc::new(move || {
            // Nothing on screen yet: the Overview behind it.
            if selection.borrow().is_none() {
                select(Selection::Overview);
            }
            mode.open_afresh();
        })));
    } else {
        crate::coach_start::set_opener(None);
    }
    route(first);
    Shell {
        root,
        selection,
        unreachable,
        route,
        redraw,
    }
}

/// A page's own scroller: the first one in it.
fn scroller_in(page: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
    if let Some(s) = page.downcast_ref::<gtk::ScrolledWindow>() {
        return Some(s.clone());
    }
    let mut child = page.first_child();
    while let Some(c) = child {
        if let Some(s) = scroller_in(&c) {
            return Some(s);
        }
        child = c.next_sibling();
    }
    None
}

/// What wires a sidebar's list, Account, Coach and Plan to what they open.
type Wire = Rc<dyn Fn(&gtk::ListBox, &gtk::Button, Option<&gtk::Button>, Option<&gtk::Button>)>;

/// The list shows what's chosen: a row of it, or none for Account at the foot, whose mark is
/// filled while Account or a screen it opens is.
fn mark_chosen(
    rows: &RefCell<Vec<(gtk::ListBoxRow, Selection)>>,
    list: &gtk::ListBox,
    account_icon: &gtk::Image,
    s: &Selection,
) {
    match rows.borrow().iter().find(|(_, sel)| sel == s) {
        Some((row, _)) => list.select_row(Some(row)),
        None => list.unselect_all(),
    }
    let account_open = matches!(
        s,
        Selection::Account
            | Selection::Devices
            | Selection::People
            | Selection::KiffAccount
            | Selection::TimeZone
            | Selection::Alerts
            | Selection::Buying
            | Selection::Language
    );
    account_icon.set_icon_name(Some(icon_for(if account_open {
        "person.crop.circle.fill"
    } else {
        "person.crop.circle"
    })));
    if account_open {
        account_icon.add_css_class("open");
    } else {
        account_icon.remove_css_class("open");
    }
}

/// The sidebar and the parts of it the window acts on.
struct Foot {
    pane: gtk::Box,
    list: gtk::ListBox,
    account_icon: gtk::Image,
    account: gtk::Button,
    coach: Option<gtk::Button>,
    plan: Option<gtk::Button>,
    unreachable: gtk::Box,
}

/// The sidebar: its list (the brand, the screens, NEEDS YOU, YOUR TAFS) and its foot.
fn sidebar(
    w: &WordBook,
    lines: &SidebarLines,
    rows: &Rc<RefCell<Vec<(gtk::ListBoxRow, Selection)>>>,
    finishes: &Rc<RefCell<Vec<(gtk::ListBoxRow, String)>>>,
    gallery: Option<&Rc<crate::recipes::GalleryPane>>,
    has_tafs: bool,
) -> Foot {
    let pane = gtk::Box::new(gtk::Orientation::Vertical, 0);
    pane.add_css_class("tafs-sidebar");
    pane.set_size_request(SIDEBAR_WIDTH, -1);
    pane.set_hexpand(false);

    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::Single);
    list.set_activate_on_single_click(true);
    list.set_margin_top(24);
    list.set_margin_bottom(12);
    let add = |row: gtk::ListBoxRow, s: Option<Selection>| {
        if let Some(s) = s {
            rows.borrow_mut().push((row.clone(), s));
        } else {
            row.set_selectable(false);
            row.set_activatable(false);
            row.add_css_class("header");
        }
        list.append(&row);
    };

    // The mascot and "tafs": the way to the Overview, and what opens first.
    let brand = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    brand.append(&mascot(34));
    let name = gtk::Label::new(Some(&lines.brand));
    name.add_css_class("brand");
    brand.append(&name);
    brand.set_margin_top(4);
    brand.set_margin_bottom(4);
    let row = sidebar_row(&brand, 52);
    // The mark is the list's header: no fill when the Overview is open (`listRowBackground(.clear)`).
    row.add_css_class("brand-row");
    row.update_property(&[gtk::accessible::Property::Label(&lines.brand)]);
    add(row, Some(Selection::Overview));
    add(gap(16), None);

    // The app's screens, each an item, with Needs you's count as a plain grey number.
    for item in &lines.screens {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        let icon = symbol(icon_for(item.symbol), 20);
        // A halt's hand is red; every other screen's icon is ink.
        icon.add_css_class(if item.symbol.starts_with("hand.") {
            "tafs-no"
        } else {
            "tafs-ink"
        });
        b.append(&icon);
        let title = gtk::Label::new(Some(&item.title));
        title.add_css_class("row-title");
        title.set_xalign(0.0);
        // Halt all's state, in red under its title, while it isn't running.
        match &item.line {
            Some(line) => {
                let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
                v.set_hexpand(true);
                v.set_valign(gtk::Align::Center);
                v.append(&title);
                v.append(&text(line, 13, 400, &["tafs-no"]));
                b.append(&v);
            }
            None => {
                title.set_hexpand(true);
                b.append(&title);
            }
        }
        if let Some(badge) = &item.badge {
            let count = gtk::Label::new(Some(badge));
            count.add_css_class("row-badge");
            b.append(&count);
        }
        let row = sidebar_row(&b, 52);
        row.update_property(&[gtk::accessible::Property::Label(&item.accessible)]);
        add(row, Some(item.selection.clone()));
    }

    // NEEDS YOU: each held call, its taf and summary, why and when it lapses.
    if let Some(label) = &lines.held_label {
        add(section(label, true), None);
        for held in &lines.held {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            dot.add_css_class("tafs-dot");
            dot.set_size_request(8, 8);
            dot.set_valign(gtk::Align::Center);
            b.append(&dot);
            let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
            v.set_hexpand(true);
            v.set_valign(gtk::Align::Center);
            v.append(&one_line(&held.title, 14, 600, &["held-title"]));
            v.append(&one_line(&held.line, 12, 400, &["held-line"]));
            b.append(&v);
            let row = sidebar_row(&b, 56);
            row.update_property(&[gtk::accessible::Property::Label(&format!(
                "{}, {}",
                held.title, held.line
            ))]);
            add(row, Some(held.selection.clone()));
        }
    }

    // A taf's row (`tafLinks`, `tafRow`): its avatar, name and what it's doing, opening its page.
    let taf_row = |taf: &tafs_core::sidebar::TafRow| {
        let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        // The mascot's still for its state (`taf.face`); other screens keep the coloured initial.
        b.append(&crate::widgets::taf_face(
            taf.face,
            taf.color_index,
            34,
            taf.rim,
        ));
        let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
        v.set_hexpand(true);
        v.set_valign(gtk::Align::Center);
        // Its name, and its badge after it where it has one (a trial's "Trial"): white on the amber,
        // as the iPad's capsule.
        let name = one_line(&taf.name, 15, 600, &["row-title"]);
        match &taf.badge {
            Some(badge) => {
                let line = gtk::Box::new(gtk::Orientation::Horizontal, 6);
                name.set_hexpand(false);
                line.append(&name);
                let b = gtk::Label::new(Some(badge));
                b.add_css_class("tafs-taf-badge");
                b.set_valign(gtk::Align::Center);
                line.append(&b);
                v.append(&line);
            }
            None => v.append(&name),
        }
        v.append(&one_line(
            &taf.now,
            13,
            400,
            &["taf-now", tone_class(taf.tone)],
        ));
        b.append(&v);
        b.set_margin_top(2);
        b.set_margin_bottom(2);
        let row = sidebar_row(&b, 60);
        row.update_property(&[gtk::accessible::Property::Label(&format!(
            "{}, {}",
            taf.name, taf.now
        ))]);
        row
    };

    // YOUR TAFS: those relevant now; all of them are on the Overview.
    if let Some(label) = &lines.your_tafs_label {
        add(section(label, false), None);
        for taf in &lines.your_tafs {
            add(taf_row(taf), Some(Selection::Taf(taf.key.clone())));
            // Its open trial, a row of its own under it (`tafLinks`): it opens the taf's page
            // with the trial's sheet over it, where a trial is on Linux.
            if let Some(trial) = &taf.trial {
                let row = taf_row(trial);
                // Its taf's key, read when it's chosen (`TRIAL_ROW`).
                row.set_widget_name(&format!("{TRIAL_ROW}{}", taf.key));
                if let Some(child) = row.child() {
                    child.set_margin_start(18);
                }
                add(row.clone(), None);
                row.set_activatable(true);
                row.remove_css_class("header");
            }
        }
        // A taf being set up, among the tafs, by its name, with no state. Its line is Finish setting
        // up's words, from tafs cloud; where Coach can finish it (`canFinishSetup`), the row opens
        // Coach on the chat where the setup stopped, else nothing. Discard, for the person whose
        // setup it was, is signed, so it's there, dimmed.
        for (taf, discard) in &lines.setting_up {
            let b = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            b.append(&crate::widgets::taf_face(
                taf.face,
                taf.color_index,
                34,
                None,
            ));
            let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
            v.set_hexpand(true);
            v.set_valign(gtk::Align::Center);
            v.append(&one_line(&taf.name, 15, 600, &["row-title"]));
            if !taf.now.is_empty() {
                v.append(&one_line(
                    &taf.now,
                    13,
                    400,
                    &["taf-now", tone_class(taf.tone)],
                ));
            }
            b.append(&v);
            b.set_margin_top(2);
            b.set_margin_bottom(2);
            let row = sidebar_row(&b, 60);
            row.set_widget_name("home.setting-up");
            row.update_property(&[gtk::accessible::Property::Label(&if taf.now.is_empty() {
                taf.name.clone()
            } else {
                format!("{}, {}", taf.name, taf.now)
            })]);
            match lines.finish.get(&taf.key) {
                Some(session) => {
                    row.set_widget_name("home.finish-setup");
                    row.set_selectable(false);
                    finishes.borrow_mut().push((row.clone(), session.clone()));
                    list.append(&row);
                }
                None => add(row, None),
            }
            if let Some(discard) = discard {
                let d = gtk::Button::with_label(&discard.words.button);
                d.add_css_class("tafs-outline");
                d.add_css_class("tafs-soft");
                d.set_halign(gtk::Align::End);
                d.set_hexpand(false);
                d.set_widget_name("home.discard-setup");
                // Its yes is signed behind the approval key, as a removal is: the can't-approve
                // line under it, and nothing is revoked or sent.
                let slot = crate::approval::refusal_slot();
                slot.set_margin_start(8);
                slot.set_margin_end(8);
                let (w2, discard2, slot2) = (w.clone(), discard.clone(), slot.clone());
                d.connect_clicked(move |b| ask_discard(&w2, &discard2, &slot2, b));
                add(sidebar_row(&d, 0), None);
                add(sidebar_row(&slot, 0), None);
                if DISCARD.with(|o| o.replace(false)) {
                    let d = d.clone();
                    gtk::glib::timeout_add_local_once(
                        std::time::Duration::from_millis(400),
                        move || d.emit_clicked(),
                    );
                }
            }
        }
        if let Some(none) = &lines.no_tafs {
            let l = text(none, 13, 400, &["tafs-dim"]);
            let row = sidebar_row(&l, 0);
            add(row, None);
        }
    }
    // SHARED WITH YOU: the tafs shared with this person to use, relevant now.
    if let Some(label) = &lines.shared_label {
        add(section(label, false), None);
        for taf in &lines.shared {
            add(taf_row(taf), Some(Selection::Taf(taf.key.clone())));
        }
    }

    // The jobs, to browse with nothing created: with or without tafs, once tafs cloud sends the
    // row's words (`ExploreRow`).
    if let Some(pane) = gallery {
        if let Some(words) = pane.gallery.explore() {
            let b = gtk::Button::new();
            let h = gtk::Box::new(gtk::Orientation::Horizontal, 10);
            h.append(&symbol("view-grid-symbolic", 15));
            h.append(&one_line(words, 14, 600, &["tafs-ink"]));
            b.set_child(Some(&h));
            b.add_css_class("tafs-plain");
            b.set_widget_name("home.explore");
            let pane = pane.clone();
            b.connect_clicked(move |b| {
                crate::recipes::gallery(&pane, crate::recipes::GalleryMode::Browse, b)
            });
            add(sidebar_row(&b, 44), None);
        }
        // A few jobs the account doesn't run yet, where tafs cloud shows them (`RecipeStrip`):
        // each opens its sheet; "See all jobs" opens them all.
        let strip = pane.gallery.strip_recipes();
        if has_tafs && !strip.is_empty() {
            if !pane.gallery.strip.title.trim().is_empty() {
                add(section(&pane.gallery.strip.title, false), None);
            }
            for recipe in strip {
                let h = gtk::Box::new(gtk::Orientation::Horizontal, 10);
                let bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
                bar.set_size_request(4, 28);
                bar.set_valign(gtk::Align::Center);
                bar.add_css_class("tafs-strip-bar");
                if let Some(color) = crate::recipes::strip_tint(pane, recipe) {
                    bar.set_widget_name(&crate::style::tint_name("strip"));
                    crate::style::tint_bar(&bar, &color);
                }
                h.append(&bar);
                let lead = text(recipe.lead(), 14, 400, &["tafs-ink"]);
                lead.set_lines(2);
                lead.set_ellipsize(gtk::pango::EllipsizeMode::End);
                h.append(&lead);
                let b = gtk::Button::new();
                b.set_child(Some(&h));
                b.add_css_class("tafs-plain");
                let (pane, recipe) = (pane.clone(), recipe.clone());
                b.connect_clicked(move |b| crate::recipes::strip_sheet(&pane, &recipe, b));
                add(sidebar_row(&b, 40), None);
            }
            if let Some(words) = pane.gallery.see_all() {
                let b = gtk::Button::new();
                b.set_child(Some(&one_line(words, 14, 600, &["tafs-ink"])));
                b.add_css_class("tafs-plain");
                b.set_widget_name("home.recipe-strip.all");
                let pane = pane.clone();
                b.connect_clicked(move |b| {
                    crate::recipes::gallery(&pane, crate::recipes::GalleryMode::Browse, b)
                });
                add(sidebar_row(&b, 44), None);
            }
        }
    }

    // OTHER AGENTS WITH CARDS: agents made through KIFF's API, not run by tafs, apart.
    if let Some(label) = &lines.others_label {
        add(section(label, false), None);
        for taf in &lines.others {
            // Its setup stopped partway: Coach's chat where it stopped, where Coach can finish it.
            match lines.finish.get(&taf.key) {
                Some(session) => {
                    let row = taf_row(taf);
                    row.set_widget_name("home.finish-setup");
                    row.set_selectable(false);
                    finishes.borrow_mut().push((row.clone(), session.clone()));
                    list.append(&row);
                }
                None => add(taf_row(taf), Some(Selection::Taf(taf.key.clone()))),
            }
        }
    }

    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&list));
    pane.append(&scroller);
    // Pull to refresh: Home read again, signed in with KIFF; the sample's sidebar has nothing to
    // read, so it takes no pull and no keys.
    if let Some(pull) = HOME_PULL.with(|h| h.borrow().clone()) {
        crate::widgets::refreshable(&scroller, &pane, pull);
    }

    // Coach, then the account just under it: always in sight.
    let foot = gtk::Box::new(gtk::Orientation::Vertical, 8);
    foot.set_margin_start(16);
    foot.set_margin_end(16);
    foot.set_margin_top(12);
    foot.set_margin_bottom(12);
    // + New, signed in with KIFF (`canStartTafs`): every ready-made job where tafs cloud sends the
    // gallery (`.create`), else Coach in a new conversation (`startNewTaf`).
    if let Some(words) = &lines.start_new {
        let b = gtk::Button::new();
        b.add_css_class("tafs-primary");
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.set_halign(gtk::Align::Center);
        inner.append(&symbol("list-add-symbolic", 15));
        inner.append(&one_line(words, 15, 600, &[]));
        b.set_child(Some(&inner));
        b.update_property(&[gtk::accessible::Property::Label(words)]);
        b.set_widget_name("home.new");
        let gallery = gallery.cloned();
        b.connect_clicked(move |b| match &gallery {
            Some(pane) => {
                crate::recipes::gallery(pane, crate::recipes::GalleryMode::Create, b);
            }
            None => crate::coach_start::new_taf(),
        });
        foot.append(&b);
    }
    // KIFF can't be reached just now, with the status page; nothing when all is well.
    let unreachable = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    unreachable.set_widget_name("unreachable");
    unreachable_line(&unreachable, lines.unreachable.as_ref());
    foot.append(&unreachable);
    // A newer tafs for Linux is out: one line that opens its page; nothing when there's none.
    foot.append(&crate::update::line(w));
    // The plan, only when it needs the owner (`PlanLine`): tafs cloud's words, then Plan & usage,
    // which it opens.
    let mut plan_button = None;
    if let Some(plan) = &lines.plan {
        let class = match plan.tone {
            tafs_core::sidebar::Tone::No => "tafs-no",
            _ => "tafs-amber-text",
        };
        let b = gtk::Button::new();
        b.add_css_class("tafs-plain");
        let h = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        let dot = gtk::Label::new(Some("●"));
        dot.add_css_class(class);
        dot.add_css_class("tafs-plan-dot");
        dot.set_valign(gtk::Align::Start);
        h.append(&dot);
        let words = text(&plan.words, 13, 400, &[class]);
        words.set_hexpand(true);
        h.append(&words);
        let title = one_line(&plan.title, 12, 600, &["tafs-amber-text"]);
        title.set_valign(gtk::Align::Start);
        h.append(&title);
        b.set_child(Some(&h));
        b.set_widget_name("plan-line");
        b.update_property(&[gtk::accessible::Property::Label(&plan.accessible)]);
        foot.append(&b);
        plan_button = Some(b);
    }
    let mut coach_button = None;
    if let Some(coach) = &lines.coach {
        let b = gtk::Button::new();
        b.add_css_class("tafs-coach");
        let inner = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        inner.set_halign(gtk::Align::Center);
        inner.append(&symbol(icon_for("sparkle"), 17));
        inner.append(&one_line(coach, 15, 600, &[]));
        b.set_child(Some(&inner));
        b.update_property(&[gtk::accessible::Property::Label(
            &w.line("coach.coach_mode").unwrap_or_default(),
        )]);
        foot.append(&b);
        coach_button = Some(b);
    }
    let account = gtk::Button::new();
    account.add_css_class("tafs-account");
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    let icon = symbol(icon_for("person.crop.circle"), 20);
    inner.append(&icon);
    let v = gtk::Box::new(gtk::Orientation::Vertical, 1);
    v.set_valign(gtk::Align::Center);
    v.append(&one_line(&lines.account, 14, 600, &["account-title"]));
    if let Some(label) = &lines.account_label {
        v.append(&one_line(label, 12, 400, &["account-label"]));
    }
    inner.append(&v);
    account.set_child(Some(&inner));
    account.update_property(&[gtk::accessible::Property::Label(&lines.account_accessible)]);
    foot.append(&account);
    pane.append(&foot);
    Foot {
        pane,
        list,
        account_icon: icon,
        account,
        coach: coach_button,
        plan: plan_button,
        unreachable,
    }
}

/// A row's line colour: dim, or what went wrong in the amber, or red when it's failing.
fn tone_class(tone: tafs_core::sidebar::Tone) -> &'static str {
    match tone {
        tafs_core::sidebar::Tone::Dim => "dim",
        tafs_core::sidebar::Tone::Amber => "amber",
        tafs_core::sidebar::Tone::No => "no",
    }
}

thread_local! {
    /// `--page discard-setup`: the first taf being set up's Discard, tapped.
    pub static DISCARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Discard's ask (`DiscardSettingUpButton`'s confirmation): tafs cloud's title (else the button's
/// words), its words, its yes (red) and its no (else Cancel). Yes is approved with this computer's
/// security key where it has one, and Home is read again once it went, so the row goes; else this
/// computer says it can't approve, in `slot`.
fn ask_discard(
    w: &WordBook,
    discard: &tafs_core::sidebar::Discard,
    slot: &gtk::Box,
    over: &gtk::Button,
) {
    use adw::prelude::{AdwDialogExt, AlertDialogExt};
    let words = &discard.words;
    let title = if words.title.is_empty() {
        &words.button
    } else {
        &words.title
    };
    let ask = adw::AlertDialog::new(Some(title), None);
    if !words.text.is_empty() {
        ask.set_body(&words.text);
    }
    let no = if words.no.is_empty() {
        w.line("common.cancel").unwrap_or_default()
    } else {
        words.no.clone()
    };
    ask.add_response("no", &no);
    ask.add_response("yes", &words.yes);
    ask.set_response_appearance("yes", adw::ResponseAppearance::Destructive);
    ask.set_default_response(Some("no"));
    ask.set_close_response("no");
    // Named as the iPad names it to Face ID: tafs cloud's own title, else its button.
    let what = Some(title.clone()).filter(|t| !t.is_empty());
    let (w, act, slot) = (w.clone(), discard.act(), slot.clone());
    ask.connect_response(None, move |_, answer| {
        if let (true, Some(act)) = (answer == "yes", &act) {
            crate::approval::refuse_then(
                &w,
                tafs_core::sidebar::Mode::Kiff,
                act,
                what.clone(),
                vec![],
                &slot,
                Rc::new(reread_home),
            );
        }
    });
    ask.present(Some(over));
}

fn sidebar_row(child: &impl IsA<gtk::Widget>, min_height: i32) -> gtk::ListBoxRow {
    let row = gtk::ListBoxRow::new();
    row.set_child(Some(child));
    if min_height > 0 {
        row.set_size_request(-1, min_height);
    }
    row
}

/// A section's label, as the iPad's list header: the eyebrow, with room above it.
fn section(label: &str, amber: bool) -> gtk::ListBoxRow {
    let e = eyebrow(label, amber);
    e.set_margin_top(20);
    e.set_margin_bottom(8);
    let row = sidebar_row(&e, 0);
    row.set_selectable(false);
    row
}

fn gap(h: i32) -> gtk::ListBoxRow {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_size_request(-1, h);
    sidebar_row(&b, 0)
}

/// The words of what's open beside the sidebar.
fn title_of(
    w: &WordBook,
    lines: &SidebarLines,
    tafs: &[(String, String)],
    s: &Selection,
) -> String {
    let l = |k: &str| w.line(k).unwrap_or_default();
    match s {
        Selection::Overview => l("home.overview.title"),
        Selection::Account => lines.account.clone(),
        Selection::Coach => l("coach.coach_mode"),
        Selection::Devices => l("settings.devices.title"),
        Selection::People => l("people.title"),
        Selection::Files(_) => l("files.title"),
        Selection::Chrome => l("chrome.title"),
        Selection::KiffAccount => l("settings.kiff_account"),
        Selection::TimeZone => l("settings.time_zone_title"),
        Selection::Language => l("settings.language_title"),
        Selection::Alerts => l("settings.alerts"),
        Selection::Buying => l("buying.title"),
        Selection::Titled(title) => title.clone(),
        Selection::Halt(_) => l("taf.halt.title"),
        Selection::Taf(key) | Selection::Held { taf: key, .. } => tafs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, n)| n.clone())
            .unwrap_or_default(),
        other => lines
            .screens
            .iter()
            .find(|i| &i.selection == other)
            .map(|i| i.title.clone())
            .unwrap_or_default(),
    }
}

/// A screen not ported yet: its title alone, where the iPad's large title is.
fn screen_page(title: &str) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    b.set_margin_start(24);
    b.set_margin_end(24);
    b.set_margin_top(32);
    let t = text(title, 34, 700, &["tafs-ink"]);
    t.set_width_chars(16);
    b.append(&t);
    crate::widgets::ground(&b);
    b
}

/// Why this computer is view-only, for the notice beside the sidebar.
pub enum ViewOnly {
    /// Signed in in the browser: it asks its person's phone, and can be added with it too. The function opens the pairing.
    CanPair(Rc<dyn Fn()>),
    /// Added with the phone already: its key is in software, so it still approves nothing, and
    /// approvals go to the phone. No button: pairing again can't lift it (as tafs-macos
    /// #90 does on macOS 12).
    Paired,
}

/// What a view-only computer can't do, and where it's done instead. One line however it signed in: one that nobody paired asks
/// its person's own phone too (`asks::may_ask`), so it's never told that it has to be added first. The notice is there only while
/// this computer approves nothing, so it offers no passkey.
const VIEW_ONLY_LEAD: &str = "pair.asks_phone_only";

/// This computer is view-only: "This computer can't sign approvals itself. Approve on your phone.", with Add
/// this computer before it's paired, and nothing to press once it is.
fn view_only_notice(w: &WordBook, why: ViewOnly) -> gtk::Box {
    let device = w.line("device.linux").unwrap_or_default();
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    b.add_css_class("tafs-notice");
    let v = gtk::Box::new(gtk::Orientation::Vertical, 2);
    v.set_hexpand(true);
    v.append(&text(
        &w.line("pair.view_only.title").unwrap_or_default(),
        15,
        600,
        &["tafs-ink"],
    ));
    let lead = text(
        &w.get(VIEW_ONLY_LEAD, &[("device", &device)])
            .unwrap_or_default(),
        13,
        400,
        &["tafs-soft"],
    );
    // A width it never wraps below: the window's least size is measured at its least width.
    lead.set_width_chars(40);
    v.append(&lead);
    // No security key with this computer yet: what one is, so the person knows what to plug in
    // (a small USB key, not a USB stick), with the key on.
    if tafs_core::passkey::ENABLED {
        if let Ok(line) = tafs_core::security_key::words::none_paired(w) {
            let key = text(&line, 13, 400, &["tafs-soft"]);
            key.set_width_chars(40);
            v.append(&key);
        }
    }
    b.append(&v);
    let ViewOnly::CanPair(add_this) = why else {
        return b;
    };
    let add = outline(
        &w.get("pair.view_only.add", &[("device", &device)])
            .unwrap_or_default(),
    );
    add.set_hexpand(false);
    add.set_valign(gtk::Align::Center);
    add.connect_clicked(move |_| add_this());
    b.append(&add);
    b
}

#[cfg(test)]
mod opened_from_coach_tests {
    /// Attack: Coach fills the window, "Open the taf" opens it behind Coach, and to its person nothing happens.
    #[test]
    fn what_coach_opens_is_seen_from_the_whole_window_too() {
        let this = include_str!("shell.rs");
        let page = &this[this.find("mode.set_page(Rc::new(move |chrome| {").unwrap()..];
        let page = &page[..page.find("\n        }));\n").unwrap()];
        let narrows = page.find("narrow();").unwrap();
        // As it is when something is opened, not as it was when the page was made.
        assert!(page.contains("chrome.full.clone()") && page.contains("if full() {"));
        assert!(narrows < page.find("open(s);").unwrap());
        assert!(!page[page.find("crate::coach::page(").unwrap()..].contains("open.clone()"));
    }
}
