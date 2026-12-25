//! Plan & usage beside the sidebar (`UsageView`): tafs cloud's balance (`BalancePanel`), then the
//! credits the tafs used (`CreditsPanel`), this period or the one before, each taf's row opening
//! its runs (`TafCreditsView`, `CreditsRunRow`). Every line is tafs cloud's words, as it writes
//! them: the screen adds nothing but their order. The reads are in `tafs-core/src/usage.rs`.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use tafs_core::approval::NotReady;
use tafs_core::sidebar::Mode;
use tafs_core::signed::Act;
use tafs_core::usage::{
    answered, credits_path, sample_balance, sample_credits, taf_credits_path, tone, Balance,
    Credits, TafCredits, Tone, BALANCE_PATH,
};
use tafs_core::usage::{
    ask_request, ask_sheet, asked_line, asks, billing_line, can_ask, decline_act, decline_sheet,
    last_answer, not_sent, not_withdrawn, offered_packs, open_requests, request_line,
    solo_still_renews, waiting, withdraw_request, KiffUsage, PackRequest,
};
use tafs_core::words::WordBook;

use crate::widgets::{eyebrow, one_line, outline, panel, primary, symbol, text};

/// Where Plan & usage is read from.
#[derive(Clone)]
pub enum UsageSource {
    /// The sample's words (`sampleBalance`, `sampleCredits`).
    Sample,
    /// tafs cloud, as the session.
    Cloud {
        token: String,
        languages: Vec<&'static str>,
        /// `managesBilling`: KIFF's `billing.manage`, none said counting as allowed.
        manages_billing: bool,
        /// `mayUseCoach`: a run's page offers Ask Coach only to someone who may, and who manages
        /// its taf (`KnobRequestDetail.offersAskCoach`).
        may_use_coach: bool,
    },
    /// A file of synthetic answers (`--usage`, the screenshots signed in with KIFF): its
    /// `balance`, `credits` and `usage`, and whether the person manages billing.
    File(std::path::PathBuf),
    /// Nothing to read (signed out, or a screenshot of the contracts): the screen is empty.
    None,
}

/// A tafs cloud taf's name, by its id, for its runs' title, and whether this person manages it
/// (a run's own page offers Try the reply now to whoever does).
pub type Names = Rc<Vec<(String, String, bool)>>;

/// What has been read, each read on its own: one that fails keeps what was read and says why.
#[derive(Default)]
struct State {
    /// Read on this screen: an earlier read isn't shown as now.
    read: bool,
    balance: Option<Balance>,
    balance_error: Option<String>,
    credits: Option<Credits>,
    credits_error: Option<String>,
    previous: Option<Credits>,
    previous_error: Option<String>,
    /// The period before was asked for and its read is over, whatever it gave.
    previous_read: bool,
    /// Which period the Credits panel shows.
    showing_previous: bool,
    /// KIFF's usage read, and why it couldn't be read.
    usage: Option<KiffUsage>,
    usage_error: Option<String>,
    /// What kiff.dev sells the account now, as KIFF says (`GET /v1/offering?channel=web`);
    /// none until read, or when its read failed in any way.
    offering: Option<tafs_core::offering::Offering>,
    /// `planMessage`: why asking or withdrawing didn't go.
    plan_message: Option<String>,
    /// Where a tap would have signed, this computer's words: under the balance's Raise (the iPad's
    /// `why`), and where the plan's message goes (answering a raise request).
    raise_refused: Option<NotReady>,
    plan_refused: Option<NotReady>,
    /// `refreshUsage` is on its way: a pull asks nothing more.
    refreshing: bool,
    /// A Buy is asking KIFF for kiff.dev's upgrade page: another press asks nothing more.
    buying: bool,
}

thread_local! {
    /// `--page usage-ask` or `usage-decline`: Ask an admin's sheet, or the first request's
    /// Decline, opens once the page is read, for its screenshot.
    pub static OPEN: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// A taf's runs to open once Plan & usage is drawn: its Usage row on its Card tab.
    static RUNS_OF: RefCell<Option<String>> = const { RefCell::new(None) };
    /// Plan & usage opens on Choose a plan: Get tafs ready's Choose.
    static PLANS_FIRST: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The session's count: a sign-out or another account moves it on, and an answer to a press
    /// made before then opens nothing.
    static SESSION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The session whose Buy is asking KIFF for kiff.dev's upgrade page, kept past the page: a
    /// press on Plan & usage drawn again asks nothing more until it's over.
    static BUYING: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// Signed out, or another account: a Buy on its way opens nothing, and the next asks anew.
pub fn forget() {
    SESSION.with(|g| g.set(g.get().wrapping_add(1)));
    BUYING.with(|c| c.set(None));
}

/// Get tafs ready's Choose: Plan & usage opens on Choose a plan.
pub fn open_plans() {
    PLANS_FIRST.with(|p| p.set(true));
}

/// A taf's Usage row (`TafCreditsView` from its page): Plan & usage opens on its runs, this period.
pub fn open_runs_of(taf: &str) {
    RUNS_OF.with(|r| *r.borrow_mut() = Some(taf.to_string()));
}

/// What the screen's buttons act on: the words, what was read, and reading again.
#[derive(Clone)]
struct Ctx {
    w: Rc<WordBook>,
    state: Rc<RefCell<State>>,
    redraw: Redraw,
    source: UsageSource,
    /// `refreshUsage`: KIFF's usage and the balance, read again.
    reload: Rc<dyn Fn()>,
    /// Choose a plan, over the screen.
    open_plans: Rc<dyn Fn()>,
    /// Plan & usage's own screens, kept through every redraw: while they are in a window, the
    /// page is still showing.
    page: gtk::glib::WeakRef<gtk::Stack>,
}

impl Ctx {
    /// Signed in with KIFF and managing billing: only they buy on kiff.dev.
    fn buys(&self) -> bool {
        buys(&self.source)
    }

    /// Signed in with KIFF, or a screenshot's account: the iPad signs only there.
    fn mode(&self) -> Mode {
        if kiff_billing(&self.source).is_some() {
            Mode::Kiff
        } else {
            Mode::SignedOut
        }
    }

    /// The tap that would sign `act`: what this computer says, kept with `put`, and nothing sent.
    fn refuse(&self, act: &Act, put: fn(&mut State, Option<NotReady>)) {
        let n = tafs_core::signed::tap(&self.w, self.mode(), act)
            .ok()
            .flatten();
        put(&mut self.state.borrow_mut(), n);
        let redraw = self.redraw.clone();
        gtk::glib::idle_add_local_once(move || redraw());
    }

    /// Raise the limit (`raiseLimit`) from the limit tafs cloud offered raising. With this
    /// computer's security key, its sheet shows the new limit and the one it's raised from, then
    /// the key's touch and PIN check the person, then the device key signs, every time; once
    /// raised, the balance is read again. Else what this computer says, kept with `put`.
    fn raise(
        &self,
        offer: &tafs_core::usage::Offer,
        over: &gtk::Widget,
        put: fn(&mut State, Option<NotReady>),
    ) {
        let act = Act::RaiseLimit {
            from_cents: offer.from_cents.unwrap_or_default(),
        };
        let kept = crate::store::load(chrono::Utc::now().timestamp());
        let signs = self.mode() == Mode::Kiff && crate::key_approval::can_sign(kept.as_ref(), &act);
        let (true, Some(kept)) = (signs, kept) else {
            return self.refuse(&act, put);
        };
        let said = move |ctx: &Ctx, line: String| {
            put(
                &mut ctx.state.borrow_mut(),
                Some(NotReady {
                    line,
                    note: None,
                    open_settings: None,
                    check_again: None,
                }),
            );
            let redraw = ctx.redraw.clone();
            gtk::glib::idle_add_local_once(move || redraw());
        };
        // No limit to raise from: nothing is raised (`noRaise`).
        let Ok(Some(details)) = tafs_core::usage::raise_lines(&self.w, offer) else {
            let line = self.w.line("card.limit_can_not_raised_right");
            return said(self, line.unwrap_or_default());
        };
        put(&mut self.state.borrow_mut(), None);
        let ctx = self.clone();
        let done: crate::key_approval::Approved = Rc::new(move |outcome| match outcome {
            Some(Ok(())) => (ctx.reload)(),
            // `limit_changed`: the balance is read again, which offers the raise from the limit
            // it is now; the line says so.
            Some(Err(line)) => {
                said(&ctx, line);
                (ctx.reload)();
            }
            None => {}
        });
        let languages =
            tafs_core::language::screen_languages(&tafs_core::language::preferred_from_env());
        crate::key_approval::sign_with_presence(
            self.w.clone(),
            over,
            kept,
            languages,
            &act,
            act.own_prompt(&self.w).as_deref(),
            details,
            done,
        );
    }
}

type Redraw = Rc<dyn Fn()>;

/// A read's words when KIFF or tafs cloud couldn't be reached at all.
fn unreached(w: &WordBook, what: &str, e: &tafs_core::signin::KiffError) -> String {
    let why = e.words(w).unwrap_or_default();
    w.get(
        "common.could_not_read_why",
        &[("what", what), ("why", &why)],
    )
    .unwrap_or(why)
}

/// Reads tafs cloud and returns what it came to.
fn cloud_read<T: Send + 'static>(
    w: &WordBook,
    source: &UsageSource,
    path: &str,
    what: &str,
    read: fn(&[u8]) -> Option<T>,
) -> Result<Option<T>, String> {
    let UsageSource::Cloud {
        token, languages, ..
    } = source
    else {
        return Ok(None);
    };
    match crate::kiff::cloud(token, languages, path) {
        Ok(a) => answered(w, &a, what, read),
        Err(e) => Err(unreached(w, what, &e)),
    }
}

pub fn page(w: Rc<WordBook>, source: UsageSource, names: Names) -> gtk::Widget {
    // The screen, and one taf's runs over it, with a way back.
    let screens = gtk::Stack::new();
    screens.set_transition_type(gtk::StackTransitionType::SlideLeftRight);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    let title = one_line(
        &w.line("usage.title").unwrap_or_default(),
        17,
        600,
        &["tafs-ink"],
    );
    title.set_halign(gtk::Align::Center);
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.set_margin_top(12);
    outer.append(&title);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&crate::widgets::page_column(
        &column,
        crate::widgets::PageColumn::Reading,
    )));
    outer.append(&scroller);
    screens.add_named(&outer, Some("usage"));
    // Choose a plan over it, with a way back (the single list: one column of plan cards).
    let plans_column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    plans_column.set_margin_start(16);
    plans_column.set_margin_end(16);
    plans_column.set_margin_top(12);
    plans_column.set_margin_bottom(12);
    let plans_head = gtk::CenterBox::new();
    plans_head.set_margin_start(12);
    plans_head.set_margin_end(12);
    let back = gtk::Button::from_icon_name("go-previous-symbolic");
    back.add_css_class("flat");
    back.set_tooltip_text(w.line("common.back").ok().as_deref());
    plans_head.set_start_widget(Some(&back));
    let plans_outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    plans_outer.set_margin_top(12);
    plans_outer.append(&plans_head);
    let plans_scroller = gtk::ScrolledWindow::new();
    plans_scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    plans_scroller.set_vexpand(true);
    plans_scroller.set_child(Some(&crate::widgets::page_column(
        &plans_column,
        crate::widgets::PageColumn::List,
    )));
    plans_outer.append(&plans_scroller);
    screens.add_named(&plans_outer, Some("plans"));
    {
        let screens = screens.clone();
        back.connect_clicked(move |_| screens.set_visible_child_name("usage"));
    }

    let state = Rc::new(RefCell::new(State::default()));
    let draw: Rc<RefCell<Option<Redraw>>> = Rc::new(RefCell::new(None));
    let redraw: Redraw = {
        let draw = draw.clone();
        Rc::new(move || {
            let f = draw.borrow().clone();
            if let Some(f) = f {
                f();
            }
        })
    };
    // Reads the period before: when it's first chosen.
    let read_previous: Rc<dyn Fn()> = {
        let (w, source, state, redraw) = (w.clone(), source.clone(), state.clone(), redraw.clone());
        Rc::new(move || {
            match source {
                UsageSource::Sample => {
                    let mut s = state.borrow_mut();
                    s.previous = sample_credits(&w, true).ok();
                    s.previous_read = true;
                    return;
                }
                UsageSource::None | UsageSource::File(_) => {
                    state.borrow_mut().previous_read = true;
                    return;
                }
                UsageSource::Cloud { .. } => {}
            }
            state.borrow_mut().previous_read = false;
            let (words, source, state, redraw) =
                ((*w).clone(), source.clone(), state.clone(), redraw.clone());
            gtk::glib::spawn_future_local(async move {
                let what = words.line("usage.credits").unwrap_or_default();
                let read = gtk::gio::spawn_blocking(move || {
                    cloud_read(&words, &source, &credits_path(true), &what, Credits::read)
                })
                .await
                .unwrap_or(Ok(None));
                {
                    let mut s = state.borrow_mut();
                    match read {
                        Ok(c) => {
                            s.previous = c;
                            s.previous_error = None;
                        }
                        Err(e) => s.previous_error = Some(e),
                    }
                    s.previous_read = true;
                }
                redraw();
            });
        })
    };
    // Each taf's runs as last read, by taf and period (`tafCredits`), kept while the screen is.
    let kept_runs: KeptRuns = Rc::new(RefCell::new(std::collections::BTreeMap::new()));
    let open_runs: Rc<dyn Fn(String, bool)> = {
        let (w, source, names, screens, kept_runs) = (
            w.clone(),
            source.clone(),
            names.clone(),
            screens.clone(),
            kept_runs.clone(),
        );
        Rc::new(move |taf: String, previous: bool| {
            let back_to = screens.clone();
            let runs = runs_page(
                w.clone(),
                source.clone(),
                &names,
                kept_runs.clone(),
                taf,
                previous,
                Rc::new(move || {
                    back_to.set_visible_child_name("usage");
                }),
            );
            if let Some(old) = screens.child_by_name("runs") {
                screens.remove(&old);
            }
            screens.add_named(&runs, Some("runs"));
            screens.set_visible_child_name("runs");
        })
    };
    // Opened from a taf's Usage row: on its runs at once.
    if let Some(taf) = RUNS_OF.with(|r| r.borrow_mut().take()) {
        let open = open_runs.clone();
        gtk::glib::idle_add_local_once(move || open(taf, false));
    }
    // `refreshUsage`: the balance, the credits and KIFF's usage, read as the session.
    let reload: Rc<dyn Fn()> = {
        let (w, source, state, redraw) = (w.clone(), source.clone(), state.clone(), redraw.clone());
        Rc::new(move || {
            if !matches!(source, UsageSource::Cloud { .. }) {
                return;
            }
            state.borrow_mut().refreshing = true;
            let (words, source, state, redraw) =
                ((*w).clone(), source.clone(), state.clone(), redraw.clone());
            gtk::glib::spawn_future_local(async move {
                let read = gtk::gio::spawn_blocking(move || {
                    let what = words.line("usage.the_balance").unwrap_or_default();
                    let b = cloud_read(&words, &source, BALANCE_PATH, &what, Balance::read);
                    let what = words.line("usage.credits").unwrap_or_default();
                    let c = cloud_read(&words, &source, &credits_path(false), &what, Credits::read);
                    // KIFF's read, alongside: a failure says so once, under the credits.
                    let u = match &source {
                        UsageSource::Cloud {
                            token, languages, ..
                        } => match crate::kiff::usage(token, languages) {
                            Ok(a) if (200..300).contains(&a.status) => KiffUsage::read(&a.body)
                                .ok_or_else(|| {
                                    tafs_core::signin::plain_words(&words, 200).unwrap_or_default()
                                }),
                            Ok(a) => Err(tafs_core::signin::refusal(&a, Some(&words))
                                .words(&words)
                                .unwrap_or_default()),
                            Err(e) => Err(e.words(&words).unwrap_or_default()),
                        }
                        .map_err(|why| {
                            words
                                .get("billing.plan_could_not_read_kiff", &[("why", &why)])
                                .unwrap_or(why)
                        }),
                        _ => Ok(KiffUsage::default()),
                    };
                    // What kiff.dev sells, from KIFF with the same session: a read that fails
                    // in any way offers nothing on the web, and says nothing of it.
                    let offering = match &source {
                        UsageSource::Cloud {
                            token, languages, ..
                        } => crate::kiff::offering(token, languages)
                            .ok()
                            .and_then(|a| tafs_core::offering::Offering::from_kiff(&a)),
                        _ => None,
                    };
                    (b, c, u, offering)
                })
                .await;
                {
                    let mut s = state.borrow_mut();
                    if let Ok((b, c, u, offering)) = read {
                        s.offering = offering;
                        // A read that works says nothing of the last one's failure.
                        match u {
                            Ok(u) => {
                                s.usage = Some(u);
                                s.usage_error = None;
                            }
                            Err(e) => s.usage_error = Some(e),
                        }
                        match b {
                            Ok(b) => {
                                s.balance = b;
                                s.balance_error = None;
                            }
                            Err(e) => s.balance_error = Some(e),
                        }
                        match c {
                            Ok(c) => {
                                s.credits = c;
                                s.credits_error = None;
                            }
                            Err(e) => s.credits_error = Some(e),
                        }
                    }
                    s.read = true;
                    s.refreshing = false;
                }
                redraw();
            });
        })
    };
    // Pull to refresh (`.refreshable { await model.refreshUsage() }`): the balance, the credits
    // and KIFF's usage read again, and the period before too once it was asked for. What was read
    // stays in sight meanwhile; not while a read is on its way.
    let refresh: Rc<dyn Fn()> = {
        let (state, reload, read_previous) = (state.clone(), reload.clone(), read_previous.clone());
        Rc::new(move || {
            let again_previous = {
                let s = state.borrow();
                if s.refreshing || !s.read {
                    return;
                }
                s.previous.is_some() || s.previous_error.is_some()
            };
            reload();
            if again_previous {
                read_previous();
            }
        })
    };
    crate::widgets::refreshable(&scroller, &outer, refresh.clone());
    // Back from kiff.dev's upgrade page: the offering and the plan read again, so the plan just
    // bought shows as the current one; on Choose a plan or Plan & usage, not a taf's runs.
    {
        let (weak, refresh) = (screens.downgrade(), refresh.clone());
        crate::widgets::on_front(
            &screens,
            Rc::new(move || {
                let showing = weak.upgrade().and_then(|s| s.visible_child_name());
                if matches!(showing.as_deref(), Some("plans" | "usage")) {
                    refresh();
                }
            }),
        );
    }
    let ctx = Ctx {
        w: w.clone(),
        state: state.clone(),
        redraw: redraw.clone(),
        source: source.clone(),
        reload: reload.clone(),
        open_plans: {
            let screens = screens.clone();
            Rc::new(move || screens.set_visible_child_name("plans"))
        },
        page: screens.downgrade(),
    };
    // Get tafs ready's Choose: on Choose a plan at once, for whoever manages billing; anyone else
    // stays on Plan & usage, with Ask an admin.
    if PLANS_FIRST.with(|p| p.replace(false)) && ctx.buys() {
        let open = ctx.open_plans.clone();
        gtk::glib::idle_add_local_once(move || open());
    }
    *draw.borrow_mut() = Some(Rc::new({
        let plans_column = plans_column.clone();
        let (w, column, state, read_previous, redraw, source, ctx) = (
            w.clone(),
            column.clone(),
            state.clone(),
            read_previous.clone(),
            redraw.clone(),
            source.clone(),
            ctx.clone(),
        );
        move || {
            while let Some(c) = column.first_child() {
                column.remove(&c);
            }
            let s = state.borrow();
            plans_page(&ctx, &plans_column, &s);
            if !s.read {
                // Loading draws the screen at its full width, never a narrow strip.
                let p = panel(false);
                let spinner = gtk::Spinner::new();
                spinner.start();
                spinner.set_halign(gtk::Align::Start);
                p.append(&spinner);
                column.append(&p);
                return;
            }
            balance_panel(&ctx, &column, &s, kiff_billing(&source).is_some());
            // `planMessage`: why asking or withdrawing didn't go; or this computer's words.
            if let Some(message) = &s.plan_message {
                let p = panel(false);
                p.append(&text(message, 14, 400, &["tafs-soft"]));
                column.append(&p);
            }
            if let Some(n) = &s.plan_refused {
                let p = panel(false);
                p.append(&crate::approval::not_ready(n));
                column.append(&p);
            }
            if let (Some(manages_billing), Some(u)) = (kiff_billing(&source), &s.usage) {
                billing_panel(&w, &column, u);
                ask_panel(&ctx, &column, u, manages_billing, &s);
                requests_panel(&ctx, &column, u, manages_billing, &s);
            }
            if ctx.buys() {
                plans_entry(&ctx, &column, &s);
            }
            // Left out where tafs cloud says so: no plan and no run lately.
            let shows_credits = s.balance.as_ref().is_none_or(|b| b.balance.credits_panel);
            if shows_credits {
                let kiff = kiff_billing(&source).is_some();
                credits_panel(
                    &w,
                    &column,
                    &s,
                    kiff,
                    &state,
                    &read_previous,
                    &redraw,
                    &open_runs,
                );
            }
            // KIFF's read failed: buying and requests wait on it, said once.
            if let (Some(_), None, Some(why)) = (kiff_billing(&source), &s.usage, &s.usage_error) {
                let p = panel(false);
                p.append(&text(why, 14, 400, &["tafs-no"]));
                column.append(&p);
            }
        }
    }));
    // Read on this screen (`.task { await model.refreshUsage() }`).
    match &source {
        UsageSource::Sample => {
            let mut s = state.borrow_mut();
            s.balance = sample_balance(&w).ok();
            s.credits = sample_credits(&w, false).ok();
            s.read = true;
        }
        UsageSource::None => state.borrow_mut().read = true,
        UsageSource::File(path) => {
            let v: serde_json::Value = std::fs::read(path)
                .ok()
                .and_then(|b| serde_json::from_slice(&b).ok())
                .unwrap_or_default();
            let part = |k: &str| serde_json::to_vec(&v[k]).unwrap_or_default();
            let mut s = state.borrow_mut();
            s.balance = Balance::read(&part("balance"));
            s.credits = Credits::read(&part("credits"));
            s.usage = KiffUsage::read(&part("usage"));
            s.offering = tafs_core::offering::Offering::read(&v["offering"]);
            s.read = true;
        }
        UsageSource::Cloud { .. } => {}
    }
    reload();
    open_sheet(&ctx, &column);
    redraw();
    crate::widgets::ground(&screens);
    screens.upcast()
}

/// `BalancePanel`: the words, a bar at `meter_pct`, the detail and the warning; else why it
/// couldn't be read. Signed in with KIFF, tafs cloud's Raise offer under it: raising is signed,
/// so its tap says this computer can't approve, under it where the iPad says why it wasn't
/// raised, and sends nothing. Where the iPad sells credits and Solo, where to buy them.
fn balance_panel(ctx: &Ctx, column: &gtk::Box, s: &State, kiff: bool) {
    let Some(b) = &s.balance else {
        if let Some(why) = &s.balance_error {
            let p = panel(false);
            p.append(&text(why, 14, 400, &["tafs-no"]));
            column.append(&p);
        }
        return;
    };
    let line = &b.balance;
    let p = panel(false);
    p.set_spacing(10);
    if line.waiting() {
        p.add_css_class("edge-no");
    } else if line.state == "warning" {
        p.add_css_class("edge-amber");
    }
    // A refresh that failed keeps what was read and says why.
    if let Some(why) = &s.balance_error {
        p.append(&text(why, 13, 400, &["tafs-no"]));
    }
    p.append(&text(&line.words, 17, 600, &["tafs-ink"]));
    if let Some(pct) = line.meter_pct {
        p.append(&meter(pct as f64 / 100.0, tone(&line.state)));
    }
    if let Some(detail) = &line.detail {
        p.append(&text(detail, 14, 400, &["tafs-soft"]));
    }
    if let Some(warning) = &line.warning {
        p.append(&text(
            warning,
            14,
            600,
            &[tone_class(tone(&line.state), "tafs-ink")],
        ));
    }
    column.append(&p);
    if let (true, Some(raise)) = (kiff, &line.raise) {
        // `ApprovalGate`, as the iPad's: with this computer's security key, Raise; without one,
        // why this computer can't approve, in its place (`raise_or_gate`).
        let b = crate::widgets::primary(&raise.words);
        b.set_widget_name("raise-limit");
        let (ctx2, offer) = (ctx.clone(), raise.clone());
        b.connect_clicked(move |b| ctx2.raise(&offer, b.upcast_ref(), |s, n| s.raise_refused = n));
        column.append(&raise_or_gate(ctx, &b, raise));
        if let Some(n) = &s.raise_refused {
            column.append(&crate::approval::not_ready(n));
        }
    }
    // Where the iPad sells credits and Solo: on a computer, where to buy them (ruling A).
    if kiff {
        if let Ok(Some(b)) = tafs_core::usage::buying(&ctx.w, line.buy.as_ref()) {
            column.append(&buying_panel(&b));
        }
    }
}

/// Where to buy, on a computer: Solo and credits in the tafs app on the phone, and Company on
/// kiff.dev, opened in the browser. Nothing is bought here.
fn buying_panel(b: &tafs_core::usage::Buying) -> gtk::Box {
    let p = panel(false);
    p.set_spacing(10);
    p.set_widget_name("usage.buying");
    p.append(&text(&b.on_phone, 15, 400, &["tafs-ink"]));
    let team = outline(&b.team);
    team.set_widget_name("usage.team-on-web");
    team.set_halign(gtk::Align::Start);
    team.set_tooltip_text(Some(tafs_core::usage::TEAM_CHECKOUT));
    team.connect_clicked(|b| {
        let window = b.root().and_then(|r| r.downcast::<gtk::Window>().ok());
        gtk::UriLauncher::new(tafs_core::usage::TEAM_CHECKOUT).launch(
            window.as_ref(),
            gtk::gio::Cancellable::NONE,
            |_| {},
        );
    });
    p.append(&team);
    p
}

/// The colour of tafs cloud's tone (`UsageView.color`), with its calm colour.
fn tone_class(t: Tone, calm: &'static str) -> &'static str {
    match t {
        Tone::No => "tafs-no",
        Tone::Amber => "tafs-amber-text",
        Tone::Calm => calm,
    }
}

/// `Meter`: a capsule 5 high, the ink at 10% under the part used, in the tone's colour (the
/// calm one green).
pub(crate) fn meter(fraction: f64, t: Tone) -> gtk::Widget {
    let bar = gtk::DrawingArea::new();
    bar.set_content_height(5);
    bar.set_hexpand(true);
    bar.add_css_class("tafs-meter");
    bar.add_css_class(match t {
        Tone::No => "no",
        Tone::Amber => "amber",
        Tone::Calm => "ok",
    });
    let fraction = fraction.clamp(0.0, 1.0);
    bar.set_draw_func(move |area, cr, width, height| {
        let (wd, h) = (width as f64, height as f64);
        let capsule = |cr: &gtk::cairo::Context, len: f64| {
            let r = h / 2.0;
            if len <= 0.0 {
                return;
            }
            let r = r.min(len / 2.0);
            cr.new_sub_path();
            cr.arc(
                len - r,
                r,
                r,
                -std::f64::consts::FRAC_PI_2,
                std::f64::consts::FRAC_PI_2,
            );
            cr.arc(
                r,
                h - r,
                r,
                std::f64::consts::FRAC_PI_2,
                3.0 * std::f64::consts::FRAC_PI_2,
            );
            cr.close_path();
        };
        let ink = area.color();
        // The track: the ink colour of the page at 10%, from the parent's colour.
        let track = area.parent().map(|p| p.color()).unwrap_or(ink);
        cr.set_source_rgba(
            track.red() as f64,
            track.green() as f64,
            track.blue() as f64,
            0.1,
        );
        capsule(cr, wd);
        let _ = cr.fill();
        cr.set_source_rgba(ink.red() as f64, ink.green() as f64, ink.blue() as f64, 1.0);
        capsule(cr, wd * fraction);
        let _ = cr.fill();
    });
    bar.upcast()
}

/// `CreditsPanel`: this period or the one before; the period's words, each taf that used credits
/// (opening its runs, at KIFF), Coach past its fair use, what wasn't counted, then the note.
#[allow(clippy::too_many_arguments)]
fn credits_panel(
    w: &WordBook,
    column: &gtk::Box,
    s: &State,
    kiff: bool,
    state: &Rc<RefCell<State>>,
    read_previous: &Rc<dyn Fn()>,
    redraw: &Redraw,
    open_runs: &Rc<dyn Fn(String, bool)>,
) {
    let l = |k: &str| w.line(k).unwrap_or_default();
    let previous = s.showing_previous;
    let shown = if previous { &s.previous } else { &s.credits };
    let error = if previous {
        &s.previous_error
    } else {
        &s.credits_error
    };
    // The picker: Last period, then This period, as the iPad's.
    let picker = || {
        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        tabs.add_css_class("tafs-segmented");
        tabs.set_homogeneous(true);
        let last = gtk::ToggleButton::with_label(&l("usage.last_period"));
        let this = gtk::ToggleButton::with_label(&l("usage.this_period"));
        this.set_group(Some(&last));
        for b in [&last, &this] {
            b.add_css_class("segment");
            tabs.append(b);
        }
        last.set_active(previous);
        this.set_active(!previous);
        let (state, read_previous, redraw) = (state.clone(), read_previous.clone(), redraw.clone());
        last.connect_toggled(move |b| {
            let wants = b.is_active();
            let first = {
                let mut s = state.borrow_mut();
                if s.showing_previous == wants {
                    return;
                }
                s.showing_previous = wants;
                wants && s.previous.is_none()
            };
            if first {
                read_previous();
            }
            // After the toggle has settled, never inside its own signal.
            let redraw = redraw.clone();
            gtk::glib::idle_add_local_once(move || redraw());
        });
        tabs
    };
    let eyebrow_line = || eyebrow(&l("usage.credits"), false);
    let Some(c) = shown else {
        if previous {
            let p = panel(false);
            p.append(&eyebrow_line());
            p.append(&picker());
            if let Some(why) = error {
                p.append(&text(why, 14, 400, &["tafs-no"]));
            } else if s.previous_read {
                p.append(&text(
                    &l("usage.last_period_credits_could_not"),
                    14,
                    400,
                    &["tafs-soft"],
                ));
            } else {
                let spinner = gtk::Spinner::new();
                spinner.start();
                spinner.set_halign(gtk::Align::Start);
                p.append(&spinner);
            }
            column.append(&p);
        } else if let Some(why) = error {
            // This period couldn't be read: tafs cloud's words.
            let p = panel(false);
            p.append(&eyebrow_line());
            p.append(&text(why, 14, 400, &["tafs-no"]));
            column.append(&p);
        }
        return;
    };
    let p = panel(false);
    p.append(&eyebrow_line());
    p.append(&picker());
    // A refresh that failed keeps what was read and says why.
    if let Some(why) = error {
        p.append(&text(why, 13, 400, &["tafs-no"]));
    }
    p.append(&text(&c.words, 17, 600, &["tafs-ink"]));
    column.append(&p);
    for t in &c.tafs {
        // A taf's row opens its runs at KIFF; the row for tafs removed since, and the sample's, don't.
        match (&t.taf, kiff) {
            (Some(id), true) => {
                let row = gtk::Button::new();
                row.add_css_class("tafs-panel-link");
                let h = gtk::Box::new(gtk::Orientation::Horizontal, 12);
                let words = text(&t.words, 15, 400, &["tafs-ink"]);
                words.set_hexpand(true);
                h.append(&words);
                let chevron = symbol("go-next-symbolic", 13);
                chevron.add_css_class("tafs-dim");
                h.append(&chevron);
                row.set_child(Some(&h));
                let (open_runs, id) = (open_runs.clone(), id.clone());
                row.connect_clicked(move |_| open_runs(id.clone(), previous));
                column.append(&row);
            }
            _ => {
                let p = panel(false);
                p.append(&text(&t.words, 15, 400, &["tafs-ink"]));
                column.append(&p);
            }
        }
    }
    // Coach past its fair use: its own row, which doesn't open.
    if let Some(coach) = &c.coach {
        let p = panel(false);
        p.append(&text(&coach.words, 15, 400, &["tafs-ink"]));
        column.append(&p);
    }
    if let Some(not) = c.shows_not_counted() {
        let p = panel(false);
        p.set_spacing(12);
        if !not.words.is_empty() {
            p.append(&text(&not.words, 15, 600, &["tafs-ink"]));
        }
        for line in &not.lines {
            p.append(&text(&line.words, 14, 400, &["tafs-soft"]));
        }
        column.append(&p);
    }
    // The note comes last, as the contract has it.
    if let Some(note) = &c.note {
        let n = text(note, 13, 400, &["tafs-soft"]);
        n.set_margin_start(4);
        n.set_margin_end(4);
        column.append(&n);
    }
}

/// Each taf's credits and runs as last read, by its tafs cloud id and whether it's the period
/// before (`AppModel.tafCredits`, `CreditsKey`).
type KeptRuns = Rc<RefCell<std::collections::BTreeMap<(String, bool), TafCredits>>>;

/// `TafCreditsView`: one taf's credits in a period, then its runs, newest first, More runs while
/// there are more. Its title is the taf's name, else Credits; Back returns to Plan & usage.
/// Opened again, it reads them again; until that read is over, a spinner, then what the last read
/// gave where this one failed, with why under its runs (`tafCreditsError`).
fn runs_page(
    w: Rc<WordBook>,
    source: UsageSource,
    names: &Names,
    kept_runs: KeptRuns,
    taf: String,
    previous: bool,
    back: Rc<dyn Fn()>,
) -> gtk::Widget {
    let l = |k: &str| w.line(k).unwrap_or_default();
    let outer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    outer.set_margin_top(12);
    let head = gtk::CenterBox::new();
    let back_button = gtk::Button::new();
    // Round, its words for the screen reader and the pointer, as the iPad's Back.
    back_button.add_css_class("tafs-round-back");
    back_button.set_child(Some(&symbol("go-previous-symbolic", 20)));
    back_button.set_tooltip_text(Some(&l("usage.title")));
    back_button.update_property(&[gtk::accessible::Property::Label(&l("usage.title"))]);
    back_button.connect_clicked(move |_| back());
    back_button.set_margin_start(8);
    head.set_start_widget(Some(&back_button));
    let name = names
        .iter()
        .find(|(id, _, _)| *id == taf)
        .map(|(_, n, _)| n.clone())
        .unwrap_or_else(|| l("usage.credits"));
    // A run's own page (`KnobRequestDetail`), read where its credits were: as the session.
    let opening = match &source {
        UsageSource::Cloud {
            token,
            languages,
            may_use_coach,
            ..
        } => {
            let manages = names.iter().any(|(id, _, m)| *id == taf && *m);
            Some(crate::runs_panel::Opening {
                w: w.clone(),
                id: taf.clone(),
                source: crate::runs_panel::RunsSource::Cloud {
                    token: token.clone(),
                    languages: languages.clone(),
                },
                manages,
                // Ask Coach on a run's page opened from here, as on a taf's page and its dial:
                // for someone who may use Coach and manages the taf (`offersAskCoach`); it opens
                // Coach as it was (`openCoach`).
                coach: tafs_core::runs::offers_ask_coach(false, *may_use_coach, manages)
                    .then(|| Rc::new(crate::coach_start::as_it_was) as Rc<dyn Fn()>),
            })
        }
        _ => None,
    };
    head.set_center_widget(Some(&one_line(&name, 17, 600, &["tafs-ink"])));
    outer.append(&head);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 16);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(12);
    column.set_margin_bottom(12);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&crate::widgets::page_column(
        &column,
        crate::widgets::PageColumn::Reading,
    )));
    outer.append(&scroller);

    #[derive(Default)]
    struct Runs {
        read: bool,
        mine: Option<TafCredits>,
        error: Option<String>,
        loading: bool,
    }
    let state = Rc::new(RefCell::new(Runs {
        mine: kept_runs.borrow().get(&(taf.clone(), previous)).cloned(),
        ..Runs::default()
    }));
    let draw: Rc<RefCell<Option<Redraw>>> = Rc::new(RefCell::new(None));
    let redraw: Redraw = {
        let draw = draw.clone();
        Rc::new(move || {
            let f = draw.borrow().clone();
            if let Some(f) = f {
                f();
            }
        })
    };
    // Reads its credits and newest runs; with `more`, the next page after the runs read.
    let load: Rc<dyn Fn(bool)> = {
        let (w, source, state, redraw, taf, kept_runs) = (
            w.clone(),
            source.clone(),
            state.clone(),
            redraw.clone(),
            taf.clone(),
            kept_runs.clone(),
        );
        Rc::new(move |more: bool| {
            let after = {
                let mut s = state.borrow_mut();
                if s.loading {
                    return;
                }
                let after = if more {
                    match s.mine.as_ref().and_then(|m| m.next.clone()) {
                        Some(a) => Some(a),
                        None => return,
                    }
                } else {
                    None
                };
                s.loading = true;
                after
            };
            let path = taf_credits_path(&taf, previous, after.as_deref());
            let (words, source, state, redraw) =
                ((*w).clone(), source.clone(), state.clone(), redraw.clone());
            let (kept_runs, key) = (kept_runs.clone(), (taf.clone(), previous));
            gtk::glib::spawn_future_local(async move {
                let what = words
                    .line(if more {
                        "usage.more_runs"
                    } else {
                        "work.its_runs"
                    })
                    .unwrap_or_default();
                let read = gtk::gio::spawn_blocking(move || {
                    cloud_read(&words, &source, &path, &what, TafCredits::read)
                })
                .await
                .unwrap_or(Ok(None));
                {
                    let mut s = state.borrow_mut();
                    s.loading = false;
                    s.read = true;
                    match read {
                        Ok(Some(page)) => {
                            s.error = None;
                            match (&mut s.mine, more) {
                                (Some(known), true) => known.add(page),
                                _ => s.mine = Some(page),
                            }
                            if let Some(mine) = &s.mine {
                                kept_runs.borrow_mut().insert(key, mine.clone());
                            }
                        }
                        // A tafs cloud without the read.
                        Ok(None) => s.error = None,
                        Err(e) => s.error = Some(e),
                    }
                }
                redraw();
            });
        })
    };
    *draw.borrow_mut() = Some(Rc::new({
        let (w, column, state, load) = (w.clone(), column.clone(), state.clone(), load.clone());
        move || {
            while let Some(c) = column.first_child() {
                column.remove(&c);
            }
            let s = state.borrow();
            let l = |k: &str| w.line(k).unwrap_or_default();
            if !s.read {
                let p = panel(false);
                let spinner = gtk::Spinner::new();
                spinner.start();
                spinner.set_halign(gtk::Align::Start);
                p.append(&spinner);
                column.append(&p);
                return;
            }
            let Some(mine) = &s.mine else {
                let p = panel(false);
                p.append(&text(
                    &s.error
                        .clone()
                        .unwrap_or_else(|| l("usage.runs_could_not_read_pull")),
                    14,
                    400,
                    &["tafs-soft"],
                ));
                // A pull reads again (its words say so), and Try again for a mouse.
                let again = outline(&l("common.try_again"));
                let load = load.clone();
                again.connect_clicked(move |_| load(false));
                p.append(&again);
                column.append(&p);
                return;
            };
            let p = panel(false);
            p.append(&text(&mine.words, 17, 600, &["tafs-ink"]));
            column.append(&p);
            if !mine.items.is_empty() {
                let p = panel(false);
                for run in &mine.items {
                    // `CreditsRunRow`: tafs cloud's words, semibold when counted, and when it
                    // ended, in the account's time zone. While tafs cloud says it `opens`, it
                    // opens the run's own page, with a chevron.
                    let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
                    row.append(&text(
                        &run.words,
                        14,
                        if run.counted { 600 } else { 400 },
                        &[if run.counted { "tafs-ink" } else { "tafs-soft" }],
                    ));
                    row.append(&one_line(
                        &tafs_core::account_time::short_time(w.language(), &run.at),
                        13,
                        400,
                        &["tafs-dim"],
                    ));
                    match (&opening, run.opens) {
                        (Some(opening), true) => {
                            row.set_hexpand(true);
                            let h = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                            h.append(&row);
                            let chevron = symbol("go-next-symbolic", 13);
                            chevron.add_css_class("tafs-dim");
                            chevron.set_valign(gtk::Align::Center);
                            h.append(&chevron);
                            let b = gtk::Button::new();
                            b.add_css_class("flat");
                            b.add_css_class("tafs-run-row");
                            b.set_child(Some(&h));
                            b.update_property(&[gtk::accessible::Property::Label(&run.words)]);
                            let (opening, id) = (opening.clone(), run.run.clone());
                            b.connect_clicked(move |b| {
                                crate::runs_panel::request_sheet(opening.clone(), id.clone(), b)
                            });
                            p.append(&b);
                        }
                        _ => p.append(&row),
                    }
                }
                if mine.next.is_some() {
                    let more = outline(&l("usage.more_runs"));
                    let load = load.clone();
                    more.connect_clicked(move |_| load(true));
                    p.append(&more);
                }
                if let Some(why) = &s.error {
                    p.append(&text(why, 13, 400, &["tafs-no"]));
                }
                column.append(&p);
            }
        }
    }));
    // Pull to refresh (`.refreshable`): its credits and newest runs read again, what was read in
    // sight meanwhile. Not while a read is on its way.
    {
        let load = load.clone();
        crate::widgets::refreshable(&scroller, &outer, Rc::new(move || load(false)));
    }
    redraw();
    load(false);
    crate::widgets::ground(&outer);
    outer.upcast()
}

/// `billingPanel`: who bills the plan, in one line; after a move from Solo in the App Store to
/// Company, the line that Solo still renews with Apple. Manage and Cancel Solo open Apple's
/// own subscriptions page, which only an Apple device has: Linux shows their lines alone.
fn billing_panel(w: &WordBook, column: &gtk::Box, u: &KiffUsage) {
    let Some(line) = billing_line(w, u).ok().flatten() else {
        return;
    };
    let p = panel(false);
    p.set_spacing(10);
    p.append(&text(&line, 15, 400, &["tafs-ink"]));
    if let Some(renews) = solo_still_renews(w, u).ok().flatten() {
        p.append(&text(&renews, 14, 400, &["tafs-soft"]));
    }
    column.append(&p);
}

/// Choose a plan, from Plan & usage, signed in with KIFF as someone who manages billing, once
/// KIFF's offering is read (Change plan when KIFF marks the account's plan): it opens the list.
/// Nothing when the offering couldn't be read.
fn plans_entry(ctx: &Ctx, column: &gtk::Box, s: &State) {
    if s.offering.is_none() {
        return;
    }
    // Change plan when KIFF marks the account's plan, else Choose a plan: one row either way.
    let current = s
        .offering
        .as_ref()
        .is_some_and(|o| o.plans().any(|p| p.current));
    let key = if current {
        "usage.change_plan"
    } else {
        "usage.choose_plan"
    };
    let Ok(label) = ctx.w.line(key) else {
        return;
    };
    let b = outline(&label);
    b.set_widget_name("usage.choose-plan");
    b.set_halign(gtk::Align::Start);
    let open = ctx.open_plans.clone();
    b.connect_clicked(move |_| open());
    let p = panel(false);
    p.append(&b);
    column.append(&p);
}

/// Choose a plan (Change plan when KIFF marks the account's plan), the owner's single list, from
/// KIFF's offering (`tafs-core/src/offering.rs` › `view`): one column of full-width cards, each
/// with one filled Get {plan} on kiff.dev where the offering draws one (`Offering::draw`), for
/// whoever manages billing, or in its place why not; once under the cards, KIFF's renewal line,
/// then Terms and Privacy; then the packs. The figures are all KIFF's. With nothing on sale,
/// KIFF's line alone; with no offering, nothing.
fn plans_page(ctx: &Ctx, column: &gtk::Box, s: &State) {
    while let Some(c) = column.first_child() {
        column.remove(&c);
    }
    if !s.read {
        let spinner = gtk::Spinner::new();
        spinner.start();
        spinner.set_halign(gtk::Align::Start);
        column.append(&spinner);
        return;
    }
    let Some(view) = s
        .offering
        .as_ref()
        .and_then(|o| tafs_core::offering::view(&ctx.w, o).ok())
    else {
        return;
    };
    let title = text(&view.title, 24, 700, &["tafs-ink"]);
    title.set_widget_name("plans.title");
    title.set_accessible_role(gtk::AccessibleRole::Heading);
    column.append(&title);
    if let Some(message) = &s.plan_message {
        column.append(&text(message, 14, 400, &["tafs-soft"]));
    }
    if let Some(none) = &view.none {
        let p = panel(false);
        p.append(&text(none, 14, 400, &["tafs-soft"]));
        column.append(&p);
        return;
    }
    for card in &view.plans {
        column.append(&plan_card(ctx, card, s.buying));
    }
    if !view.plans.is_empty() {
        if let Some(renews) = &view.renews {
            column.append(&text(renews, 13, 400, &["tafs-dim"]));
        }
        column.append(&legal_links(&ctx.w));
    }
    if !view.packs.is_empty() {
        let head = gtk::Box::new(gtk::Orientation::Vertical, 4);
        if let Some(title) = &view.packs_title {
            head.append(&text(title, 17, 700, &["tafs-ink"]));
        }
        if let Some(sub) = &view.packs_sub {
            head.append(&text(sub, 13, 400, &["tafs-dim"]));
        }
        column.append(&head);
        let p = panel(false);
        p.set_widget_name("plans.packs");
        for pack in &view.packs {
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
            words.set_hexpand(true);
            words.append(&text(&pack.name, 14, 600, &["tafs-ink"]));
            if let Some(price) = &pack.price {
                words.append(&text(price, 13, 400, &["tafs-dim"]));
            }
            line.append(&words);
            if let Some((label, upgrade)) = offered(pack.buy.as_ref(), &ctx.source) {
                let b = outline(label);
                b.set_hexpand(false);
                b.set_valign(gtk::Align::Center);
                // "Get 500 credits on kiff.dev" names the pack itself, so it's said as it reads.
                b.set_widget_name(&format!("plans.buy.{}", pack.id));
                b.set_sensitive(!s.buying);
                let (ctx, upgrade) = (ctx.clone(), upgrade.clone());
                b.connect_clicked(move |b| web_upgrade(&ctx, &upgrade, b.upcast_ref()));
                line.append(&b);
            }
            p.append(&line);
        }
        column.append(&p);
    }
}

/// Terms and Privacy, once under the cards, in the reader's language.
fn legal_links(w: &WordBook) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 16);
    row.set_widget_name("plans.legal");
    for (key, url, id) in [
        (
            "settings.terms",
            tafs_core::account::terms_url(w.language()),
            "plans.terms",
        ),
        (
            "settings.privacy_policy",
            tafs_core::account::privacy_url(w.language()),
            "plans.privacy",
        ),
    ] {
        let link = gtk::LinkButton::with_label(&url, &w.line(key).unwrap_or_default());
        link.set_widget_name(id);
        link.set_halign(gtk::Align::Start);
        row.append(&link);
    }
    row
}

/// One plan's card, full width: its name and who it's for; the price on one line and KIFF's line
/// after it; one filled Get {plan} on kiff.dev, the same on every card that has one, or in its
/// place why not ("Current plan", KIFF's line, or the app's); then what it adds to the plan
/// before ("Everything in Solo, plus:"), or all it includes.
fn plan_card(ctx: &Ctx, card: &tafs_core::offering::PlanCard, buying: bool) -> gtk::Box {
    use tafs_core::offering::NoBuy;
    let p = panel(false);
    p.set_widget_name(&format!("plans.card.{}", card.id));
    p.set_hexpand(true);
    p.append(&text(&card.name, 20, 700, &["tafs-ink"]));
    if let Some(who) = &card.who {
        p.append(&text(who, 14, 400, &["tafs-dim"]));
    }
    if let Some(price) = &card.price {
        let line = gtk::Box::new(gtk::Orientation::Vertical, 0);
        // The price on one line, never broken.
        line.append(&one_line(price, 28, 700, &["tafs-ink"]));
        if let Some(note) = &card.price_note {
            line.append(&text(note, 13, 400, &["tafs-dim"]));
        }
        p.append(&line);
    }
    if let Some((label, upgrade)) = offered(card.buy.as_ref(), &ctx.source) {
        let b = primary(label);
        b.set_hexpand(true);
        b.set_halign(gtk::Align::Fill);
        b.set_widget_name(&format!("plans.buy.{}", card.id));
        // Said with what it chooses and its price: "Get Solo Plus on kiff.dev, Choose Solo Plus ·
        // €49 a month"; without a price, the label alone, which names the plan.
        if let Some(choose) = &card.choose {
            b.update_property(&[gtk::accessible::Property::Label(&format!(
                "{label}, {choose}"
            ))]);
        }
        b.set_sensitive(!buying);
        let (ctx, upgrade) = (ctx.clone(), upgrade.clone());
        b.connect_clicked(move |b| web_upgrade(&ctx, &upgrade, b.upcast_ref()));
        p.append(&b);
    } else if let Some(why) = &card.why {
        // Why there's no Buy, in its place: never a disabled button, never a blank card.
        let current = card.why_not == Some(NoBuy::Current);
        let line = if current {
            text(why, 15, 600, &["tafs-ink"])
        } else {
            text(why, 14, 400, &["tafs-soft"])
        };
        line.set_widget_name(&format!("plans.no-buy.{}", card.id));
        p.append(&line);
    }
    if let Some(heading) = &card.everything_in {
        p.append(&text(heading, 14, 600, &["tafs-ink"]));
    }
    for line in &card.lines {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        let tick = symbol(crate::widgets::icon_for("checkmark"), 12);
        tick.set_valign(gtk::Align::Start);
        row.append(&tick);
        row.append(&text(line, 14, 400, &["tafs-ink"]));
        p.append(&row);
    }
    p
}

/// Buy: asks KIFF for a one-time link to kiff.dev's upgrade page for a plan or a pack, as the
/// session (`POST /v1/me/upgrade-link`), and opens it in the browser only when it is that page;
/// where KIFF has no such link yet, or can't be reached, the plain page, which asks the person
/// to sign in. The page starts Checkout itself. When nothing opens, why, in the plan's message:
/// KIFF's words, else the app's line. A press while one is on its way asks nothing more, on this
/// page or Plan & usage drawn again; an answer that comes after a sign-out, another account, or
/// the page left opens nothing; a screenshot's account sends nothing.
fn web_upgrade(ctx: &Ctx, upgrade: &tafs_core::usage::Upgrade, from: &gtk::Widget) {
    use tafs_core::usage::{upgrade_answer, upgrade_line};
    let (
        Some(call),
        UsageSource::Cloud {
            token, languages, ..
        },
    ) = (upgrade.call(), ctx.source.clone())
    else {
        return;
    };
    let session = SESSION.with(|g| g.get());
    if BUYING.with(|c| c.get()) == Some(session) || ctx.state.borrow().buying {
        return;
    }
    BUYING.with(|c| c.set(Some(session)));
    {
        let mut s = ctx.state.borrow_mut();
        s.buying = true;
        s.plan_message = None;
    }
    // Drawn now with the buttons insensitive, and again once the answer is in.
    let redraw = ctx.redraw.clone();
    gtk::glib::idle_add_local_once(move || redraw());
    let window = from.root().and_then(|r| r.downcast::<gtk::Window>().ok());
    let page = ctx.page.clone();
    let (words, ctx, upgrade) = ((*ctx.w).clone(), ctx.clone(), upgrade.clone());
    gtk::glib::spawn_future_local(async move {
        let language = words.language().to_string();
        let opened = gtk::gio::spawn_blocking(move || {
            upgrade_answer(
                crate::kiff::kiff_send(&token, &languages, &call),
                &upgrade,
                &language,
            )
        })
        .await
        .unwrap_or(Err(tafs_core::usage::UpgradeError::Failed(
            tafs_core::signin::KiffError::Unreadable,
        )));
        // Only for the session that pressed, on the page still showing: a sign-out, another
        // account or Plan & usage left in the meantime drops the answer unopened.
        let same_session = SESSION.with(|g| g.get()) == session;
        if same_session {
            BUYING.with(|c| c.set(None));
        }
        // Not the pressed button: the redraw after the press has already replaced it.
        let on_screen = page.upgrade().is_some_and(|p| p.root().is_some());
        if !(same_session && on_screen) {
            ctx.state.borrow_mut().buying = false;
            (ctx.redraw)();
            return;
        }
        {
            let mut s = ctx.state.borrow_mut();
            s.buying = false;
            match &opened {
                Ok(_) => s.plan_message = None,
                Err(e) => s.plan_message = upgrade_line(&words, e).ok(),
            }
        }
        // Only kiff.dev's upgrade page, checked again where it opens.
        if let Some(url) = opened.ok().and_then(|u| tafs_core::usage::upgrade_page(&u)) {
            gtk::UriLauncher::new(&url).launch(
                window.as_ref(),
                gtk::gio::Cancellable::NONE,
                |_| {},
            );
        }
        (ctx.redraw)();
    });
}

/// `askPanel`, for someone who doesn't manage billing: their request waiting, with Withdraw;
/// else the last answer, and Ask an admin where the plan lets them ask. Both are unsigned, as the
/// session: Withdraw takes the request back, and Ask an admin opens its sheet.
fn ask_panel(ctx: &Ctx, column: &gtk::Box, u: &KiffUsage, manages_billing: bool, s: &State) {
    if manages_billing {
        return;
    }
    let w = &ctx.w;
    let l = |k: &str| w.line(k).unwrap_or_default();
    if let Some(mine) = waiting(u, false) {
        let p = panel(false);
        p.append(&eyebrow(&l("usage.requests.waiting"), false));
        let detail = asked_line(w, mine).unwrap_or_default();
        p.append(&text(
            &w.get("usage.admin_answers", &[("detail", &detail)])
                .unwrap_or(detail),
            15,
            400,
            &["tafs-ink"],
        ));
        let withdraw = outline(&l("usage.requests.withdraw"));
        withdraw.set_widget_name("usage.withdraw");
        let (ctx, id) = (ctx.clone(), mine.id.clone());
        withdraw.connect_clicked(move |b| {
            b.set_sensitive(false);
            let reload = ctx.reload.clone();
            send(
                &ctx,
                withdraw_request(&id),
                not_withdrawn,
                Rc::new(move |_| reload()),
            );
        });
        p.append(&withdraw);
        column.append(&p);
        return;
    }
    if let Some(answer) = last_answer(w, u, false).ok().flatten() {
        let p = panel(false);
        p.append(&text(&answer, 14, 400, &["tafs-soft"]));
        column.append(&p);
    }
    if let Some(raise) = asks(u) {
        // In the primary style while the balance waits on it.
        let waits = s.balance.as_ref().is_some_and(|b| b.balance.waiting());
        let ask = if waits {
            crate::widgets::primary(&l("usage.requests.ask_admin"))
        } else {
            outline(&l("usage.requests.ask_admin"))
        };
        ask.set_widget_name("usage.ask-admin");
        let ctx = ctx.clone();
        ask.connect_clicked(move |b| ask_admin(&ctx, raise, b.upcast_ref()));
        column.append(&ask);
    }
}

/// Sends `call` as the session, unsigned (asking an admin, withdrawing): done says whether it went.
/// When it didn't, why, in the plan's message (`failed`'s words). A screenshot's account sends
/// nothing.
fn send(
    ctx: &Ctx,
    call: Option<tafs_core::signed::Unsigned>,
    failed: fn(&WordBook, &str) -> Result<String, tafs_core::words::WordsError>,
    done: Rc<dyn Fn(bool)>,
) {
    let (
        Some(call),
        UsageSource::Cloud {
            token, languages, ..
        },
    ) = (call, ctx.source.clone())
    else {
        return done(false);
    };
    ctx.state.borrow_mut().plan_message = None;
    let (words, ctx) = ((*ctx.w).clone(), ctx.clone());
    gtk::glib::spawn_future_local(async move {
        let why = gtk::gio::spawn_blocking(move || {
            match crate::kiff::kiff_send(&token, &languages, &call) {
                Ok(a) if (200..300).contains(&a.status) => None,
                Ok(a) => Some(
                    tafs_core::signin::refusal(&a, Some(&words))
                        .words(&words)
                        .unwrap_or_default(),
                ),
                Err(e) => Some(e.words(&words).unwrap_or_default()),
            }
        })
        .await
        .unwrap_or_else(|_| Some(String::new()));
        if let Some(why) = &why {
            ctx.state.borrow_mut().plan_message = failed(&ctx.w, why).ok();
            (ctx.redraw)();
        }
        done(why.is_none());
    });
}

/// `AskAdminView`, its own sheet: what asking does, Which pack (on Solo), Why (optional), why it
/// didn't go, and Ask, unsigned as the session. Asked, the sheet closes and the screen reads again.
fn ask_admin(ctx: &Ctx, raise: bool, over: &gtk::Widget) {
    let w = &ctx.w;
    let Ok(lines) = ask_sheet(w, raise) else {
        return;
    };
    let packs: Vec<(String, String)> = {
        let s = ctx.state.borrow();
        s.usage
            .as_ref()
            .map(|u| {
                offered_packs(u, s.balance.as_ref())
                    .into_iter()
                    .map(|p| (p.id.clone(), p.line.clone()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let sheet = crate::sheet::new(&lines.title, &lines.cancel, None, 520);
    sheet
        .column
        .append(&text(&lines.line, 15, 400, &["tafs-soft"]));
    let chosen: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let ask = crate::widgets::primary(&lines.ask);
    ask.set_widget_name("usage.ask");
    let sending = Rc::new(std::cell::Cell::new(false));
    let refresh: Rc<dyn Fn()> = {
        let (ask, chosen, sending) = (ask.clone(), chosen.clone(), sending.clone());
        Rc::new(move || {
            ask.set_sensitive(can_ask(
                Some(raise),
                chosen.borrow().as_deref(),
                sending.get(),
            ))
        })
    };
    if !raise {
        let p = panel(false);
        p.append(&eyebrow(&lines.which_pack, false));
        let mut first: Option<gtk::CheckButton> = None;
        for (id, line) in &packs {
            let c = gtk::CheckButton::with_label(line);
            c.set_widget_name(&format!("usage.pack.{id}"));
            match &first {
                Some(f) => c.set_group(Some(f)),
                None => first = Some(c.clone()),
            }
            let (chosen, refresh, id) = (chosen.clone(), refresh.clone(), id.clone());
            c.connect_toggled(move |c| {
                if c.is_active() {
                    *chosen.borrow_mut() = Some(id.clone());
                    refresh();
                }
            });
            p.append(&c);
        }
        sheet.column.append(&p);
    }
    let p = panel(false);
    p.append(&eyebrow(&lines.why, false));
    let reason = gtk::Entry::new();
    reason.set_placeholder_text(Some(&lines.hint));
    reason.set_widget_name("usage.reason");
    p.append(&reason);
    sheet.column.append(&p);
    let failed = text("", 14, 400, &["tafs-no"]);
    failed.set_visible(false);
    sheet.column.append(&failed);
    sheet.column.append(&ask);
    refresh();
    {
        let (ctx, dialog, chosen, sending, refresh, failed, asking, words) = (
            ctx.clone(),
            sheet.dialog.downgrade(),
            chosen.clone(),
            sending.clone(),
            refresh.clone(),
            failed.clone(),
            lines.asking.clone(),
            lines.ask.clone(),
        );
        ask.connect_clicked(move |b| {
            let call = ask_request(raise, chosen.borrow().as_deref(), &reason.text());
            if call.is_none() || sending.get() {
                return;
            }
            sending.set(true);
            b.set_label(&asking);
            refresh();
            let (ctx2, dialog, sending, refresh, failed, b, words) = (
                ctx.clone(),
                dialog.clone(),
                sending.clone(),
                refresh.clone(),
                failed.clone(),
                b.clone(),
                words.clone(),
            );
            send(
                &ctx,
                call,
                not_sent,
                Rc::new(move |asked| {
                    sending.set(false);
                    b.set_label(&words);
                    refresh();
                    if asked {
                        if let Some(d) = dialog.upgrade() {
                            d.close();
                        }
                        (ctx2.reload)();
                    } else if let Some(m) = ctx2.state.borrow().plan_message.clone() {
                        failed.set_label(&m);
                        failed.set_visible(true);
                    }
                }),
            );
        });
    }
    sheet.dialog.present(Some(over));
}

/// `DeclineRequestView`, its own sheet: the question, Note (optional), and Decline in red. Declining
/// is signed by the device key after the security key's touch and PIN, over the note as typed;
/// declined, the sheet closes and the requests are read again; not, why, where the iPad says it.
/// Without a key, its tap says this computer can't approve, sends nothing, and the sheet stays.
fn decline(ctx: &Ctx, r: &PackRequest, u: &KiffUsage, over: &gtk::Widget) {
    let w = &ctx.w;
    let Ok(lines) = decline_sheet(w, r, u) else {
        return;
    };
    let sheet = crate::sheet::new(&lines.title, &lines.cancel, None, 520);
    sheet
        .column
        .append(&text(&lines.question, 16, 600, &["tafs-ink"]));
    let p = panel(false);
    p.append(&eyebrow(&lines.note, false));
    let note = gtk::Entry::new();
    note.set_placeholder_text(Some(&lines.hint));
    note.set_widget_name("usage.note");
    p.append(&note);
    sheet.column.append(&p);
    let refused = crate::approval::refusal_slot();
    sheet.column.append(&refused);
    let b = outline(&lines.decline);
    b.add_css_class("refuse");
    b.set_widget_name("usage.decline");
    // The act is the note as it stands at the tap: what the key's touch then signs.
    let (w2, mode, r2) = (w.clone(), ctx.mode(), r.clone());
    // Declined: the sheet closes and the requests are read again.
    let (dialog, reload) = (sheet.dialog.clone(), ctx.reload.clone());
    let then: Rc<dyn Fn()> = Rc::new(move || {
        dialog.close();
        reload();
    });
    b.connect_clicked(move |_| {
        let act = decline_act(&r2, &note.text());
        crate::approval::refuse_then(&w2, mode, &act, None, vec![], &refused, then.clone())
    });
    sheet.column.append(&b);
    sheet.dialog.present(Some(over));
    if OPEN.with(|o| o.get()) == Some("decline-tapped") {
        OPEN.with(|o| o.set(None));
        gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(400), move || {
            b.emit_clicked()
        });
    }
}

/// A screenshot's sheet, once the page is read: Ask an admin's, or the first request's Decline
/// with Decline tapped.
fn open_sheet(ctx: &Ctx, column: &gtk::Box) {
    let Some(which) = OPEN.with(|o| o.get()) else {
        return;
    };
    let (ctx, column) = (ctx.clone(), column.clone());
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(300), move || {
        let s = ctx.state.borrow();
        let Some(u) = s.usage.clone() else { return };
        drop(s);
        if which == "ask" {
            OPEN.with(|o| o.set(None));
            if let Some(raise) = asks(&u) {
                ask_admin(&ctx, raise, column.upcast_ref());
            }
        } else if let Some(r) = u
            .requests
            .as_ref()
            .and_then(|r| r.iter().find(|r| r.status == "open"))
        {
            decline(&ctx, r, &u, column.upcast_ref());
        }
    });
}

/// Raise the limit's place (`ApprovalGate`): the button while this computer's security key can
/// sign it (`key_approval::can_sign`: the key's touch and PIN, then the device key), else why this
/// computer can't approve, as before. The key is never assumed: without one, nothing is offered.
fn raise_or_gate(ctx: &Ctx, button: &gtk::Button, offer: &tafs_core::usage::Offer) -> gtk::Widget {
    let act = Act::RaiseLimit {
        from_cents: offer.from_cents.unwrap_or_default(),
    };
    let kept = crate::store::load(chrono::Utc::now().timestamp());
    if ctx.mode() == Mode::Kiff && crate::key_approval::can_sign(kept.as_ref(), &act) {
        return crate::internet::held(&ctx.w, button).upcast();
    }
    crate::approval::gate(&ctx.w, ctx.mode(), button)
}

/// `requestsPanel`, for someone who manages billing: members' open requests, in the amber,
/// each its line and reason, then Raise the limit (where tafs cloud offers it) and Decline, which
/// opens its sheet. Both are signed by the device key after the security key's touch and PIN
/// (`Ctx::raise`, `decline`); without a key, their tap says this computer can't approve, and sends
/// nothing. Approving a pack buys it in the phone's store: here, where to buy it (ruling A).
fn requests_panel(ctx: &Ctx, column: &gtk::Box, u: &KiffUsage, manages_billing: bool, s: &State) {
    let open = open_requests(u, manages_billing);
    if open.is_empty() {
        return;
    }
    let w = &ctx.w;
    let l = |k: &str| w.line(k).unwrap_or_default();
    let p = panel(false);
    p.add_css_class("edge-amber");
    p.append(&eyebrow(&l("usage.requests.title"), true));
    for r in open {
        let one = gtk::Box::new(gtk::Orientation::Vertical, 8);
        one.append(&text(
            &request_line(w, r, u).unwrap_or_default(),
            15,
            400,
            &["tafs-ink"],
        ));
        if !r.reason.is_empty() {
            one.append(&text(&r.reason, 14, 400, &["tafs-soft"]));
        }
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        let offer = s.balance.as_ref().and_then(|b| b.balance.raise.clone());
        if let (true, Some(offer)) = (r.kind == "raise", offer) {
            // `answerRaise`: raising answers every open request for one.
            let raise = crate::widgets::primary(&l("usage.raise_limit_button"));
            raise.set_widget_name(&format!("usage.raise.{}", r.id));
            let (ctx2, shown) = (ctx.clone(), offer.clone());
            raise.connect_clicked(move |b| {
                ctx2.raise(&offer, b.upcast_ref(), |s, n| s.plan_refused = n)
            });
            // `ApprovalGate`, as the iPad's: with the security key, Raise; without, why in its place.
            buttons.append(&raise_or_gate(ctx, &raise, &shown));
        }
        let packs_sell = s
            .balance
            .as_ref()
            .and_then(|b| b.balance.buy.as_ref())
            .is_some_and(|b| b.packs);
        if r.kind != "raise" && packs_sell {
            // The iPad's Approve buys the pack in its store: on a computer, while packs sell,
            // where to buy it.
            one.append(&text(&l("billing.buy_on_phone"), 14, 400, &["tafs-soft"]));
        }
        let decline_button = outline(&l("usage.requests.decline"));
        decline_button.set_widget_name(&format!("usage.decline.{}", r.id));
        let (ctx, r, u) = (ctx.clone(), r.clone(), u.clone());
        decline_button.connect_clicked(move |b| decline(&ctx, &r, &u, b.upcast_ref()));
        buttons.append(&decline_button);
        one.append(&buttons);
        p.append(&one);
    }
    column.append(&p);
}

/// Signed in with KIFF and managing billing: only they buy on kiff.dev.
fn buys(source: &UsageSource) -> bool {
    kiff_billing(source) == Some(true)
}

/// A Buy KIFF's offering draws (`tafs_core::offering::Offering::draw`: with `buy: true` and a
/// product, and never a plan change), and only for whoever manages billing.
fn offered<'a, T>(buy: Option<&'a T>, source: &UsageSource) -> Option<&'a T> {
    buy.filter(|_| buys(source))
}

/// Signed in with KIFF (or its synthetic file): whether the person manages billing. None for
/// the sample and signed out, which draw no KIFF panel.
fn kiff_billing(source: &UsageSource) -> Option<bool> {
    match source {
        UsageSource::Cloud {
            manages_billing, ..
        } => Some(*manages_billing),
        UsageSource::File(path) => Some(
            std::fs::read(path)
                .ok()
                .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
                .and_then(|v| v["manages_billing"].as_bool())
                .unwrap_or(true),
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    /// Attack: with no internet somebody asks for a higher limit, and it goes later by itself. Where this computer signs, its button
    /// is held till the internet is back, and each such button on the page is made in the one place that holds it.
    #[test]
    fn the_button_for_a_higher_limit_is_held_with_no_internet() {
        let this = include_str!("usage.rs");
        let code = &this[..this.rfind("#[cfg(test)]").unwrap()];
        let gate = &code[code.find("\nfn raise_or_gate(").unwrap()..];
        let gate = &gate[..gate.find("\n}\n").unwrap()];
        let signs = gate.find("crate::key_approval::can_sign(").unwrap();
        let held = gate
            .find("return crate::internet::held(&ctx.w, button)")
            .unwrap();
        assert!(signs < held);
        assert_eq!(
            gate.matches("return ").count(),
            1,
            "one way out where it signs, and it's held"
        );
        // Every press that raises has its button from there.
        let raises = code.matches(".raise(").count();
        assert!(raises > 0, "nothing raises a limit here any more");
        assert_eq!(code.matches("&raise_or_gate(ctx, ").count(), raises);
    }

    use super::*;

    fn cloud(manages_billing: bool) -> UsageSource {
        UsageSource::Cloud {
            token: "t".into(),
            languages: vec!["en"],
            manages_billing,
            may_use_coach: true,
        }
    }

    fn offering(buy: &str) -> tafs_core::offering::PlansView {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let o = serde_json::json!({
            "channel": "web",
            "words": {"per_month": "a month"},
            "items": [
                {"id": "solo_plus", "kind": "plan", "name": "Solo Plus", "product": "kiff_solo_plus_monthly", "buy": serde_json::from_str::<serde_json::Value>(buy).unwrap()},
                {"id": "credits-500", "kind": "pack", "name": "500 credits", "product": "kiff_credits_500", "buy": serde_json::from_str::<serde_json::Value>(buy).unwrap()}
            ]
        });
        let o = tafs_core::offering::Offering::read(&o).unwrap();
        tafs_core::offering::view(&w, &o).unwrap()
    }

    #[test]
    fn a_buy_shows_only_where_the_offering_says_buy_and_for_whoever_manages_billing() {
        let v = offering("true");
        let (plan, pack) = (v.plans[0].buy.as_ref(), v.packs[0].buy.as_ref());
        assert!(plan.is_some() && pack.is_some());
        assert_eq!(
            offered(plan, &cloud(true)).map(|b| b.1.body()),
            Some(br#"{"plan":"solo_plus"}"#.to_vec())
        );
        assert_eq!(
            offered(pack, &cloud(true)).map(|b| b.1.body()),
            Some(br#"{"pack":"credits-500"}"#.to_vec())
        );
        // Not for someone who doesn't manage billing, signed out, or the sample.
        for source in [cloud(false), UsageSource::None, UsageSource::Sample] {
            assert!(offered(plan, &source).is_none());
            assert!(offered(pack, &source).is_none());
        }
        // Not without `buy: true`, whoever it is.
        for buy in ["false", "\"true\"", "1", "null"] {
            let v = offering(buy);
            assert!(v.plans[0].buy.is_none(), "{buy}");
            assert!(v.packs[0].buy.is_none(), "{buy}");
            assert!(offered(v.plans[0].buy.as_ref(), &cloud(true)).is_none());
        }
    }

    // RFC 6901: the parent of a pointer's last token, and that token.
    fn parent<'a>(
        doc: &'a mut serde_json::Value,
        pointer: &str,
    ) -> (&'a mut serde_json::Value, String) {
        let tokens: Vec<String> = pointer
            .split('/')
            .skip(1)
            .map(|t| t.replace("~1", "/").replace("~0", "~"))
            .collect();
        let (last, path) = tokens.split_last().unwrap();
        let mut at = doc;
        for t in path {
            at = match at {
                serde_json::Value::Array(a) => &mut a[t.parse::<usize>().unwrap()],
                serde_json::Value::Object(o) => o.get_mut(t).unwrap(),
                _ => panic!("no {pointer}"),
            };
        }
        (at, last.clone())
    }

    /// A vector case's pointers on an answer: set first, then remove in the order given.
    fn patch(answer: &mut serde_json::Value, c: &serde_json::Value, name: &str) {
        use serde_json::Value;
        if let Some(set) = c["set"].as_object() {
            for (pointer, value) in set {
                let (p, key) = parent(answer, pointer);
                match p {
                    Value::Array(a) => a[key.parse::<usize>().unwrap()] = value.clone(),
                    Value::Object(o) => {
                        o.insert(key, value.clone());
                    }
                    _ => panic!("{name}: no {pointer}"),
                }
            }
        }
        for pointer in c["remove"].as_array().into_iter().flatten() {
            let pointer = pointer.as_str().unwrap();
            let (p, key) = parent(answer, pointer);
            match p {
                Value::Array(a) => {
                    a.remove(key.parse::<usize>().unwrap());
                }
                Value::Object(o) => {
                    assert!(o.remove(&key).is_some(), "{name}: no {pointer}");
                }
                _ => panic!("{name}: no {pointer}"),
            }
        }
    }

    /// The shared plan cards (`shared/vectors/plan-cards.json`): every case from a web answer of
    /// `offering-buy.json`, patched by both, drawn as this app draws it: each card's slot (what's
    /// in the button's place, never empty), KIFF's price, the plan it builds on and its lines.
    #[test]
    fn the_shared_plan_cards_vector_draws_each_card_as_on_the_web() {
        use serde_json::Value;
        use tafs_core::offering::NoBuy;
        let shared = format!("{}/../../shared", env!("CARGO_MANIFEST_DIR"));
        let read = |path: &str| -> Value {
            serde_json::from_slice(&std::fs::read(format!("{shared}/{path}")).unwrap()).unwrap()
        };
        let buy = read("vectors/offering-buy.json");
        let cards = read("vectors/plan-cards.json");
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let manager = cloud(true);
        // The vector's own count of web cases, so a case skipped by anything but its store fails.
        let web = cards["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| {
                buy["cases"].as_array().unwrap().iter().any(|b| {
                    b["name"] == c["from"]
                        && read(b["contract"].as_str().unwrap())["answer"]["store"] == "web"
                })
            })
            .count();
        let mut ran = 0;
        for c in cards["cases"].as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            let from = buy["cases"]
                .as_array()
                .unwrap()
                .iter()
                .find(|b| b["name"] == c["from"])
                .unwrap_or_else(|| panic!("{name}: no offering-buy case"));
            let mut answer = read(from["contract"].as_str().unwrap())["answer"].clone();
            if answer["store"] != "web" {
                continue;
            }
            ran += 1;
            patch(&mut answer, from, name);
            patch(&mut answer, c, name);
            let original = answer.clone();
            let body = serde_json::to_vec(&answer).unwrap();
            let o = tafs_core::offering::Offering::from_kiff(&tafs_core::signin::Answer {
                status: 200,
                body,
            })
            .unwrap();
            let v = tafs_core::offering::view(&w, &o).unwrap();
            let want = c["expect"]["cards"].as_array().unwrap();
            assert_eq!(v.plans.len(), want.len(), "{name}: cards");
            for (card, want) in v.plans.iter().zip(want) {
                let id = card.id.as_str();
                assert_eq!(id, want["id"].as_str().unwrap(), "{name}: order");
                let slot = match (offered(card.buy.as_ref(), &manager), card.why_not) {
                    (Some(_), None) => "choose",
                    (None, Some(NoBuy::Current)) => "current",
                    (None, Some(NoBuy::Scheduled)) => "scheduled",
                    (None, Some(NoBuy::BilledElsewhere)) => "billed_elsewhere",
                    (None, Some(NoBuy::CancelFirst)) => "cancel_first",
                    (None, Some(NoBuy::NotAvailable)) => "not_available",
                    (None, Some(NoBuy::NotPriced)) => "not_priced",
                    other => panic!("{name}: {id} draws {other:?}"),
                };
                assert_eq!(slot, want["slot"].as_str().unwrap(), "{name}: {id}'s slot");
                // KIFF's line, where it's what's in the button's place.
                match slot {
                    "billed_elsewhere" | "cancel_first" => assert_eq!(
                        card.why.as_deref(),
                        original["words"][slot].as_str(),
                        "{name}: {id}'s line"
                    ),
                    "current" => assert_eq!(card.why.as_deref(), Some("Current plan")),
                    "scheduled" => assert_eq!(
                        card.why.as_deref(),
                        original["items"]
                            .as_array()
                            .and_then(|i| i.iter().find(|x| x["id"] == id))
                            .and_then(|x| x["scheduled_line"].as_str()),
                        "{name}: {id}'s scheduled line"
                    ),
                    "not_available" | "not_priced" => {
                        assert_eq!(card.why.as_deref(), Some("Not available here right now."))
                    }
                    _ => {}
                }
                assert_eq!(
                    card.price.as_deref(),
                    want["price"].as_str(),
                    "{name}: {id}'s price"
                );
                assert_eq!(
                    card.builds_on.as_deref(),
                    want["everything_in"].as_str(),
                    "{name}: {id} builds on"
                );
                let lines: Vec<&str> = want["lines"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|l| l.as_str().unwrap())
                    .collect();
                assert_eq!(card.lines, lines, "{name}: {id}'s lines");
                // Never a heading over no lines.
                assert_eq!(
                    card.everything_in.is_some(),
                    card.builds_on.is_some() && !card.lines.is_empty(),
                    "{name}: {id}'s heading"
                );
            }
            if want.is_empty() {
                assert_eq!(
                    v.none.is_some(),
                    c["expect"]["none"].as_bool().unwrap_or(false),
                    "{name}: none"
                );
            }
        }
        eprintln!("plan-cards: {ran} web cases ran");
        assert!(web > 0 && ran == web, "{ran} of {web} web cases ran");
    }

    /// The shared rule's walk (`shared/vectors/offering-buy.json`): every case whose contract's
    /// answer is for the web, patched as it says, drawn as this app draws it for whoever manages
    /// billing. The other stores' cases are the phones'.
    #[test]
    fn the_shared_offering_buy_vector_draws_and_buys_as_on_the_web() {
        use serde_json::Value;
        let shared = format!("{}/../../shared", env!("CARGO_MANIFEST_DIR"));
        let read = |path: &str| -> Value {
            serde_json::from_slice(&std::fs::read(format!("{shared}/{path}")).unwrap()).unwrap()
        };
        let vector = read("vectors/offering-buy.json");
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let manager = cloud(true);
        let mut ran = 0;
        for c in vector["cases"].as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            let contract = c["contract"].as_str().unwrap();
            let mut answer = read(contract)["answer"].clone();
            if answer["store"] != "web" {
                continue;
            }
            ran += 1;
            patch(&mut answer, c, name);
            let body = serde_json::to_vec(&answer).unwrap();
            let o = tafs_core::offering::Offering::from_kiff(&tafs_core::signin::Answer {
                status: 200,
                body,
            })
            .unwrap();
            let v = tafs_core::offering::view(&w, &o).unwrap();
            // Each item drawn: whether it has a Buy, and whether it's the current plan.
            let mut drawn: Vec<(&str, bool, bool)> = v
                .plans
                .iter()
                .map(|p| {
                    let buy = offered(p.buy.as_ref(), &manager).is_some();
                    let current = p.why_not == Some(tafs_core::offering::NoBuy::Current);
                    (p.id.as_str(), buy, current)
                })
                .collect();
            drawn.extend(v.packs.iter().map(|p| {
                let buy = offered(p.buy.as_ref(), &manager).is_some();
                (p.id.as_str(), buy, false)
            }));
            let expect = c["expect"]["draw"].as_object().unwrap();
            let mut ids: Vec<&str> = drawn.iter().map(|d| d.0).collect();
            let mut want: Vec<&str> = expect.keys().map(String::as_str).collect();
            ids.sort_unstable();
            want.sort_unstable();
            assert_eq!(ids, want, "{name}: what's drawn");
            for (id, buy, current) in &drawn {
                let (buy, current) = (*buy, *current);
                match expect[*id].as_str().unwrap() {
                    "choose" => assert!(buy && !current, "{name}: {id} draws a Buy"),
                    "current" => assert!(!buy && current, "{name}: {id} is current"),
                    "none" => assert!(!buy && !current, "{name}: {id} draws nothing"),
                    other => panic!("{name}: {id} draws {other}"),
                }
            }
            // The tap: a purchase is the tapped item's Buy, of its product; anything else, none.
            let tap = c["tap"].as_str().unwrap();
            let tapped = drawn.iter().find(|d| d.0 == tap);
            let expect = &c["expect"]["tap"];
            match expect["do"].as_str().unwrap() {
                "purchase" => {
                    assert!(tapped.is_some_and(|d| d.1), "{name}: {tap} has a Buy");
                    let item = o.items.iter().find(|i| i.id == tap).unwrap();
                    assert_eq!(
                        item.product.as_deref(),
                        expect["product"].as_str(),
                        "{name}: {tap}'s product"
                    );
                }
                "nothing" => {
                    assert!(!tapped.is_some_and(|d| d.1), "{name}: {tap} has no Buy");
                }
                other => panic!("{name}: the web never does {other}"),
            }
        }
        eprintln!("offering-buy: {ran} web cases ran");
        assert!(ran >= 7, "only {ran} web cases");
    }
}
