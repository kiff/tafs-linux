//! What a taf made and keeps up to date (`TafItemsPanel`, `TafItemViews.swift`), on its Activity:
//! one generic card each, the same for every kind, in tafs cloud's words and with every value's
//! `display` as served. Read as the session (`GET /v1/tafs/{id}/items`) a page at a time, with More
//! while tafs cloud has a next page. A 404 is no items, and nothing is drawn. The reading and the
//! card's parts are `tafs-core/src/taf_items.rs`.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use tafs_core::picture_size::{PREVIEW_BOX, THUMB_SIDE};
use tafs_core::taf_items::{
    self, Card, Item, ItemValue, Link, Page, Part, Preview, Product, Said, Step,
};
use tafs_core::words::WordBook;

use crate::widgets::{outline, panel, symbol, text, written};

/// Where a taf's items are read.
#[derive(Clone)]
pub enum ItemsSource {
    /// tafs cloud, as the session.
    Cloud {
        token: String,
        languages: Vec<&'static str>,
    },
    /// A screenshot's (`--items`): the first scenarios of tafs cloud's `items-fixtures.json`,
    /// never sent.
    File(std::path::PathBuf),
    None,
}

thread_local! {
    /// `--page taf-item:<taf>:<item>`: the item opened once it's drawn, for its screenshot.
    pub static OPEN_ITEM: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// How many of the fixture's scenarios a screenshot draws.
const SCREENSHOT_SCENARIOS: usize = 3;

struct Panel {
    w: Rc<WordBook>,
    id: String,
    source: ItemsSource,
    root: gtk::glib::WeakRef<gtk::Box>,
    items: RefCell<Vec<Item>>,
    next: RefCell<Option<String>>,
    loading: RefCell<bool>,
}

impl Panel {
    fn draw(self: &Rc<Self>) {
        let Some(root) = self.root.upgrade() else {
            return;
        };
        while let Some(c) = root.first_child() {
            root.remove(&c);
        }
        for item in self.items.borrow().iter() {
            let card = taf_items::card(item);
            let b = card_view(&card, &self.w, &self.source);
            root.append(&b);
            if OPEN_ITEM.with(|o| o.borrow().as_deref() == Some(item.id.as_str())) {
                OPEN_ITEM.with(|o| o.borrow_mut().take());
                opened(&card, &self.w, &self.source, &b);
            }
        }
        // A short or empty page that still has a next keeps More: the cursor decides, never a
        // count.
        if self.next.borrow().is_some() {
            let more = outline(&self.w.line("common.more").unwrap_or_default());
            more.set_hexpand(false);
            more.set_halign(gtk::Align::Start);
            more.set_sensitive(!*self.loading.borrow());
            let me = self.clone();
            more.connect_clicked(move |_| me.load(true));
            root.append(&more);
        }
    }

    /// Reads the first page, or with `more` the next. A failure keeps what's drawn.
    fn load(self: &Rc<Self>, more: bool) {
        if *self.loading.borrow() {
            return;
        }
        let cursor = if more {
            match self.next.borrow().clone() {
                Some(c) => Some(c),
                None => return,
            }
        } else {
            None
        };
        *self.loading.borrow_mut() = true;
        let me = self.clone();
        let (source, path) = (
            self.source.clone(),
            taf_items::path(&self.id, cursor.as_deref()),
        );
        gtk::glib::spawn_future_local(async move {
            let read = gtk::gio::spawn_blocking(move || -> Option<Page> {
                match &source {
                    ItemsSource::Cloud { token, languages } => {
                        let a = crate::kiff::taf_activity(token, languages, &path).ok()?;
                        taf_items::answer(a.status, &a.body)
                    }
                    ItemsSource::File(file) => {
                        let f: serde_json::Value =
                            serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
                        // tafs cloud's products example (`items-products.json`): its one item.
                        if f["served"].is_object() {
                            return Some(taf_items::page(
                                &serde_json::json!({ "items": [f["served"].clone()] }),
                            ));
                        }
                        let served: Vec<serde_json::Value> = f["scenarios"]
                            .as_array()?
                            .iter()
                            .take(SCREENSHOT_SCENARIOS)
                            .map(|s| s["served"].clone())
                            .collect();
                        Some(taf_items::page(&serde_json::json!({ "items": served })))
                    }
                    ItemsSource::None => None,
                }
            })
            .await
            .ok()
            .flatten();
            *me.loading.borrow_mut() = false;
            if let Some(page) = read {
                // More leaves out an item already drawn: one that changed between the reads
                // comes back on the next page.
                let now = if more {
                    taf_items::after(&me.items.borrow(), &page)
                } else {
                    page.items
                };
                *me.items.borrow_mut() = now;
                *me.next.borrow_mut() = page.next;
            }
            me.draw();
        });
    }
}

/// The items of the taf `id`, drawn once read; nothing until then, and nothing when it has none.
pub fn panel_for(w: Rc<WordBook>, id: String, source: ItemsSource) -> gtk::Box {
    let root = gtk::Box::new(gtk::Orientation::Vertical, 14);
    if matches!(source, ItemsSource::None) {
        return root;
    }
    let p = Rc::new(Panel {
        w,
        id,
        source,
        root: root.downgrade(),
        items: RefCell::new(vec![]),
        next: RefCell::new(None),
        loading: RefCell::new(false),
    });
    crate::widgets::read_when_shown(&root, move || p.load(false));
    root
}

/// A card, laid out by the fields its item fills (`taf_items::layout`, the typed items mockup's
/// frame 2): the whole card opens the item (frame 3). One that waits on the person is outlined.
/// Nothing on the card is a control of its own, so the card is one button.
fn card_view(card: &Card, w: &Rc<WordBook>, source: &ItemsSource) -> gtk::Button {
    let layout = taf_items::layout(card, false);
    let p = panel(false);
    p.set_spacing(8);
    if layout.outlined {
        p.add_css_class("tafs-item-waiting");
    }
    parts_into(&p, card, &layout, w, source);
    let b = gtk::Button::new();
    b.add_css_class("tafs-item-card");
    b.set_child(Some(&p));
    let (card, w, source) = (card.clone(), w.clone(), source.clone());
    b.connect_clicked(move |b| opened(&card, &w, &source, b));
    b
}

/// The item opened (frame 3): all of it, every fact, every step with its time, its links and its
/// source, in a sheet over the taf's page.
fn opened(card: &Card, w: &WordBook, source: &ItemsSource, parent: &impl IsA<gtk::Widget>) {
    let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
    column.set_margin_start(20);
    column.set_margin_end(20);
    column.set_margin_top(8);
    column.set_margin_bottom(16);
    column.set_widget_name("item.opened");
    parts_into(&column, card, &taf_items::layout(card, true), w, source);
    let clamp = crate::widgets::page_column(&column, crate::widgets::PageColumn::Gallery);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_child(Some(&clamp));
    scroller.set_vexpand(true);
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&gtk::Label::new(None)));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&scroller));
    crate::widgets::ground(&toolbar);
    let dialog = adw::Dialog::new();
    dialog.set_child(Some(&toolbar));
    dialog.set_content_width(560);
    dialog.set_content_height(720);
    dialog.set_title(&card.title.text);
    dialog.present(Some(parent));
}

/// Draws the layout's parts into `into`, in its order.
fn parts_into(
    into: &gtk::Box,
    card: &Card,
    layout: &taf_items::Layout,
    w: &WordBook,
    source: &ItemsSource,
) {
    let tone = tone_class(&card.tone);
    for part in &layout.parts {
        match part {
            Part::Head => {
                let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
                let icon = symbol(icon_name(&card.icon), 14);
                icon.add_css_class(tone);
                icon.set_valign(gtk::Align::Center);
                head.append(&icon);
                let kind = text(&card.kind_label.text, 12, 600, &["tafs-dim"]);
                kind.set_hexpand(true);
                head.append(&kind);
                if let Some(label) = &card.state_label {
                    let pill = text(label, 12, 600, &["tafs-item-pill", tone]);
                    pill.set_wrap(false);
                    pill.set_valign(gtk::Align::Center);
                    head.append(&pill);
                }
                into.append(&head);
            }
            Part::Title => into.append(&said(&card.title, 16, 600, "tafs-ink")),
            Part::Note => {
                if let Some(note) = &card.note {
                    into.append(&said(note, 13, 400, "tafs-dim"));
                }
            }
            Part::Headline => {
                if let Some(h) = &card.headline {
                    into.append(&headline_view(h));
                }
            }
            Part::Preview => {
                if let Some(preview) = &card.preview {
                    into.append(&preview_view(preview, w, source));
                }
            }
            Part::Progress => {
                if let Some(bar) = taf_items::progress(card) {
                    into.append(&progress_view(&bar));
                }
            }
            Part::Facts => into.append(&facts_view(&card.facts)),
            Part::Steps => {
                let steps = gtk::Box::new(gtk::Orientation::Vertical, 6);
                if let Some(line) = &card.steps_line {
                    steps.append(&text(line, 12, 600, &["tafs-dim"]));
                }
                for s in &card.steps {
                    steps.append(&step_row(s));
                }
                into.append(&steps);
            }
            Part::Links => {
                for l in &card.links {
                    into.append(&link_view(l));
                }
            }
            Part::Source => into.append(&text(&card.source, 12, 400, &["tafs-dim"])),
        }
    }
}

/// The headline, drawn large: its label small, its `display` under it as served.
fn headline_view(h: &ItemValue) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 2);
    b.append(&said(&h.label, 13, 400, "tafs-dim"));
    let d = written(&h.display, 26, 700, &["tafs-ink"]);
    if h.quoted() {
        b.append(&quotation(&d));
    } else {
        b.append(&d);
    }
    b
}

/// The steps folded into a bar, one segment each in its tone, and under it tafs cloud's
/// `steps_line` and the current step's words.
fn progress_view(bar: &taf_items::Progress) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let segments = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    segments.set_homogeneous(true);
    for tone in &bar.segments {
        let s = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        s.add_css_class("tafs-item-segment");
        s.add_css_class(dot_class(tone));
        segments.append(&s);
    }
    b.append(&segments);
    let words = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if let Some(line) = &bar.line {
        words.append(&text(line, 13, 400, &["tafs-dim"]));
    }
    if let Some(current) = &bar.current {
        if bar.line.is_some() {
            words.append(&text("·", 13, 400, &["tafs-dim"]));
        }
        let c = said(current, 13, 400, "tafs-dim");
        c.set_hexpand(true);
        words.append(&c);
    }
    if words.first_child().is_some() {
        b.append(&words);
    }
    b
}

/// The facts in two columns, in the served order: each label small over its `display`.
fn facts_view(facts: &[ItemValue]) -> gtk::Grid {
    let grid = gtk::Grid::new();
    grid.set_column_spacing(16);
    grid.set_row_spacing(8);
    grid.set_column_homogeneous(true);
    for (i, f) in facts.iter().enumerate() {
        let cell = gtk::Box::new(gtk::Orientation::Vertical, 2);
        cell.append(&said(&f.label, 12, 400, "tafs-dim"));
        let d = written(&f.display, 14, 400, &["tafs-ink"]);
        if f.quoted() {
            cell.append(&quotation(&d));
        } else {
            cell.append(&d);
        }
        grid.attach(&cell, (i % 2) as i32, (i / 2) as i32, 1, 1);
    }
    grid
}

/// A line as its words are: the taf's own plainly, someone else's (`them`) as a quotation.
fn said(line: &Said, size: u32, weight: u16, class: &str) -> gtk::Widget {
    let l = text(&line.text, size, weight, &[class]);
    if line.quoted() {
        quotation(&l).upcast()
    } else {
        l.upcast()
    }
}

/// A value's `display`, exactly as served: never given a mark, so the marks tafs cloud put inside
/// a date or an amount are the ones drawn.
fn display(s: &str, size: u32, weight: u16, class: &str) -> gtk::Label {
    let l = written(s, size, weight, &[class]);
    l.set_halign(gtk::Align::End);
    l.set_xalign(1.0);
    l
}

fn step_row(s: &Step) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("tafs-dot7");
    dot.add_css_class(dot_class(taf_items::drawn_tone(&s.state.tone)));
    dot.set_valign(gtk::Align::Center);
    row.append(&dot);
    let words = said(
        &Said {
            text: s.text.clone(),
            by: s.by.clone(),
        },
        13,
        400,
        "tafs-ink",
    );
    words.set_hexpand(true);
    row.append(&words);
    if let Some(at) = &s.at_display {
        row.append(&display(at, 12, 400, "tafs-dim"));
    }
    row
}

fn preview_view(preview: &Preview, w: &WordBook, source: &ItemsSource) -> gtk::Widget {
    match preview {
        Preview::Text(line) => said(line, 13, 400, "tafs-dim"),
        Preview::Table { columns, rows, by } => {
            let grid = gtk::Grid::new();
            grid.set_column_spacing(12);
            grid.set_row_spacing(4);
            grid.set_column_homogeneous(true);
            for (c, name) in columns.iter().enumerate() {
                grid.attach(&text(name, 12, 600, &["tafs-dim"]), c as i32, 0, 1, 1);
            }
            for (r, row) in rows.iter().enumerate() {
                for (c, cell) in row.iter().enumerate() {
                    grid.attach(
                        &text(cell, 13, 400, &["tafs-ink"]),
                        c as i32,
                        r as i32 + 1,
                        1,
                        1,
                    );
                }
            }
            if by == "them" {
                quotation(&grid).upcast()
            } else {
                grid.upcast()
            }
        }
        // The picture itself, read through tafs cloud's preview route as the session, at the
        // card's full width; its words stand for it while it loads, or when it doesn't.
        Preview::Picture { src, alt } => picture(src.clone(), alt, source).upcast(),
        Preview::Products { how, items } => {
            let list = gtk::Box::new(gtk::Orientation::Vertical, 8);
            for product in items {
                list.append(&product_view(product, w, source));
            }
            // How the picks were made: tafs cloud's one line, always there, under the cards.
            list.append(&text(&how.text, 12, 400, &["tafs-dim"]));
            list.upcast()
        }
        Preview::Unknown => gtk::Box::new(gtk::Orientation::Vertical, 0).upcast(),
    }
}

/// One product, as the mockup's frame 2 draws it: its picture, its rank, the shop's
/// title, the price as served ("from" when a choice changes it), the shop's earlier price as the
/// shop's words, and the shop. No Buy button: buying is the taf's offer in the chat.
fn product_view(product: &Product, w: &WordBook, source: &ItemsSource) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    row.add_css_class("tafs-product");
    if let Some((src, alt)) = &product.thumb {
        row.append(&thumb(src.clone(), alt, source));
    }
    let words = gtk::Box::new(gtk::Orientation::Vertical, 2);
    words.set_hexpand(true);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    if let Some(rank) = product.rank {
        let r = text(&format!("#{rank}"), 13, 700, &["tafs-blue"]);
        r.set_valign(gtk::Align::Start);
        head.append(&r);
    }
    let title = text(&product.title.text, 13, 600, &["tafs-ink"]);
    title.set_hexpand(true);
    title.set_xalign(0.0);
    head.append(&title);
    words.append(&head);
    let (price, was) = product.price_lines(|k, v| w.get(k, v).ok());
    words.append(&text(&price, 14, 700, &["tafs-ink"]));
    if let Some(was) = was {
        words.append(&text(&was, 12, 400, &["tafs-dim"]));
    }
    words.append(&text(&product.shop, 12, 400, &["tafs-dim"]));
    row.append(&words);
    row
}

/// A product's picture, read through tafs cloud as the session (`/v1/thumbs/`, never a shop's
/// address): nothing while it loads or when it doesn't, so no grey square stands in for it. Its
/// words name it to a screen reader.
fn thumb(src: String, alt: &str, source: &ItemsSource) -> gtk::Picture {
    let picture = gtk::Picture::new();
    picture.set_size_request(THUMB_SIDE as i32, THUMB_SIDE as i32);
    picture.set_can_shrink(true);
    picture.set_content_fit(gtk::ContentFit::Contain);
    picture.set_valign(gtk::Align::Start);
    picture.set_alternative_text(Some(alt));
    picture.set_visible(false);
    let ItemsSource::Cloud { token, languages } = source.clone() else {
        return picture;
    };
    if !taf_items::thumb_path(&src) {
        return picture;
    }
    let p = picture.clone();
    gtk::glib::spawn_future_local(async move {
        // Read and decoded off the main loop, at the size it's shown (`pictures::decode`).
        let pixels = gtk::gio::spawn_blocking(move || {
            crate::kiff::cloud(&token, &languages, &src)
                .ok()
                .filter(|a| a.status == 200)
                .and_then(|a| crate::pictures::decode(&a.body, THUMB_SIDE, THUMB_SIDE))
        })
        .await
        .ok()
        .flatten();
        if let Some(pixels) = pixels {
            p.set_paintable(Some(&pixels.texture()));
            p.set_visible(true);
        }
    });
    picture
}

/// A picture preview: its words, with the picture's icon, until tafs cloud's bytes are read, then
/// the picture alone, named by its words to a screen reader. Only a path `preview_path` allows is
/// read, and only as the session.
fn picture(src: String, alt: &str, source: &ItemsSource) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let words = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let icon = symbol(icon_name("image"), 13);
    icon.add_css_class("tafs-dim");
    words.append(&icon);
    words.append(&text(alt, 13, 400, &["tafs-dim"]));
    b.append(&words);
    let ItemsSource::Cloud { token, languages } = source.clone() else {
        return b;
    };
    if !taf_items::preview_path(&src) {
        return b;
    }
    let p = gtk::Picture::new();
    p.set_can_shrink(true);
    p.set_content_fit(gtk::ContentFit::Contain);
    p.set_alternative_text(Some(alt));
    p.set_size_request(-1, PREVIEW_BOX.1 as i32);
    p.add_css_class("tafs-item-picture");
    let (holder, words) = (b.clone(), words.clone());
    gtk::glib::spawn_future_local(async move {
        // Read and decoded off the main loop, at the size it's shown (`pictures::decode`).
        let pixels = gtk::gio::spawn_blocking(move || {
            // tafs cloud answers where the picture is for a minute; it's read there bare, with no
            // session (`kiff::download_at_most`), so the bearer only ever goes to tafs cloud, and
            // at most the picture's own cap, never a sent file's.
            let answer = crate::kiff::cloud(&token, &languages, &src)
                .ok()
                .filter(|a| a.status == 200)?;
            let url = taf_items::preview_url(&answer.body)?;
            crate::kiff::download_at_most(&url, taf_items::preview_most_bytes())
                .ok()
                .filter(|a| a.status == 200)
                .and_then(|a| crate::pictures::decode(&a.body, PREVIEW_BOX.0, PREVIEW_BOX.1))
        })
        .await
        .ok()
        .flatten();
        if let Some(pixels) = pixels {
            p.set_paintable(Some(&pixels.texture()));
            holder.remove(&words);
            holder.append(&p);
        }
    });
    b
}

/// A link: https to the host the item names opens, with the host as its tip; anything else is
/// text and never opens.
fn link_view(link: &Link) -> gtk::Widget {
    // What opens is the address as it was checked, never the served string.
    let Some(url) = taf_items::opened(link) else {
        return text(&link.text, 13, 400, &["tafs-dim"]).upcast();
    };
    let b = gtk::Button::new();
    b.set_child(Some(&text(&link.text, 13, 500, &["tafs-blue"])));
    b.add_css_class("tafs-plain");
    b.set_halign(gtk::Align::Start);
    b.set_tooltip_text(Some(&link.host));
    let url = url.to_string();
    b.connect_clicked(move |b| {
        let window = b.root().and_downcast::<gtk::Window>();
        gtk::UriLauncher::new(&url).launch(window.as_ref(), gtk::gio::Cancellable::NONE, |_| {});
    });
    b.upcast()
}

/// Someone else's words, set apart by a bar at the start, in italics.
fn quotation<W: IsA<gtk::Widget>>(content: &W) -> gtk::Box {
    let b = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bar.add_css_class("tafs-quote-bar");
    b.append(&bar);
    content.add_css_class("tafs-quoted");
    b.append(content);
    b
}

/// The contract's tones as the app's colours, as the Mac's; dim for any other.
fn tone_class(tone: &str) -> &'static str {
    match tone {
        "done" => "tafs-ok",
        "waiting_on_you" => "tafs-amber-text",
        "in_progress" => "tafs-blue",
        "failed" => "tafs-no",
        _ => "tafs-dim",
    }
}

/// A step's dot, filled in its tone.
fn dot_class(tone: &str) -> &'static str {
    match tone {
        "done" => "dot-ok",
        "waiting_on_you" => "dot-amber",
        "in_progress" => "dot-blue",
        "failed" => "dot-no",
        _ => "dot-dim",
    }
}

/// The contract's icons as the app's own symbols where it has one, else the desktop's; the
/// generic one where neither has a match, as for an icon the contract doesn't name.
fn icon_name(icon: &str) -> &'static str {
    match icon {
        "receipt" => "emblem-documents-symbolic",
        "plane" => "airplane-mode-symbolic",
        "calendar" => "tafs-calendar-symbolic",
        "clock" => "tafs-clock-symbolic",
        "document" => "x-office-document-symbolic",
        "signature" => "document-edit-symbolic",
        "person" => "avatar-default-symbolic",
        "people" => "system-users-symbolic",
        "chat" => "tafs-bubble-symbolic",
        "mail" => "mail-unread-symbolic",
        "phone" => "call-start-symbolic",
        "chart" => "tafs-chart-bar-symbolic",
        "image" => "image-x-generic-symbolic",
        "money" => "tafs-creditcard-symbolic",
        "box" => "package-x-generic-symbolic",
        "pin" => "mark-location-symbolic",
        "star" => "starred-symbolic",
        "bell" => "tafs-bell-symbolic",
        "check" => "tafs-checkmark-symbolic",
        "flag" => "emoji-flags-symbolic",
        "link" => "insert-link-symbolic",
        "folder" => "folder-symbolic",
        _ => "tafs-list-symbolic",
    }
}

#[cfg(test)]
mod tests {
    /// The card and the opened item are drawn from `taf_items::layout` alone, the card face and
    /// the opened item each with its own; the app chooses no cut of the facts and never reorders
    /// the items, which come in tafs cloud's order.
    #[test]
    fn the_card_and_the_opened_item_are_drawn_from_the_layout_alone() {
        let src = include_str!("items_panel.rs");
        let code: String = src
            .split("#[cfg(test)]")
            .next()
            .unwrap()
            .lines()
            .map(|l| l.split("//").next().unwrap_or_default())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(code.contains("let layout = taf_items::layout(card, false);"));
        assert!(code.contains("parts_into(&p, card, &layout, w, source);"));
        assert!(
            code.contains("parts_into(&column, card, &taf_items::layout(card, true), w, source);")
        );
        assert!(code.contains("if layout.outlined {"));
        assert_eq!(code.matches("parts_into(").count(), 3, "one fn, two calls");
        // A picture: the bearer goes to tafs cloud's preview path only, and its bytes are read
        // bare where tafs cloud's answer says (`kiff::download` takes no session).
        let picture = &code[code.find("fn picture(").unwrap()..];
        let picture = &picture[..picture.find("\n}\n").unwrap()];
        assert!(picture.contains("if !taf_items::preview_path(&src) {"));
        assert!(picture.contains("crate::kiff::cloud(&token, &languages, &src)"));
        assert!(picture.contains("let url = taf_items::preview_url(&answer.body)?;"));
        // The picture's own cap, from the shared vector; a plant that reads it with a sent file's
        // cap (`download(&url)`, `READ_AT_MOST`) fails here.
        assert!(picture
            .contains("crate::kiff::download_at_most(&url, taf_items::preview_most_bytes())"));
        assert!(!picture.contains("crate::kiff::download(&url)"));
        assert!(!picture.contains("READ_AT_MOST"));
        assert_eq!(
            picture.matches("&token").count(),
            1,
            "the bearer goes once, to tafs cloud"
        );
        assert_eq!(picture.matches("crate::kiff::").count(), 2);
        let kiff = include_str!("kiff.rs");
        let file = &kiff[kiff.find("pub fn download(url: &str)").unwrap()..];
        let file = &file[..file.find("\n}\n").unwrap()];
        assert!(file.contains("download_at_most(url, tafs_core::attach::READ_AT_MOST)"));
        let download = &kiff[kiff
            .find("pub fn download_at_most(url: &str, most: u64)")
            .unwrap()..];
        let download = &download[..download.find("\n}\n").unwrap()];
        // An answer that says it's longer isn't read; one that turns out longer stops at the cap.
        assert!(download.contains("if said.is_some_and(|n| n > most) {"));
        assert!(download.contains("tafs_core::attach::read_at_most(response.into_reader(), most)"));
        assert!(download.contains("if !tafs_core::attach::storage_address(url) {"));
        assert!(download.contains(".redirects(0)"));
        for never in ["Authorization", "token", "Cookie"] {
            assert!(!download.contains(never), "{never} in the bare read");
        }
        // Both pictures are decoded off the main loop at the size they're shown, never whole.
        let thumb = &code[code.find("fn thumb(").unwrap()..];
        let thumb = &thumb[..thumb.find("\n}\n").unwrap()];
        for (body, call) in [
            (
                thumb,
                "crate::pictures::decode(&a.body, THUMB_SIDE, THUMB_SIDE)",
            ),
            (
                picture,
                "crate::pictures::decode(&a.body, PREVIEW_BOX.0, PREVIEW_BOX.1)",
            ),
        ] {
            let blocking = body.find("gtk::gio::spawn_blocking(move || {").unwrap();
            let decoded = body.find(call).unwrap();
            let drawn = body
                .find("p.set_paintable(Some(&pixels.texture()));")
                .unwrap();
            assert!(
                blocking < decoded && decoded < body.find(".await").unwrap() && decoded < drawn
            );
            assert!(!body.contains("Texture::from_bytes"));
        }
        assert!(!code.contains("Texture::from_bytes"));
        for never in [".facts.iter().take(", ".sort", "facts[..", ".truncate("] {
            assert!(!code.contains(never), "{never}");
        }
    }
}
