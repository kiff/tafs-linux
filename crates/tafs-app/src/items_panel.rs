//! What a taf made and keeps up to date (`TafItemsPanel`, `TafItemViews.swift`), on its Activity:
//! one generic card each, the same for every kind, in tafs cloud's words and with every value's
//! `display` as served. Read as the session (`GET /v1/tafs/{id}/items`) a page at a time, with More
//! while tafs cloud has a next page. A 404 is no items, and nothing is drawn. The reading and the
//! card's parts are `tafs-core/src/taf_items.rs`.

use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;
use tafs_core::taf_items::{self, Card, Item, ItemValue, Link, Page, Preview, Product, Said, Step};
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
            root.append(&card_view(&taf_items::card(item), &self.w, &self.source));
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
    p.load(false);
    root
}

/// The generic card, in the Mac's order: the head (icon, kind, state pill), the title, the note,
/// the headline, the facts, the preview, the steps, the links, and the source line last.
fn card_view(card: &Card, w: &WordBook, source: &ItemsSource) -> gtk::Box {
    let p = panel(false);
    p.set_spacing(8);
    let tone = tone_class(&card.tone);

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
    p.append(&head);

    p.append(&said(&card.title, 16, 600, "tafs-ink"));
    if let Some(note) = &card.note {
        p.append(&said(note, 13, 400, "tafs-dim"));
    }
    if let Some(h) = &card.headline {
        p.append(&value_row(h, 18, 700));
    }
    for f in &card.facts {
        p.append(&value_row(f, 13, 400));
    }
    if let Some(preview) = &card.preview {
        p.append(&preview_view(preview, w, source));
    }
    if !card.steps.is_empty() {
        let steps = gtk::Box::new(gtk::Orientation::Vertical, 6);
        if let Some(line) = &card.steps_line {
            steps.append(&text(line, 12, 600, &["tafs-dim"]));
        }
        for s in &card.steps {
            steps.append(&step_row(s));
        }
        p.append(&steps);
    }
    for l in &card.links {
        p.append(&link_view(l));
    }
    p.append(&text(&card.source, 12, 400, &["tafs-dim"]));
    p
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

/// A labelled value: the label at the start, the display at the end, as a quotation when the taf
/// quoted it.
fn value_row(v: &ItemValue, size: u32, weight: u16) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let label = said(&v.label, 13, 400, "tafs-dim");
    label.set_hexpand(true);
    row.append(&label);
    let d = display(&v.display, size, weight, "tafs-ink");
    if v.quoted() {
        row.append(&quotation(&d));
    } else {
        row.append(&d);
    }
    row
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
        // The picture's bytes come through tafs cloud's preview route; until it's read here, its
        // words stand for it.
        Preview::Picture { alt, .. } => {
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let icon = symbol(icon_name("image"), 13);
            icon.add_css_class("tafs-dim");
            row.append(&icon);
            row.append(&text(alt, 13, 400, &["tafs-dim"]));
            row.upcast()
        }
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
    picture.set_size_request(64, 64);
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
        let bytes = gtk::gio::spawn_blocking(move || {
            crate::kiff::cloud(&token, &languages, &src)
                .ok()
                .filter(|a| a.status == 200)
                .map(|a| a.body)
        })
        .await
        .ok()
        .flatten();
        if let Some(t) =
            bytes.and_then(|b| gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(b)).ok())
        {
            p.set_paintable(Some(&t));
            p.set_visible(true);
        }
    });
    picture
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
