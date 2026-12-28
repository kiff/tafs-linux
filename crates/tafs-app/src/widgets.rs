//! The iPad's shared pieces (`Components.swift`, `Theme.swift`) as GTK widgets.

use gtk::prelude::*;

/// Every widget's direction for the screen's language, before any is made: right to left when the
/// language is written so (`locale::right_to_left`), else left to right. GTK then mirrors each box,
/// and a line laid out at its start sits at the right, whatever its own letters.
pub fn lay_out_for(language: &str) {
    gtk::Widget::set_default_direction(if tafs_core::locale::right_to_left(language) {
        gtk::TextDirection::Rtl
    } else {
        gtk::TextDirection::Ltr
    });
}

/// A label in the layout's direction: right to left, it starts with U+200F
/// (`locale::in_layout`), now and whenever its text changes, so a line whose first letter is Latin
/// or a figure ("taf ...", "1 taf ...") still reads right to left. Pango otherwise takes a
/// paragraph's direction from its first strong letter. Either way it sits at the layout's start
/// (`at_layout_start`), every paragraph of it (`locale::on_one_side`).
pub fn in_layout_direction(l: &gtk::Label) {
    marked_in_layout(l);
    at_layout_start(l);
}

/// The label's text as `locale::on_one_side` draws it, now and whenever it changes: each paragraph
/// marked as `locale::in_layout` marks it in a right-to-left layout, and in a label of several
/// paragraphs, in either layout, each one turned to the layout's side. A label given markup is
/// read by its words, never its tags.
fn marked_in_layout(l: &gtk::Label) {
    fn mark(l: &gtk::Label) {
        let right_to_left = gtk::Widget::default_direction() == gtk::TextDirection::Rtl;
        let s = l.label();
        if let std::borrow::Cow::Owned(marked) =
            tafs_core::locale::on_one_side(&s, right_to_left, l.uses_markup())
        {
            l.set_label(&marked);
        }
    }
    mark(l);
    l.connect_label_notify(mark);
}

/// A label laid out at its start sits on the layout's side, whatever its own letters, now and
/// whenever its text or alignment changes: an Arabic name at the left of an English screen, as
/// rtl-lines.json's `align` says. Pango gives each paragraph its own direction from its first
/// strong letter and, when that's the layout's other direction, swaps the label's alignment; this
/// swaps it back. The text read is the text as drawn (`text()`), never markup, so a Coach answer
/// that opens with bold or a link is read by its words. A label centred or set at its end is left
/// as it is. In a label of several paragraphs, the first paragraph's direction decides, and
/// `locale::on_one_side` has turned every other one to the layout's; one with no strong letter
/// (figures alone) takes the layout's and isn't swapped.
pub fn at_layout_start(l: &gtk::Label) {
    fn side(l: &gtk::Label) {
        use gtk::Justification::{Left, Right};
        if l.xalign() != 0.0 || !matches!(l.justify(), Left | Right) {
            return;
        }
        let layout = if l.direction() == gtk::TextDirection::Rtl {
            gtk::pango::Direction::Rtl
        } else {
            gtk::pango::Direction::Ltr
        };
        let drawn = l.text();
        let first = drawn
            .split(tafs_core::locale::ends_paragraph)
            .next()
            .unwrap_or_default();
        let own = gtk::pango::find_base_dir(first);
        let other =
            matches!(own, gtk::pango::Direction::Ltr | gtk::pango::Direction::Rtl) && own != layout;
        l.set_justify(if other { Right } else { Left });
    }
    side(l);
    l.connect_label_notify(side);
    // And when it's set at its start after it's made, whatever the order the caller chose.
    l.connect_xalign_notify(side);
}

/// A label in a size and weight, with style classes (`scaledFont`): the app's own words or tafs
/// cloud's, in the layout's direction (`in_layout_direction`).
pub fn text(s: &str, size: u32, weight: u16, classes: &[&str]) -> gtk::Label {
    let l = written(s, size, weight, classes);
    marked_in_layout(&l);
    l
}

/// What a person wrote or will send, as `text` draws it but never given a mark: a sender, a mail's
/// subject and body, a held draft. It reads in its own direction, by its first strong letter, as
/// the iPad's `Text` draws it, so a draft shows exactly as it would go.
pub fn written(s: &str, size: u32, weight: u16, classes: &[&str]) -> gtk::Label {
    let l = gtk::Label::new(Some(s));
    l.set_xalign(0.0);
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    let attrs = gtk::pango::AttrList::new();
    attrs.insert(gtk::pango::AttrSize::new_size_absolute(
        size as i32 * gtk::pango::SCALE,
    ));
    attrs.insert(gtk::pango::AttrInt::new_weight(weight_of(weight)));
    l.set_attributes(Some(&attrs));
    for c in classes {
        l.add_css_class(c);
    }
    // A monospaced line in a script a monospaced face pulls apart takes the plain face, as an
    // eyebrow does (`Eyebrow.ideographic`).
    if classes.contains(&"tafs-mono") {
        plain_if_ideographic(&l, s);
    }
    at_layout_start(&l);
    l
}

/// One line, cut short with an ellipsis (`oneLineUnlessLarge`, `lineLimit(1)`).
pub fn one_line(s: &str, size: u32, weight: u16, classes: &[&str]) -> gtk::Label {
    let l = text(s, size, weight, classes);
    l.set_wrap(false);
    l.set_ellipsize(gtk::pango::EllipsizeMode::End);
    l.set_single_line_mode(true);
    l
}

fn weight_of(w: u16) -> gtk::pango::Weight {
    match w {
        700.. => gtk::pango::Weight::Bold,
        600.. => gtk::pango::Weight::Semibold,
        500.. => gtk::pango::Weight::Medium,
        _ => gtk::pango::Weight::Normal,
    }
}

/// `Eyebrow`: in capitals, monospaced 12, tracked, in the dim colour or the amber.
pub fn eyebrow(s: &str, amber: bool) -> gtk::Label {
    let l = gtk::Label::new(Some(&tafs_core::words::upper(s)));
    l.set_xalign(0.0);
    // A taf's own name can be in it, and a label that doesn't wrap asks for its whole width: a long one pushed Coach's column
    // past the window's edge, and cut every line in it.
    l.set_wrap(true);
    l.set_wrap_mode(gtk::pango::WrapMode::WordChar);
    in_layout_direction(&l);
    l.add_css_class("tafs-eyebrow");
    plain_if_ideographic(&l, s);
    if amber {
        l.add_css_class("amber");
    }
    l
}

/// A caption set monospaced and spaced out takes the plain face with no spacing when its text is in
/// Hangul, kana, Han, Arabic, Devanagari, Bengali, Thai, Lao or Khmer (`Eyebrow.ideographic`), which
/// spacing pulls apart.
pub fn plain_if_ideographic(l: &gtk::Label, text: &str) {
    if tafs_core::words::ideographic(text) {
        l.add_css_class("ideographic");
    }
}

/// `PrimaryButtonStyle`.
pub fn primary(label: &str) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.add_css_class("tafs-primary");
    b.set_hexpand(true);
    b
}

/// While something is read for the first time: that it's being read, and nothing of what it will say.
pub fn reading() -> gtk::Spinner {
    let s = gtk::Spinner::new();
    s.set_widget_name("reading");
    s.set_halign(gtk::Align::Start);
    s.start();
    s
}

/// `OutlineButtonStyle`.
pub fn outline(label: &str) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    b.add_css_class("tafs-outline");
    b.set_hexpand(true);
    b
}

/// `Panel`, its edge in the line colour or the amber at 40%.
pub fn panel(amber: bool) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 12);
    b.add_css_class("tafs-panel");
    if amber {
        b.add_css_class("amber-edge");
    }
    b
}

/// `Mascot`.
pub fn mascot(size: i32) -> gtk::Image {
    let i = gtk::Image::from_resource("/dev/kiff/tafs/mascot.png");
    i.set_pixel_size(size);
    i.set_size_request(size, size);
    i.set_accessible_role(gtk::AccessibleRole::Presentation);
    i
}

/// `TafAvatar` with its `DoorRim`: while a door is open, an arc travels round the avatar's edge, 4
/// out from it, once every 4.5 s (still with the desktop's animations off), in the amber while a
/// knock waits, dim while every open door rests, else the taf's colour. No rim: the avatar alone.
pub fn taf_avatar(
    initial: &str,
    color_index: i64,
    size: i32,
    rim: Option<tafs_core::rim::Rim>,
) -> gtk::Widget {
    let a = avatar(initial, color_index, size);
    with_rim(a.upcast(), color_index, size, size as f64 * 0.3, rim)
}

/// A taf in a list (Your tafs, the tafs being set up, the Overview's lines): the mascot's still for
/// its state (`face`), bare, as the voice design's validated "Home, ten tafs" frame draws each row:
/// the cut-out fills its square, with no panel, tile or line behind it. Its doors' rim goes round it
/// while a door is open, as `taf_avatar` draws one: a rounded square at 0.3 of the size, as every
/// other app's rim on this row. It never moves: in a list nothing does, and the
/// open taf's Talk and the call are the mascots that move. A screen reader skips it: the row says
/// the taf.
pub fn taf_face(
    face: tafs_core::mascot_motion::State,
    color_index: i64,
    size: i32,
    rim: Option<tafs_core::rim::Rim>,
) -> gtk::Widget {
    let frame = size as f64;
    let mascot = crate::mascot::Mascot::new(frame, frame, face);
    mascot.set_motion(tafs_core::mascot_motion::Motion::Still);
    mascot.set_hexpand(false);
    with_rim(mascot.upcast(), color_index, size, size as f64 * 0.3, rim)
}

/// `inner` (`size` square, corners of `corner`) with the doors' rim round it while a door is open
/// (`DoorRim`): 4 out from its edge, turning while the desktop animates.
fn with_rim(
    inner: gtk::Widget,
    color_index: i64,
    size: i32,
    corner: f64,
    rim: Option<tafs_core::rim::Rim>,
) -> gtk::Widget {
    use tafs_core::rim::Tint;
    let a = inner;
    let Some(rim) = rim else {
        return a;
    };
    let o = gtk::Overlay::new();
    let area = gtk::DrawingArea::new();
    area.set_content_width(size + 8);
    area.set_content_height(size + 8);
    area.set_accessible_role(gtk::AccessibleRole::Presentation);
    o.set_child(Some(&area));
    o.add_overlay(&a);
    let phase = std::rc::Rc::new(std::cell::Cell::new(0.0_f64));
    {
        let phase = phase.clone();
        area.set_draw_func(move |_, cr, w, h| {
            let hex = match rim.tint {
                Tint::Knock => tone_hex("amber"),
                Tint::Resting => tone_hex("dim"),
                Tint::Active => tafs_core::theme::taf_color(color_index),
            };
            crate::illustrations::rgb(cr, hex, 1.0);
            cr.set_line_width(2.0);
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_line_join(gtk::cairo::LineJoin::Round);
            // The edge 1 in from the area's, so the 2-wide line stays inside it.
            let radius = corner + 4.0 - 1.0;
            let points = tafs_core::rim::arc(
                w as f64 - 2.0,
                h as f64 - 2.0,
                radius,
                phase.get(),
                rim.length as f64 / 1000.0,
            );
            if let Some((x, y)) = points.first() {
                cr.move_to(x + 1.0, y + 1.0);
                for (x, y) in &points[1..] {
                    cr.line_to(x + 1.0, y + 1.0);
                }
                let _ = cr.stroke();
            }
        });
    }
    if gtk::Settings::default().is_some_and(|s| s.is_gtk_enable_animations()) {
        let start = std::cell::Cell::new(None::<i64>);
        area.add_tick_callback(move |area, clock| {
            let now = clock.frame_time();
            let from = start.get().unwrap_or(now);
            start.set(Some(from));
            phase.set(((now - from) as f64 / 1_000_000.0 / 4.5).rem_euclid(1.0));
            area.queue_draw();
            gtk::glib::ControlFlow::Continue
        });
    }
    o.set_valign(gtk::Align::Center);
    o.set_halign(gtk::Align::Center);
    o.upcast()
}

/// A palette colour as this appearance draws it.
fn tone_hex(name: &str) -> u32 {
    let t = tafs_core::theme::tone(name).expect("the palette has it");
    if adw::StyleManager::default().is_dark() {
        t.dark.0
    } else {
        t.light.0
    }
}

/// `TafAvatar`: the initial in white on the taf's colour, corners of 30%.
pub fn avatar(initial: &str, color_index: i64, size: i32) -> gtk::Label {
    let l = gtk::Label::new(Some(initial));
    l.add_css_class("tafs-avatar");
    l.add_css_class(&crate::style::avatar_class(color_index));
    l.set_size_request(size, size);
    l.set_valign(gtk::Align::Center);
    l.set_halign(gtk::Align::Center);
    let attrs = gtk::pango::AttrList::new();
    attrs.insert(gtk::pango::AttrSize::new_size_absolute(
        size * gtk::pango::SCALE / 2,
    ));
    attrs.insert(gtk::pango::AttrInt::new_weight(gtk::pango::Weight::Bold));
    l.set_attributes(Some(&attrs));
    let provider = gtk::CssProvider::new();
    provider.load_from_string(&format!(
        "label {{ border-radius: {}px; }}",
        (size as f32 * 0.3).round()
    ));
    #[allow(deprecated)]
    l.style_context()
        .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
    l.set_accessible_role(gtk::AccessibleRole::Presentation);
    l
}

/// A symbol at a size (the iPad's SF Symbols, drawn from the app's own icons).
pub fn symbol(name: &str, size: i32) -> gtk::Image {
    let i = gtk::Image::from_icon_name(name);
    i.set_pixel_size(size);
    i
}

/// The icon the app draws for one of the iPad's SF Symbols.
pub fn icon_for(sf: &str) -> &'static str {
    match sf {
        "bell" => "tafs-bell-symbolic",
        "list.bullet" => "tafs-list-symbolic",
        "calendar" => "tafs-calendar-symbolic",
        "chart.bar" => "tafs-chart-bar-symbolic",
        "square.stack.3d.up" => "tafs-stack-symbolic",
        "app.connected.to.app.below.fill" => "tafs-apps-connected-symbolic",
        "person.crop.circle" => "tafs-person-circle-symbolic",
        "person.crop.circle.fill" => "tafs-person-circle-fill-symbolic",
        "sparkle" => "tafs-sparkle-symbolic",
        "sparkles" => "tafs-sparkles-symbolic",
        "clock" => "tafs-clock-symbolic",
        "paperplane" => "tafs-paperplane-symbolic",
        "bolt.fill" => "tafs-bolt-symbolic",
        "doc.on.doc" => "tafs-copy-symbolic",
        "checkmark" => "tafs-checkmark-symbolic",
        "creditcard" => "tafs-creditcard-symbolic",
        "person.2" => "system-users-symbolic",
        "link" => "insert-link-symbolic",
        "doc.text" => "x-office-document-symbolic",
        "speaker.wave.2" | "speaker.wave.2.fill" => "audio-volume-high-symbolic",
        "bell.slash" => "notifications-disabled-symbolic",
        // A halt's hand: the desktop's stop sign, in red where it's drawn.
        // The iPad's raised hand: open while every taf runs, filled once one is halted.
        "hand.raised" => "tafs-hand-raised-symbolic",
        "hand.raised.fill" => "tafs-hand-raised-fill-symbolic",
        _ => "image-missing-symbolic",
    }
}

/// A screen's ground (`screenBackground`).
pub fn ground<W: IsA<gtk::Widget>>(w: &W) {
    w.add_css_class("tafs-ground");
}

/// A whole screen of the app's window, under the bar that moves and closes it. An `adw::ApplicationWindow` draws no title
/// bar of its own, and the desktop adds none to it: a screen put straight in has nothing to close, minimise or drag the
/// window by. The buttons are the desktop's own, on its own side.
pub fn windowed<W: IsA<gtk::Widget>>(screen: &W) -> adw::ToolbarView {
    let bar = adw::HeaderBar::new();
    bar.set_show_title(false);
    under(&bar, screen)
}

/// `windowed`, for a screen with colours of its own up to the window's top and nothing to press there: the bar is over it.
pub fn windowed_over<W: IsA<gtk::Widget>>(screen: &W) -> adw::ToolbarView {
    let bar = adw::HeaderBar::new();
    bar.set_show_title(false);
    bar.add_css_class("tafs-over");
    let view = under(&bar, screen);
    view.set_extend_content_to_top_edge(true);
    view
}

fn under<W: IsA<gtk::Widget>>(bar: &adw::HeaderBar, screen: &W) -> adw::ToolbarView {
    let view = adw::ToolbarView::new();
    view.add_top_bar(bar);
    view.set_content(Some(screen));
    ground(&view);
    view
}

/// Each time `widget` is shown, `read`: what a taf did since its page was drawn is there when somebody opens it, as the
/// iPad's `.task` on a list. `widget` holds `read`, so `read` holds `widget` weakly.
pub fn read_when_shown<W: IsA<gtk::Widget>>(widget: &W, read: impl Fn() + 'static) {
    widget.connect_map(move |_| read());
}

/// Once `widget`, which stands at a list's end, comes into sight in what scrolls around it, `read`: the next page, and no page that
/// nobody scrolled to. Never as it's mapped: a list maps its rows while it's drawn, holding what `read` asks for.
///
/// `widget` stands still. A spinner's own corner turns with it, hundreds of pixels up and down where it's as wide as the list, so the
/// end stood out of sight at the bottom of the list, and its wheel turned for good: it goes in a box, and the box is watched.
pub fn when_in_sight<W: IsA<gtk::Widget>>(widget: &W, read: impl Fn() + 'static) {
    debug_assert!(
        !widget.is::<gtk::Spinner>(),
        "a spinner turns: watch the box it's in"
    );
    type Watch = Option<(gtk::Adjustment, Vec<gtk::glib::SignalHandlerId>)>;
    let watch: std::rc::Rc<std::cell::RefCell<Watch>> = Default::default();
    let let_go = {
        let watch = watch.clone();
        move || {
            let held = watch.borrow_mut().take();
            if let Some((a, ids)) = held {
                ids.into_iter().for_each(|id| a.disconnect(id));
            }
        }
    };
    let look: std::rc::Rc<dyn Fn()> = {
        let (at, let_go) = (widget.as_ref().downgrade(), let_go.clone());
        let done = std::cell::Cell::new(false);
        std::rc::Rc::new(move || {
            let Some(w) = at.upgrade().filter(|w| w.is_mapped() && w.height() > 0) else {
                return;
            };
            let seen = scroller_of(&w)
                .is_none_or(|s| top_in(&w, &s).is_some_and(|top| top < f64::from(s.height())));
            if seen && !done.replace(true) {
                let_go();
                read();
            }
        })
    };
    // Each look comes with a frame, and not when there's nothing else to do: on a slow computer the wheel that turns there leaves no
    // such moment. The second frame after the last change, since the first is drawn before what changed is laid out; a look that's
    // under way already would see the list as it was before it.
    let soon = {
        let at = widget.as_ref().downgrade();
        let (waits, frames) = (
            std::rc::Rc::new(std::cell::Cell::new(false)),
            std::rc::Rc::new(std::cell::Cell::new(0)),
        );
        move || {
            frames.set(0);
            let Some(w) = at.upgrade().filter(|_| !waits.replace(true)) else {
                return;
            };
            let (look, waits, frames) = (look.clone(), waits.clone(), frames.clone());
            w.add_tick_callback(move |w, _| {
                frames.set(frames.get() + 1);
                if frames.get() < 2 || (w.is_mapped() && w.height() <= 0) {
                    return gtk::glib::ControlFlow::Continue;
                }
                waits.set(false);
                look();
                gtk::glib::ControlFlow::Break
            });
        }
    };
    widget.connect_unmap(move |_| let_go());
    widget.connect_map(move |w| {
        if let Some(s) = scroller_of(w.as_ref()) {
            let a = s.vadjustment();
            let (moved, grown) = (soon.clone(), soon.clone());
            let ids = vec![
                a.connect_value_changed(move |_| moved()),
                a.connect_changed(move |_| grown()),
            ];
            *watch.borrow_mut() = Some((a, ids));
        }
        // And once as it stands, though nothing scrolls or grows.
        soon();
    });
}

fn scroller_of(w: &gtk::Widget) -> Option<gtk::ScrolledWindow> {
    w.ancestor(gtk::ScrolledWindow::static_type())
        .and_downcast()
}

/// Each time the app's window comes back to the front while `widget` is on screen, `again`:
/// a step taken in the browser shows once the person is back. Held only while `widget` is
/// mapped, so `again` should hold `widget` weakly.
pub fn on_front<W: IsA<gtk::Widget>>(widget: &W, again: std::rc::Rc<dyn Fn()>) {
    type Held = std::rc::Rc<std::cell::RefCell<Option<(gtk::Window, gtk::glib::SignalHandlerId)>>>;
    let held: Held = Default::default();
    let let_go = |held: &Held| {
        if let Some((window, id)) = held.borrow_mut().take() {
            window.disconnect(id);
        }
    };
    {
        let held = held.clone();
        widget.connect_map(move |w| {
            let_go(&held);
            let Some(window) = w.root().and_then(|r| r.downcast::<gtk::Window>().ok()) else {
                return;
            };
            let again = again.clone();
            let id = window.connect_is_active_notify(move |win| {
                if win.is_active() {
                    again();
                }
            });
            *held.borrow_mut() = Some((window, id));
        });
    }
    widget.connect_unmap(move |_| let_go(&held));
}

/// Pull to refresh (`.refreshable`): `refresh` runs when `scroller` is pulled past its top (a
/// touchpad's or a touch screen's pull, as GTK reports it), and on Ctrl+R or F5 while the focus is
/// in `host`, a computer's way to ask: only there (`Local`), so the sidebar and the screen beside
/// it never compete for the keys. Whether a read is already on its way is `refresh`'s to say.
pub fn refreshable<W: IsA<gtk::Widget>>(
    scroller: &gtk::ScrolledWindow,
    host: &W,
    refresh: std::rc::Rc<dyn Fn()>,
) {
    {
        let refresh = refresh.clone();
        scroller.connect_edge_overshot(move |_, edge| {
            if edge == gtk::PositionType::Top {
                refresh();
            }
        });
    }
    let keys = gtk::ShortcutController::new();
    keys.set_scope(gtk::ShortcutScope::Local);
    for trigger in ["<Control>r", "F5"] {
        let refresh = refresh.clone();
        keys.add_shortcut(gtk::Shortcut::new(
            gtk::ShortcutTrigger::parse_string(trigger),
            Some(gtk::CallbackAction::new(move |_, _| {
                refresh();
                gtk::glib::Propagation::Stop
            })),
        ));
    }
    host.add_controller(keys);
}

/// Writes a file the person saved from tafs (their chats, their receipts) readable by them alone
/// (0600), whatever the umask: other accounts on a shared computer can't read it. A file already
/// there by that name is replaced, and keeps the same mode.
pub fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    // `mode` applies only when the file is made: one there already is set to 0600 too.
    f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
    f.write_all(bytes)
}

/// One card of a chat, by its own name: the keyboard comes back to it after the chat is drawn again ([`back_to`]).
pub fn own_card(card: &impl IsA<gtk::Widget>, name: &str) {
    card.set_widget_name(name);
    card.add_css_class(OWN_CARD);
}

/// A button that the keyboard may come back to by itself, on its own card: an answer, or what sends the answers. Never one that says
/// yes, buys or deletes: a second Enter would press it, and what it's for may be another by then.
pub fn keeps_the_keyboard(b: &gtk::Button, name: &str) {
    b.set_widget_name(name);
    b.add_css_class(KEEPS);
}

const OWN_CARD: &str = "tafs-own-card";
const KEEPS: &str = "tafs-keeps-the-keyboard";

/// Where the keyboard was: on which card, and the button's name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Held {
    card: Option<String>,
    button: String,
}

/// Lets the keyboard go of what's about to be taken out of `inside`, and says where it was. GTK would hand it to the first
/// thing it finds, and a scrolled page would follow it there: a press on a card's Approve sent the chat to its top.
pub fn let_go(inside: &impl IsA<gtk::Widget>) -> Option<Held> {
    let root = inside.as_ref().root()?;
    let held = root.focus()?;
    if !held.is_ancestor(inside) {
        return None;
    }
    let card = std::iter::successors(Some(held.clone()), |w| w.parent())
        .take_while(|w| w != inside.upcast_ref::<gtk::Widget>())
        .find(|w| w.has_css_class(OWN_CARD));
    let named = |w: &gtk::Widget| w.widget_name().to_string();
    let at = Held {
        button: named(&held),
        card: card.as_ref().map(named),
    };
    root.set_focus(None::<&gtk::Widget>);
    Some(at)
}

/// The keyboard back where it was, on what stands there now: on the very same button of the same card where that's one it may
/// come back to, and else on the card, where Enter presses nothing and Tab goes on to its first button. A card that's gone
/// leaves it nowhere, and never on another one's.
pub fn back_to(inside: &impl IsA<gtk::Widget>, held: &Held) {
    let one = |under: &gtk::Widget, class: &str, name: &str| {
        let (mut stack, mut found) = (vec![under.clone()], vec![]);
        while let Some(w) = stack.pop() {
            if w.has_css_class(class) && w.widget_name() == name {
                found.push(w.clone());
            }
            stack.extend(std::iter::successors(w.first_child(), |c| c.next_sibling()));
        }
        found.pop().filter(|_| found.is_empty())
    };
    let Some(card) = held
        .card
        .as_deref()
        .and_then(|n| one(inside.upcast_ref(), OWN_CARD, n))
    else {
        return;
    };
    let button = one(&card, KEEPS, &held.button);
    if button.is_some_and(|b| b.is_sensitive() && b.grab_focus()) {
        return;
    }
    card.set_focusable(true);
    card.grab_focus();
}

/// Where somebody reads in a page that scrolls: the first card in view, by its name, and how far its top is from the view's; and
/// how far down the page is, for one whose cards have no name, or whose card is gone.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    down: f64,
    card: Option<(String, f64)>,
}

impl Reading {
    /// So far down, whatever stands there.
    pub fn down(down: f64) -> Reading {
        Reading { down, card: None }
    }
}

/// Each widget under `root` that was given a name, the outer before the inner.
fn named_under(root: &gtk::Widget, each: &mut impl FnMut(&gtk::Widget) -> bool) -> bool {
    let mut child = root.first_child();
    while let Some(w) = child {
        if (w.widget_name() != w.type_().name() && each(&w)) || named_under(&w, each) {
            return true;
        }
        child = w.next_sibling();
    }
    false
}

/// The names that stand on one widget alone under `root`. A part of a card can have the name of the same part on its neighbour,
/// which is another request: whoever read the one is never put at the other.
fn once_named(root: &gtk::Widget) -> std::collections::HashSet<String> {
    let mut times = std::collections::HashMap::<String, usize>::new();
    named_under(root, &mut |w| {
        *times.entry(w.widget_name().to_string()).or_default() += 1;
        false
    });
    times
        .into_iter()
        .filter_map(|(name, n)| (n == 1).then_some(name))
        .collect()
}

fn top_in(w: &gtk::Widget, scroller: &gtk::ScrolledWindow) -> Option<f64> {
    let p = w.compute_point(scroller, &gtk::graphene::Point::new(0.0, 0.0))?;
    Some(f64::from(p.y()))
}

pub fn reading_at(scroller: &gtk::ScrolledWindow) -> Reading {
    let mut card = None;
    let down = scroller.vadjustment().value();
    if down > 0.0 {
        let once = once_named(scroller.upcast_ref());
        named_under(scroller.upcast_ref(), &mut |w| {
            card = top_in(w, scroller)
                .filter(|_| once.contains(w.widget_name().as_str()))
                .filter(|top| w.is_mapped() && top + f64::from(w.height()) > 0.0)
                .map(|top| (w.widget_name().to_string(), top));
            card.is_some()
        });
    }
    Reading { down, card }
}

/// Calls `taken` when the person's own hand moves `scroller`: the wheel or touchpad, a finger, its scrollbar, or a key. A move of the
/// view says nothing of whose it is: GTK scrolls to whatever gets the focus, and a new layout can move it too.
fn on_hand(scroller: &gtk::ScrolledWindow, taken: impl Fn() + Clone + 'static) {
    let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    let t = taken.clone();
    wheel.connect_scroll(move |_, _, _| {
        t();
        gtk::glib::Propagation::Proceed
    });
    scroller.add_controller(wheel);
    let finger = gtk::GestureDrag::new();
    finger.set_touch_only(true);
    finger.set_propagation_phase(gtk::PropagationPhase::Capture);
    let t = taken.clone();
    finger.connect_drag_begin(move |_, _, _| t());
    scroller.add_controller(finger);
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let t = taken.clone();
    keys.connect_key_pressed(move |_, _, _, _| {
        t();
        gtk::glib::Propagation::Proceed
    });
    scroller.add_controller(keys);
    let bar = gtk::GestureClick::new();
    bar.set_propagation_phase(gtk::PropagationPhase::Capture);
    bar.connect_pressed(move |_, _, _, _| taken());
    scroller.vscrollbar().add_controller(bar);
}

/// Puts `scroller` where `at` was read, on a page drawn anew: once it's laid out, which on a slow computer takes a while, and for as
/// long as it settles, the page before it gone and the focus come to rest among it. It stops at the person's hand, and says when
/// it's `done`.
pub fn read_on(scroller: &gtk::ScrolledWindow, at: Reading, done: impl Fn() + 'static) {
    if at.down <= 0.0 {
        return done();
    }
    let theirs = std::rc::Rc::new(std::cell::Cell::new(false));
    {
        let theirs = theirs.clone();
        on_hand(scroller, move || theirs.set(true));
    }
    // Counted from its first layout, however long that took.
    let laid = std::cell::Cell::new(None::<std::time::Instant>);
    // Or it's all in view now, and never has anything to scroll: told by the frames that show it so. A clock would run on while a
    // slow computer hasn't drawn the page yet.
    let flat = std::cell::Cell::new(0u32);
    let (put, still) = (std::cell::Cell::new(None::<f64>), std::cell::Cell::new(0));
    scroller.add_tick_callback(move |scroller, _| {
        let a = scroller.vadjustment();
        let since = laid.get().map(|at| at.elapsed()).unwrap_or_default();
        let settled = still.get() > 10 && since > SETTLES;
        if theirs.get() || settled || since > HELD || flat.get() > FLAT {
            done();
            return gtk::glib::ControlFlow::Break;
        }
        // Not laid out yet: there's nothing to scroll.
        let room = a.upper() - a.page_size();
        if a.page_size() <= 0.0 || room <= 0.0 {
            flat.set(flat.get() + u32::from(a.page_size() > 0.0));
            return gtk::glib::ControlFlow::Continue;
        }
        laid.set(laid.get().or_else(|| Some(std::time::Instant::now())));
        let mut to = at.down;
        let here = at
            .card
            .as_ref()
            .filter(|(name, _)| once_named(scroller.upcast_ref()).contains(name));
        if let Some((name, top)) = here {
            named_under(scroller.upcast_ref(), &mut |w| {
                let it = w.widget_name() == name.as_str();
                if let Some(now) = top_in(w, scroller).filter(|_| it) {
                    to = a.value() + now - top;
                }
                it
            });
        }
        let to = to.clamp(0.0, room);
        let stood = (a.value() - to).abs() < 1.0 && put.get().is_some_and(|v| (v - to).abs() < 1.0);
        still.set(if stood { still.get() + 1 } else { 0 });
        a.set_value(to);
        put.set(Some(a.value()));
        gtk::glib::ControlFlow::Continue
    });
}

/// The longest it's held there, for a page that never comes to rest.
const HELD: std::time::Duration = std::time::Duration::from_secs(5);

/// The frames after which a page with nothing to scroll is taken as one that's all in view.
const FLAT: u32 = 300;

/// How long a page drawn anew is held at its reader's place at least: the shell takes the page before it away after 300 ms, and what
/// stands above can come to its height a moment later.
const SETTLES: std::time::Duration = std::time::Duration::from_millis(800);

/// Brings `w` into view once it's laid out, in whatever scrolls around it: what a press says stands where the person looks, and
/// not below the window's edge. What's in view already doesn't move.
pub fn into_view(w: &impl IsA<gtk::Widget>) {
    let w = w.as_ref().downgrade();
    // Laid out only once it's drawn: a wrapped line has its height then.
    gtk::glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || {
        let Some(w) = w.upgrade().filter(|w| w.is_mapped()) else {
            return;
        };
        let Some(scroller) = w
            .ancestor(gtk::ScrolledWindow::static_type())
            .and_downcast::<gtk::ScrolledWindow>()
        else {
            return;
        };
        let Some(top) = w.compute_point(&scroller, &gtk::graphene::Point::new(0.0, 0.0)) else {
            return;
        };
        let at = scroller.vadjustment();
        if let Some(to) = scrolled_to(
            at.value(),
            at.page_size(),
            f64::from(top.y()),
            f64::from(w.height()),
        ) {
            at.set_value(to);
        }
    });
}

/// Where to scroll from `at` so that something `height` tall, `top` below the view's own top, is seen whole, with a little room
/// under it: none when it is already. Taller than the view, its top is what's seen.
fn scrolled_to(at: f64, page: f64, top: f64, height: f64) -> Option<f64> {
    const ROOM: f64 = 16.0;
    let below = top + height + ROOM - page;
    if top < 0.0 {
        Some(at + top)
    } else if below > 0.0 {
        Some(at + below.min(top))
    } else {
        None
    }
}

/// The most a page's column takes on a wide window, the same on every app (kiff/tafs
/// `docs/parity.md`, "One layout on every app"): the iPad's and the Mac's caps. A page sets its
/// width only through `page_column`, never a number of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageColumn {
    /// Account and its pages, Devices, People, Alerts, Chrome, Needs you, Connect apps, a
    /// connection, Plan & usage.
    Reading = 720,
    /// Overview, an app's connections, and Choose a plan's cards side by side.
    List = 980,
    /// The recipe gallery.
    Gallery = 640,
    /// The Brief.
    Brief = 1100,
    /// Calendar.
    Calendar = 1180,
}

impl PageColumn {
    /// Its cap, in pixels.
    pub const fn width(self) -> i32 {
        self as i32
    }
}

/// The page's column: at most `column`'s width, centred in the pane, its own rows aligned left.
/// A pane narrower than the cap is unchanged. Put it in the page's scroller.
pub fn page_column<W: IsA<gtk::Widget>>(child: &W, column: PageColumn) -> adw::Clamp {
    let clamp = adw::Clamp::new();
    clamp.set_maximum_size(column.width());
    clamp.set_tightening_threshold(column.width());
    clamp.set_valign(gtk::Align::Start);
    clamp.set_child(Some(child));
    clamp
}

/// What stands over a draft's lines where it's signed: its job as KIFF quotes it, as large as a line and never in capitals; else
/// its name, as a card's small heading.
pub fn card_heading(h: &tafs_core::drafts::Heading) -> gtk::Label {
    let l = if h.quotes_job {
        text(&h.text, 14, 600, &["tafs-ink"])
    } else {
        eyebrow(&h.text, false)
    };
    l.set_widget_name("approval.card-heading");
    l
}

thread_local! {
    /// The folds somebody opened, by what's in them.
    static OPEN_FOLDS: std::cell::RefCell<std::collections::HashSet<String>> = Default::default();
}

/// A fold that stands as its person left it when its card is drawn again: a chat or a list read again while they read it doesn't
/// shut it. `key` names what's in it.
pub fn kept_fold(key: &str, label: &str) -> gtk::Expander {
    let e = gtk::Expander::new(Some(label));
    e.set_expanded(OPEN_FOLDS.with(|o| o.borrow().contains(key)));
    let key = key.to_string();
    e.connect_expanded_notify(move |e| {
        OPEN_FOLDS.with(|o| {
            if e.is_expanded() {
                o.borrow_mut().insert(key.clone());
            } else {
                o.borrow_mut().remove(&key);
            }
        });
    });
    e
}

/// A row of buttons that wraps (`WrapRow`).
pub fn wrap_row(spacing: u32) -> gtk::FlowBox {
    let f = gtk::FlowBox::new();
    f.set_selection_mode(gtk::SelectionMode::None);
    f.set_column_spacing(spacing);
    f.set_row_spacing(spacing);
    f.set_homogeneous(false);
    f.set_max_children_per_line(12);
    // Filling the row: a row that shrinks to its children misreads its height once they wrap.
    f.set_halign(gtk::Align::Fill);
    f.set_valign(gtk::Align::Start);
    f
}

/// One button more in a row that wraps. The row's own place around it takes no focus, so Tab goes from button to button. The place
/// rests and hides with its button: GTK asks the place alone where Tab goes next, and would stand still before one that rests.
pub fn in_row(row: &gtk::FlowBox, b: &impl IsA<gtk::Widget>) {
    row.insert(b, -1);
    if let Some(place) = b.parent() {
        place.set_focusable(false);
        place.add_css_class("tafs-place");
        for follows in ["sensitive", "visible"] {
            b.bind_property(follows, &place, follows)
                .sync_create()
                .build();
        }
    }
}

#[cfg(test)]
mod tests {
    /// Attack: a taf's page is drawn, the taf does its first job, and its Activity still says that nothing happened, since
    /// its lists were read once, with the page. Each is read when it's shown, and none of them only as it's made.
    /// Attack: a press is answered below the window's edge, and the button seems to do nothing.
    #[test]
    fn what_a_press_says_is_brought_into_view() {
        // In view already: nothing moves.
        assert_eq!(super::scrolled_to(100.0, 500.0, 200.0, 40.0), None);
        // Under the edge, by its height and a little room.
        assert_eq!(super::scrolled_to(100.0, 500.0, 500.0, 40.0), Some(156.0));
        // Over the top.
        assert_eq!(super::scrolled_to(100.0, 500.0, -30.0, 40.0), Some(70.0));
        // Taller than the view: its beginning.
        assert_eq!(super::scrolled_to(100.0, 500.0, 300.0, 900.0), Some(400.0));
    }

    #[test]
    fn what_a_taf_did_is_read_each_time_it_is_shown() {
        for (file, src, end) in [
            ("items", include_str!("items_panel.rs"), "pub fn panel_for("),
            ("work", include_str!("work_panel.rs"), "pub fn panel_for("),
            (
                "runs",
                include_str!("runs_panel.rs"),
                "pub fn retained_runs(",
            ),
            ("the list", include_str!("taf.rs"), "fn cloud_activity("),
        ] {
            let f = &src[src.find(end).unwrap()..];
            let f = &f[..f.find("\n}\n").unwrap()];
            assert!(
                f.contains("crate::widgets::read_when_shown(&root, move ||"),
                "{file}"
            );
        }
    }

    /// A monospaced line in Devanagari, Bengali, Arabic or any script a monospaced face pulls apart
    /// takes the plain face, as an eyebrow does: `written` gives every `tafs-mono` label the check,
    /// the style turns `.tafs-mono.ideographic` back to the plain face, and a label given the class
    /// by hand takes the check on the next line, unless it only ever holds code, a web address or
    /// a time (in Latin letters and digits in every language).
    #[test]
    fn a_monospaced_line_in_a_script_it_pulls_apart_takes_the_plain_face() {
        let this = include_str!("widgets.rs");
        let body =
            &this[this.find("pub fn written(").unwrap()..this.find("pub fn one_line(").unwrap()];
        assert!(
            body.contains(
                "if classes.contains(&\"tafs-mono\") {\n        plain_if_ideographic(&l, s);"
            ),
            "written checks a monospaced line's script"
        );
        let style = include_str!("style.rs");
        let plain = style
            .lines()
            .find(|l| l.contains(".tafs-eyebrow.ideographic"))
            .unwrap();
        assert!(
            plain.contains(".tafs-mono.ideographic") && plain.contains("font-family: inherit"),
            "{plain}"
        );
        let dir = format!("{}/src", env!("CARGO_MANIFEST_DIR"));
        // Labels that only ever hold code, a link or a time: (file, the label's name).
        let latin = [
            ("doors.rs", "code"),
            ("receipt_sheet.rs", "t"),
            ("record.rs", "time"),
            ("taf.rs", "time"),
        ];
        let mut seen = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            if !name.ends_with(".rs") || name == "widgets.rs" {
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap();
            let lines: Vec<&str> = code.lines().collect();
            for (i, line) in lines.iter().enumerate() {
                let Some(at) = line.find(".add_css_class(\"tafs-mono\")") else {
                    continue;
                };
                seen += 1;
                let label = line[..at].trim();
                if latin.contains(&(name.as_str(), label)) {
                    continue;
                }
                let next = lines.get(i + 1).copied().unwrap_or("");
                assert!(
                    next.contains(&format!("plain_if_ideographic(&{label}, ")),
                    "{name}:{}: {label} is monospaced with no script check",
                    i + 1
                );
            }
        }
        assert_eq!(
            seen,
            latin.len() + 3,
            "a monospaced label was added or removed: say whether it holds words"
        );
    }

    /// A taf's row draws its state's still bare, as the validated "Home, ten tafs" frame: the
    /// cut-out fills its square, never moves, has nothing behind it, and leads every taf row.
    #[test]
    fn a_tafs_row_draws_its_still_bare() {
        let this = include_str!("widgets.rs");
        let body =
            &this[this.find("pub fn taf_face(").unwrap()..this.find("fn with_rim(").unwrap()];
        let code: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(code.contains("Mascot::new(frame, frame, face)"));
        assert!(code.contains("set_motion(tafs_core::mascot_motion::Motion::Still)"));
        // The doors' rim goes round the still, a rounded square at 0.3 as `taf_avatar`'s and the
        // other apps' rims on the same row: the function ends by handing the still to it.
        assert!(
            code.trim_end().ends_with(
                "with_rim(mascot.upcast(), color_index, size, size as f64 * 0.3, rim)\n}"
            ),
            "taf_face ends in its doors' rim at the 0.3 corner"
        );
        for behind in ["add_css_class", "gtk::Box", "tafs-row-face", "set_overflow"] {
            assert!(!code.contains(behind), "{behind} behind the still");
        }
        assert!(!include_str!("style.rs").contains("tafs-row-face"));
        assert_eq!(
            include_str!("shell.rs")
                .matches("crate::widgets::taf_face(")
                .count(),
            2
        );
        assert_eq!(
            include_str!("overview.rs")
                .matches("crate::widgets::taf_face(")
                .count(),
            1
        );
    }

    /// What a person wrote or will send is drawn with `written`, never given the layout's mark, so
    /// a held draft reads as it would go: in knocks.rs, no `text(` takes a sender, a subject, a
    /// body, an attachment's name or a draft's words.
    #[test]
    fn what_a_person_wrote_is_drawn_as_written() {
        let code = std::fs::read_to_string(format!("{}/src/knocks.rs", env!("CARGO_MANIFEST_DIR")))
            .unwrap();
        let calls: Vec<String> = code
            .split("text(")
            .skip(1)
            .map(|rest| {
                rest.trim_start()
                    .split([',', ')'])
                    .next()
                    .unwrap_or("")
                    .to_string()
            })
            .collect();
        for written in [
            "&draft.subject",
            "&draft.text",
            "&lines.text",
            "&row.who()",
            "&view.who()",
            "&m.who()",
            "subject",
            "body",
            "name",
        ] {
            assert!(
                !calls.iter().any(|c| c == written),
                "knocks.rs draws {written} with text(): use written()"
            );
        }
        for kept in ["written(&draft.text", "written(&lines.text", "written(body"] {
            assert!(code.contains(kept), "{kept}");
        }
        // The held mail above Approve once: each value, the body and a file's label as they leave.
        let held =
            std::fs::read_to_string(format!("{}/src/needs_you.rs", env!("CARGO_MANIFEST_DIR")))
                .unwrap();
        let start = held.find("fn held_mail(").unwrap();
        let held_mail = &held[start..start + held[start..].find("\n}\n").unwrap()];
        for sent in ["sent(&value,", "sent(&mail.body,", "sent(&label, 13,"] {
            assert!(held_mail.contains(sent), "held_mail: {sent}");
        }
        for value in ["line(&value,", "line(&mail.body,", "line(&label, 13,"] {
            assert!(
                !held_mail.contains(value),
                "held_mail draws {value} in the layout's direction"
            );
        }
        assert!(held_mail.contains("written(words,"));
    }

    /// One layout on every app (kiff/tafs `docs/parity.md`): a page's column is set only through
    /// `page_column`, so no source but this one sets a page cap of its own, and each page uses it.
    #[test]
    fn every_page_column_comes_from_page_column() {
        use super::PageColumn;
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        // Not pages: Account's sheets, a taf's chat column (its running list in the thread's
        // place takes the same) and a file's preview keep their own.
        let not_pages = [
            "widgets.rs",
            "sheet.rs",
            "taf_chat.rs",
            "running_list.rs",
            "files.rs",
        ];
        let mut own = Vec::new();
        let mut pages = Vec::new();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            let src = std::fs::read_to_string(&path).unwrap();
            if !not_pages.contains(&name.as_str()) {
                for cap in ["720", "980", "640", "1100", "1180"] {
                    if src.contains(&format!("set_maximum_size({cap})")) {
                        own.push(name.clone());
                    }
                }
            }
            if name != "widgets.rs" && src.contains("page_column(") {
                pages.push(name);
            }
        }
        assert_eq!(own, Vec::<String>::new());
        pages.sort();
        assert_eq!(
            pages,
            [
                "account.rs",
                "alerts.rs",
                "brief.rs",
                "buying.rs",
                "calendar.rs",
                "chrome.rs",
                "connect.rs",
                "connections.rs",
                "devices.rs",
                "items_panel.rs",
                "kiff_account.rs",
                "language_picker.rs",
                "needs_you.rs",
                "overview.rs",
                "people.rs",
                "recipes.rs",
                "usage.rs"
            ]
        );
        assert_eq!(PageColumn::Reading.width(), 720);
        assert_eq!(PageColumn::List.width(), 980);
    }

    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_saved_file_is_the_persons_alone() {
        let dir = std::env::temp_dir().join(format!("tafs-private-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tafs-chats.txt");
        std::fs::write(&path, b"old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        super::write_private(&path, b"new").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod window_bar_tests {
    /// Every screen the app's window is given goes under its bar, so none is left with no way to close it by hand.
    #[test]
    fn every_screen_of_the_window_has_its_bar() {
        let main = include_str!("main.rs");
        let screens: Vec<&str> = main.split(".set_content(").skip(1).collect();
        assert!(screens.len() >= 2, "signed out and signed in");
        for screen in screens {
            assert!(
                screen.starts_with("Some(&widgets::windowed(")
                    || screen.starts_with("Some(&widgets::windowed_over("),
                "a screen with no bar: {}",
                screen.lines().next().unwrap_or_default()
            );
        }
    }

    /// Attack: the list stays open and stands at its top again, since the page wasn't laid out when its place was put back; or a new
    /// card above pushes what somebody reads out of sight; or the page is pulled back while they scroll.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn a_page_drawn_again_stands_at_the_card_somebody_read() {
        use gtk::prelude::*;
        let page = |cards: std::ops::Range<i32>| {
            let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
            for n in cards {
                let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
                card.set_widget_name(&format!("card.{n}"));
                card.set_size_request(200, 100);
                column.append(&card);
            }
            let s = gtk::ScrolledWindow::new();
            s.set_child(Some(&column));
            s
        };
        let window = gtk::Window::new();
        window.set_default_size(300, 400);
        let wait = |ms: u64| {
            let until = std::time::Instant::now() + std::time::Duration::from_millis(ms);
            while std::time::Instant::now() < until {
                gtk::glib::MainContext::default().iteration(false);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        // A slow computer lays a page out when it can: what's waited for is the thing itself.
        let until = |what: &str, is: &dyn Fn() -> bool| {
            let begun = std::time::Instant::now();
            while !is() {
                assert!(begun.elapsed().as_secs() < 20, "never: {what}");
                wait(5);
            }
        };
        let laid_out = |s: &gtk::ScrolledWindow| {
            let a = s.vadjustment();
            a.page_size() > 0.0 && a.upper() >= 2_800.0
        };
        let done = std::rc::Rc::new(std::cell::Cell::new(0));
        let put = |s: &gtk::ScrolledWindow, at: super::Reading| {
            let done = done.clone();
            super::read_on(s, at, move || done.set(done.get() + 1));
        };
        let first = page(0..30);
        window.set_child(Some(&first));
        window.present();
        until("the first page laid out", &|| laid_out(&first));
        first.vadjustment().set_value(1030.0);
        until("card 10 under the top", &|| {
            super::reading_at(&first).card == Some(("card.10".into(), -30.0))
        });
        let at = super::reading_at(&first);
        assert_eq!(at.down, 1030.0);
        // Two cards came in above: the same card stands at the same height.
        let second = page(-2..30);
        window.set_child(Some(&second));
        put(&second, at.clone());
        until("the second put back", &|| done.get() == 1);
        assert_eq!(second.vadjustment().value(), 1230.0);
        // The card is gone: as far down as it was.
        let third = page(11..40);
        window.set_child(Some(&third));
        put(&third, at.clone());
        until("the third put back", &|| done.get() == 2);
        assert_eq!(third.vadjustment().value(), 1030.0);
        // They scroll while it settles: it's theirs.
        let fourth = page(0..30);
        window.set_child(Some(&fourth));
        put(&fourth, at);
        until("the fourth begun", &|| {
            fourth.vadjustment().value() > 1000.0
        });
        // Moved by anything but a hand, it goes back; the wheel makes it theirs.
        fourth.vadjustment().set_value(0.0);
        until("the fourth put back", &|| {
            fourth.vadjustment().value() > 1000.0
        });
        let heard = fourth.observe_controllers();
        let mut turned = 0;
        for n in 0..heard.n_items() {
            let Some(c) = heard
                .item(n)
                .and_then(|c| c.downcast::<gtk::EventControllerScroll>().ok())
                .filter(|c| c.propagation_phase() == gtk::PropagationPhase::Capture)
            else {
                continue;
            };
            c.emit_by_name::<bool>("scroll", &[&0.0f64, &1.0f64]);
            turned += 1;
        }
        assert!(turned > 0, "nothing hears the wheel");
        fourth.vadjustment().set_value(300.0);
        until("the fourth let go", &|| done.get() == 3);
        assert_eq!(fourth.vadjustment().value(), 300.0);
        // Requests that nobody named, each with a part of one name: whoever reads the second stays at the second, and isn't put at
        // the first; also where only one of them has that part by then.
        let unnamed = |parts: &[bool]| {
            let column = gtk::Box::new(gtk::Orientation::Vertical, 0);
            for has in parts {
                let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
                card.set_size_request(200, 1_000);
                let part = gtk::Box::new(gtk::Orientation::Vertical, 0);
                part.set_size_request(200, 900);
                if *has {
                    part.set_widget_name("held.mail");
                }
                card.append(&part);
                column.append(&card);
            }
            let s = gtk::ScrolledWindow::new();
            s.set_child(Some(&column));
            s
        };
        let two = unnamed(&[true, true, false]);
        window.set_child(Some(&two));
        until("the two laid out", &|| laid_out(&two));
        two.vadjustment().set_value(1_200.0);
        wait(200);
        let second = super::reading_at(&two);
        assert_eq!((second.down, second.card.clone()), (1_200.0, None));
        for (n, parts) in [[true, true, false], [true, false, false]]
            .iter()
            .enumerate()
        {
            let again = unnamed(parts);
            window.set_child(Some(&again));
            put(&again, second.clone());
            until("the second request kept", &|| done.get() == 4 + n);
            assert_eq!(again.vadjustment().value(), 1_200.0);
        }
        // One that was the only one of its name then, and has a neighbour of the same name now: as far down as it was.
        let was = super::Reading {
            down: 1_200.0,
            card: Some(("held.mail".into(), -200.0)),
        };
        let again = unnamed(&[true, true, false]);
        window.set_child(Some(&again));
        put(&again, was);
        until("no neighbour taken for it", &|| done.get() == 6);
        assert_eq!(again.vadjustment().value(), 1_200.0);
        // As the shell draws it: a press at the top left the focus there, the page is changed in a stack, and the one before it goes
        // 300 ms later. GTK gives the focus to the new page's first button, and scrolls to it.
        let pressed = |s: &gtk::ScrolledWindow| {
            let column = s.child().and_then(|v| v.first_child()).unwrap();
            let b = gtk::Button::with_label("Set all aside");
            column.downcast::<gtk::Box>().unwrap().prepend(&b);
            b
        };
        let stack = gtk::Stack::new();
        stack.set_transition_type(gtk::StackTransitionType::Crossfade);
        stack.set_transition_duration(250);
        window.set_child(Some(&stack));
        let read = page(0..30);
        let b = pressed(&read);
        stack.add_child(&read);
        until("the stack's page laid out", &|| laid_out(&read));
        b.grab_focus();
        wait(200);
        read.vadjustment().set_value(1_500.0);
        wait(200);
        let at = super::reading_at(&read);
        assert_eq!(at.down, 1_500.0);
        let anew = page(0..30);
        pressed(&anew);
        stack.add_child(&anew);
        stack.set_visible_child(&anew);
        put(&anew, at);
        wait(300);
        stack.remove(&read);
        until("the stack's page put back", &|| done.get() == 7);
        wait(400);
        let focus = gtk::prelude::GtkWindowExt::focus(&window).map(|f| f.type_().name());
        assert_eq!(anew.vadjustment().value(), 1_500.0, "focus: {focus:?}");
        // A computer so busy that nothing is laid out for longer than the place is held: it's put back all the same.
        let slow = page(0..30);
        window.set_child(Some(&slow));
        let at = super::Reading {
            down: 1_030.0,
            card: Some(("card.10".into(), -30.0)),
        };
        put(&slow, at);
        std::thread::sleep(super::HELD + std::time::Duration::from_millis(300));
        until("the slow page put back", &|| done.get() == 8);
        assert_eq!(slow.vadjustment().value(), 1_030.0);
        // Something above comes to its height a moment later, as a picture does: the card stays where it's read.
        let grows = page(0..30);
        window.set_child(Some(&grows));
        let at = super::Reading {
            down: 1_030.0,
            card: Some(("card.10".into(), -30.0)),
        };
        put(&grows, at);
        until("the page that grows put back", &|| {
            grows.vadjustment().value() == 1_030.0
        });
        wait(400);
        let above = gtk::Box::new(gtk::Orientation::Vertical, 0);
        above.set_size_request(200, 200);
        let column = grows.child().and_then(|v| v.first_child()).unwrap();
        column.downcast::<gtk::Box>().unwrap().prepend(&above);
        until("the grown page put back", &|| done.get() == 9);
        assert_eq!(grows.vadjustment().value(), 1_230.0);
        // From the top there's nothing to put back.
        put(&page(0..30), super::reading_at(&page(0..30)));
        assert_eq!(done.get(), 10);
        window.destroy();
    }

    /// Attack: "Details" shuts by itself while somebody reads what they're about to sign, since the chat was read again.
    /// Attack: the list was scrolled down, and is drawn again with so little in it that all of it's in view: its place was waited
    /// for at every frame, for good.
    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn a_place_that_isnt_there_any_more_isnt_waited_for() {
        use gtk::prelude::*;
        let short = gtk::Box::new(gtk::Orientation::Vertical, 0);
        short.set_size_request(200, 100);
        let scroller = gtk::ScrolledWindow::new();
        scroller.set_child(Some(&short));
        let window = gtk::Window::new();
        window.set_default_size(300, 400);
        window.set_child(Some(&scroller));
        window.present();
        let done = std::rc::Rc::new(std::cell::Cell::new(false));
        let there = done.clone();
        super::read_on(&scroller, super::Reading::down(500.0), move || {
            there.set(true)
        });
        let begun = std::time::Instant::now();
        while !done.get() {
            assert!(begun.elapsed().as_secs() < 30, "it never ended");
            gtk::glib::MainContext::default().iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        window.close();
    }

    #[ignore = "takes GTK's main loop: cargo test -p tafs -- --ignored"]
    #[gtk::test]
    fn a_fold_stands_as_it_was_left_when_its_card_is_drawn_again() {
        let open = |key: &str| super::kept_fold(key, "Details").is_expanded();
        assert!(!open("a"));
        super::kept_fold("a", "Details").set_expanded(true);
        assert!(open("a") && !open("b"), "its own alone");
        super::kept_fold("a", "Details").set_expanded(false);
        assert!(!open("a"));
        // Every fold on a card is made so.
        for page in [include_str!("coach.rs"), include_str!("needs_you.rs")] {
            assert!(!page.contains("Expander::new(") && page.contains("widgets::kept_fold("));
        }
    }
}
