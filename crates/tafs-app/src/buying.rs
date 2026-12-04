//! Account › Buying (docs/buying.md), as tafs cloud's `GET` and `PUT /v1/me/buying` keep it: who
//! orders are in the name of and the email shops write to, 1 to 5 delivery addresses, what
//! invoices say (a company's with its VAT number), and where the shop's documents go. Only for
//! whoever manages billing: anyone else reads why, and no form. Checked here as tafs cloud checks
//! it before anything is sent (`tafs_core::buying::check`), each refusal in the app's words. A
//! change drafted on an older version is refused (409 `stale`): the form is read again as it
//! stands, and says so. The rules are `tafs-core/src/buying.rs`.

use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;

use gtk::prelude::*;
use tafs_core::buying::{
    has_hidden, Address, Documents, Invoice, Kept, Profile, Sent, DELIVER_TO_MAX, PATH,
};
use tafs_core::words::WordBook;

use crate::widgets::{outline, primary, symbol, text};

/// Where Buying reads and sends, signed in with KIFF.
#[derive(Clone)]
pub enum BuyingSource {
    Cloud {
        token: String,
        languages: Vec<&'static str>,
        /// KIFF's `billing.manage`.
        manages_billing: bool,
        /// KIFF's `account_kind` is `company`.
        company: bool,
        /// The account's tafs at tafs cloud, by id and name, for documents handed to another taf.
        tafs: Vec<(String, String)>,
    },
    None,
}

/// A line to say once the form is read again, and whether it says no.
type Say = Option<(String, bool)>;
type Reader = Rc<dyn Fn(Say)>;
type Again = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

/// One address's fields.
struct AddressFields {
    panel: gtk::Box,
    name: gtk::Entry,
    line1: gtk::Entry,
    line2: gtk::Entry,
    postal: gtk::Entry,
    city: gtk::Entry,
    region: gtk::Entry,
    country: gtk::Entry,
}

fn field(w: &WordBook, key: &str) -> (gtk::Box, gtk::Entry) {
    let label = w.line(key).unwrap_or_default();
    let b = gtk::Box::new(gtk::Orientation::Vertical, 4);
    b.append(&text(&label, 13, 600, &["tafs-soft"]));
    let e = gtk::Entry::new();
    e.update_property(&[gtk::accessible::Property::Label(&label)]);
    b.append(&e);
    (b, e)
}

fn optional(s: String) -> Option<String> {
    (!s.trim().is_empty()).then_some(s)
}

impl AddressFields {
    fn new(w: &WordBook, a: Option<&Address>) -> AddressFields {
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let entry = |key: &str, value: Option<&str>| {
            let (b, e) = field(w, key);
            e.set_text(value.unwrap_or_default());
            panel.append(&b);
            e
        };
        let name = entry("buying.address_name", a.and_then(|a| a.name.as_deref()));
        let line1 = entry("buying.address_line1", a.map(|a| a.line1.as_str()));
        let line2 = entry("buying.address_line2", a.and_then(|a| a.line2.as_deref()));
        let postal = entry(
            "buying.address_postal_code",
            a.map(|a| a.postal_code.as_str()),
        );
        let city = entry("buying.address_city", a.map(|a| a.city.as_str()));
        let region = entry("buying.address_region", a.and_then(|a| a.region.as_deref()));
        let country = entry("buying.address_country", a.map(|a| a.country.as_str()));
        country.set_max_length(2);
        AddressFields {
            panel,
            name,
            line1,
            line2,
            postal,
            city,
            region,
            country,
        }
    }

    fn entries(&self) -> [&gtk::Entry; 7] {
        [
            &self.name,
            &self.line1,
            &self.line2,
            &self.postal,
            &self.city,
            &self.region,
            &self.country,
        ]
    }

    fn blank(&self) -> bool {
        self.entries().iter().all(|e| e.text().trim().is_empty())
    }

    fn address(&self) -> Address {
        Address {
            name: optional(self.name.text().into()),
            line1: self.line1.text().into(),
            line2: optional(self.line2.text().into()),
            postal_code: self.postal.text().into(),
            city: self.city.text().into(),
            region: optional(self.region.text().into()),
            country: self.country.text().trim().to_uppercase(),
        }
    }
}

/// The form, as drawn from the profile kept.
struct Form {
    version: u64,
    buyer_name: gtk::Entry,
    buyer_email: gtk::Entry,
    buyer_phone: gtk::Entry,
    deliver_to: RefCell<Vec<AddressFields>>,
    invoice_name: gtk::Entry,
    invoice_same: gtk::CheckButton,
    invoice_address: AddressFields,
    invoice_vat: gtk::Entry,
    documents: gtk::DropDown,
    connection: gtk::Entry,
    folder: gtk::Entry,
    taf: gtk::DropDown,
}

const KINDS: [&str; 4] = Documents::KINDS;

impl Form {
    fn drafted(&self, company: bool, tafs: &[(String, String)]) -> Profile {
        let to: Vec<Address> = self
            .deliver_to
            .borrow()
            .iter()
            .map(AddressFields::address)
            .collect();
        let same = self.invoice_same.is_active();
        let blank = self.invoice_name.text().trim().is_empty()
            && self.invoice_vat.text().trim().is_empty()
            && (same || self.invoice_address.blank());
        let invoice = (company || !blank).then(|| Invoice {
            name: self.invoice_name.text().into(),
            address: match to.first() {
                Some(first) if same => first.clone(),
                _ => self.invoice_address.address(),
            },
            vat_number: optional(self.invoice_vat.text().trim().to_uppercase()),
        });
        let documents_to = match KINDS.get(self.documents.selected() as usize) {
            Some(&"drive") => Documents::Drive {
                connection: self.connection.text().into(),
                folder: self.folder.text().into(),
            },
            Some(&"accounting") => Documents::Accounting {
                connection: self.connection.text().into(),
            },
            Some(&"taf") => Documents::Taf {
                taf: tafs
                    .get(self.taf.selected() as usize)
                    .map(|t| t.0.clone())
                    .unwrap_or_default(),
            },
            _ => Documents::Files,
        };
        Profile {
            buyer_name: self.buyer_name.text().into(),
            buyer_email: self.buyer_email.text().trim().to_string(),
            buyer_phone: optional(self.buyer_phone.text().replace(' ', "")),
            deliver_to: to,
            invoice,
            documents_to,
        }
    }

    fn typed(&self) -> Vec<String> {
        let mut all: Vec<String> = [
            &self.buyer_name,
            &self.buyer_email,
            &self.buyer_phone,
            &self.invoice_name,
            &self.invoice_vat,
            &self.connection,
            &self.folder,
        ]
        .iter()
        .map(|e| e.text().to_string())
        .collect();
        for a in self.deliver_to.borrow().iter() {
            all.extend(a.entries().iter().map(|e| e.text().to_string()));
        }
        all.extend(
            self.invoice_address
                .entries()
                .iter()
                .map(|e| e.text().to_string()),
        );
        all
    }
}

fn section(title: &str, help: Option<&str>) -> gtk::Box {
    let s = gtk::Box::new(gtk::Orientation::Vertical, 10);
    s.set_margin_top(12);
    let head = text(title, 17, 600, &["tafs-ink"]);
    head.set_accessible_role(gtk::AccessibleRole::Heading);
    s.append(&head);
    if let Some(help) = help {
        s.append(&text(help, 13, 400, &["tafs-dim"]));
    }
    s
}

pub fn page(w: Rc<WordBook>, source: BuyingSource, back: Rc<dyn Fn()>) -> gtk::Widget {
    let l = |k: &str| w.line(k).unwrap_or_default();
    let column = gtk::Box::new(gtk::Orientation::Vertical, 10);
    column.set_margin_start(16);
    column.set_margin_end(16);
    column.set_margin_top(12);
    column.set_margin_bottom(24);
    let back_button = gtk::Button::new();
    back_button.set_child(Some(&symbol("go-previous-symbolic", 20)));
    back_button.add_css_class("tafs-round-back");
    back_button.set_halign(gtk::Align::Start);
    back_button.set_tooltip_text(Some(&l("settings.title")));
    back_button.update_property(&[gtk::accessible::Property::Label(&l("settings.title"))]);
    back_button.connect_clicked(move |_| back());
    column.append(&back_button);
    column.append(&text(&l("buying.title"), 34, 700, &["tafs-ink"]));
    column.append(&text(&l("buying.intro"), 14, 400, &["tafs-soft"]));
    column.append(&text(&l("buying.who"), 13, 400, &["tafs-dim"]));
    let said = text("", 14, 400, &["tafs-no"]);
    said.set_visible(false);
    said.set_widget_name("buying-said");
    column.append(&said);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 10);
    column.append(&body);
    let scroller = gtk::ScrolledWindow::new();
    scroller.set_hscrollbar_policy(gtk::PolicyType::Never);
    scroller.set_vexpand(true);
    scroller.set_child(Some(&crate::widgets::page_column(
        &column,
        crate::widgets::PageColumn::Reading,
    )));

    let BuyingSource::Cloud {
        token,
        languages,
        manages_billing: true,
        company,
        tafs,
    } = source
    else {
        return scroller.upcast();
    };

    let show: Rc<dyn Fn(Option<String>, bool)> = {
        let said = said.clone();
        Rc::new(move |line: Option<String>, no: bool| {
            said.set_text(line.as_deref().unwrap_or_default());
            said.set_visible(line.is_some());
            if no {
                said.remove_css_class("tafs-ok");
                said.add_css_class("tafs-no");
            } else {
                said.remove_css_class("tafs-no");
                said.add_css_class("tafs-ok");
            }
        })
    };
    let load: Rc<RefCell<Option<Reader>>> = Rc::new(RefCell::new(None));
    let busy = Rc::new(std::cell::Cell::new(false));
    let draw: Rc<dyn Fn(Kept)> = {
        let (w, body, token, languages, tafs, show, load, busy) = (
            w.clone(),
            body.clone(),
            token.clone(),
            languages.clone(),
            tafs.clone(),
            show.clone(),
            load.clone(),
            busy.clone(),
        );
        Rc::new(move |kept: Kept| {
            while let Some(c) = body.first_child() {
                body.remove(&c);
            }
            let l = |k: &str| w.line(k).unwrap_or_default();
            let p = kept.profile.as_ref();

            let buyer = section(&l("buying.buyer_title"), None);
            let (b, buyer_name) = field(&w, "buying.buyer_name");
            buyer_name.set_text(p.map(|p| p.buyer_name.as_str()).unwrap_or_default());
            buyer.append(&b);
            let (b, buyer_email) = field(&w, "buying.buyer_email");
            buyer_email.set_text(p.map(|p| p.buyer_email.as_str()).unwrap_or_default());
            buyer_email.set_input_purpose(gtk::InputPurpose::Email);
            b.append(&text(&l("buying.buyer_email_help"), 12, 400, &["tafs-dim"]));
            buyer.append(&b);
            let (b, buyer_phone) = field(&w, "buying.buyer_phone");
            buyer_phone.set_text(p.and_then(|p| p.buyer_phone.as_deref()).unwrap_or_default());
            buyer_phone.set_input_purpose(gtk::InputPurpose::Phone);
            b.append(&text(&l("buying.buyer_phone_help"), 12, 400, &["tafs-dim"]));
            buyer.append(&b);
            body.append(&buyer);

            let deliver = section(&l("buying.deliver_title"), Some(&l("buying.deliver_help")));
            let addresses = gtk::Box::new(gtk::Orientation::Vertical, 16);
            deliver.append(&addresses);
            let add = outline(&l("buying.add_address"));
            add.set_halign(gtk::Align::Start);
            deliver.append(&add);
            body.append(&deliver);

            let invoice = section(
                &l("buying.invoice_title"),
                Some(&l(if company {
                    "buying.invoice_help_company"
                } else {
                    "buying.invoice_help_person"
                })),
            );
            let inv = p.and_then(|p| p.invoice.as_ref());
            let (b, invoice_name) = field(&w, "buying.invoice_name");
            invoice_name.set_text(inv.map(|i| i.name.as_str()).unwrap_or_default());
            invoice.append(&b);
            let invoice_same = gtk::CheckButton::with_label(&l("buying.invoice_same_address"));
            let same =
                inv.is_none() || p.and_then(|p| p.deliver_to.first()) == inv.map(|i| &i.address);
            invoice_same.set_active(same);
            invoice.append(&invoice_same);
            let invoice_address = AddressFields::new(&w, inv.filter(|_| !same).map(|i| &i.address));
            invoice_address.panel.set_visible(!same);
            invoice.append(&invoice_address.panel);
            {
                let panel = invoice_address.panel.clone();
                invoice_same.connect_toggled(move |c| panel.set_visible(!c.is_active()));
            }
            let (b, invoice_vat) = field(&w, "buying.invoice_vat");
            invoice_vat.set_text(
                inv.and_then(|i| i.vat_number.as_deref())
                    .unwrap_or_default(),
            );
            invoice.append(&b);
            body.append(&invoice);

            let docs = section(
                &l("buying.documents_title"),
                Some(&l("buying.documents_help")),
            );
            let kinds: Vec<String> = KINDS
                .iter()
                .map(|k| l(&format!("buying.documents_{k}")))
                .collect();
            let documents =
                gtk::DropDown::from_strings(&kinds.iter().map(String::as_str).collect::<Vec<_>>());
            documents.update_property(&[gtk::accessible::Property::Label(&l(
                "buying.documents_title",
            ))]);
            let place = p.map(|p| p.documents_to.clone()).unwrap_or(if company {
                Documents::Drive {
                    connection: String::new(),
                    folder: String::new(),
                }
            } else {
                Documents::Files
            });
            documents
                .set_selected(KINDS.iter().position(|k| *k == place.kind()).unwrap_or(0) as u32);
            docs.append(&documents);
            let (connection_box, connection) = field(&w, "buying.documents_connection");
            let (folder_box, folder) = field(&w, "buying.documents_folder");
            match &place {
                Documents::Drive {
                    connection: c,
                    folder: f,
                } => {
                    connection.set_text(c);
                    folder.set_text(f);
                }
                Documents::Accounting { connection: c } => connection.set_text(c),
                _ => {}
            }
            docs.append(&connection_box);
            docs.append(&folder_box);
            let taf_box = gtk::Box::new(gtk::Orientation::Vertical, 4);
            taf_box.append(&text(
                &l("buying.documents_which_taf"),
                13,
                600,
                &["tafs-soft"],
            ));
            let names: Vec<&str> = tafs.iter().map(|t| t.1.as_str()).collect();
            let taf = gtk::DropDown::from_strings(&names);
            taf.update_property(&[gtk::accessible::Property::Label(&l(
                "buying.documents_which_taf",
            ))]);
            if let Documents::Taf { taf: id } = &place {
                if let Some(i) = tafs.iter().position(|t| &t.0 == id) {
                    taf.set_selected(i as u32);
                }
            }
            taf_box.append(&taf);
            docs.append(&taf_box);
            let shown = {
                let (connection_box, folder_box, taf_box) =
                    (connection_box.clone(), folder_box.clone(), taf_box.clone());
                move |d: &gtk::DropDown| {
                    let kind = KINDS.get(d.selected() as usize).copied().unwrap_or("files");
                    connection_box.set_visible(matches!(kind, "drive" | "accounting"));
                    folder_box.set_visible(kind == "drive");
                    taf_box.set_visible(kind == "taf");
                }
            };
            shown(&documents);
            documents.connect_selected_notify(shown);
            body.append(&docs);

            body.append(&text(&l("buying.never_asked"), 13, 400, &["tafs-dim"]));
            let save = primary(&l("buying.save"));
            save.set_halign(gtk::Align::Start);
            save.set_widget_name("buying-save");
            body.append(&save);

            let form = Rc::new(Form {
                version: kept.version,
                buyer_name,
                buyer_email,
                buyer_phone,
                deliver_to: RefCell::new(match p.map(|p| p.deliver_to.as_slice()) {
                    Some(to) if !to.is_empty() => {
                        to.iter().map(|a| AddressFields::new(&w, Some(a))).collect()
                    }
                    _ => vec![AddressFields::new(&w, None)],
                }),
                invoice_name,
                invoice_same,
                invoice_address,
                invoice_vat,
                documents,
                connection,
                folder,
                taf,
            });

            // The delivery addresses, each with Remove while there's more than one.
            let draw_addresses: Again = Rc::new(RefCell::new(None));
            let redraw: Rc<dyn Fn()> = {
                let (w, form, addresses, add, again) = (
                    w.clone(),
                    form.clone(),
                    addresses.clone(),
                    add.clone(),
                    draw_addresses.clone(),
                );
                Rc::new(move || {
                    while let Some(c) = addresses.first_child() {
                        if let Ok(b) = c.clone().downcast::<gtk::Box>() {
                            // Each address's panel is kept by the form: take it out first.
                            while let Some(inner) = b.first_child() {
                                b.remove(&inner);
                            }
                        }
                        addresses.remove(&c);
                    }
                    let list = form.deliver_to.borrow();
                    for i in 0..list.len() {
                        let b = gtk::Box::new(gtk::Orientation::Vertical, 8);
                        b.append(&list[i].panel);
                        if list.len() > 1 {
                            let remove = gtk::Button::with_label(
                                &w.line("buying.remove_address").unwrap_or_default(),
                            );
                            remove.add_css_class("flat");
                            remove.set_halign(gtk::Align::Start);
                            let (form, again) = (form.clone(), again.clone());
                            remove.connect_clicked(move |_| {
                                {
                                    let mut to = form.deliver_to.borrow_mut();
                                    if i < to.len() {
                                        let gone = to.remove(i);
                                        if let Some(parent) = gone.panel.parent() {
                                            if let Ok(parent) = parent.downcast::<gtk::Box>() {
                                                parent.remove(&gone.panel);
                                            }
                                        }
                                    }
                                }
                                if let Some(f) = again.borrow().clone() {
                                    f();
                                }
                            });
                            b.append(&remove);
                        }
                        addresses.append(&b);
                    }
                    add.set_visible(list.len() < DELIVER_TO_MAX);
                })
            };
            *draw_addresses.borrow_mut() = Some(redraw.clone());
            redraw();
            {
                let (w, form, redraw) = (w.clone(), form.clone(), redraw.clone());
                add.connect_clicked(move |_| {
                    {
                        let mut to = form.deliver_to.borrow_mut();
                        if to.len() >= DELIVER_TO_MAX {
                            return;
                        }
                        to.push(AddressFields::new(&w, None));
                    }
                    redraw();
                });
            }

            // Save: checked here first, then sent on the version read.
            {
                let (w, form, token, languages, tafs, show, load, busy) = (
                    w.clone(),
                    form.clone(),
                    token.clone(),
                    languages.clone(),
                    tafs.clone(),
                    show.clone(),
                    load.clone(),
                    busy.clone(),
                );
                save.connect_clicked(move |save| {
                    let l = |k: &str| w.line(k).unwrap_or_default();
                    if busy.get() {
                        return;
                    }
                    if form.typed().iter().any(|t| has_hidden(t)) {
                        show(Some(l("buying.error.hidden")), true);
                        return;
                    }
                    let profile = form.drafted(company, &tafs);
                    let ids: HashSet<String> = tafs.iter().map(|t| t.0.clone()).collect();
                    if let Some(code) = profile.check(company, Some(&ids)) {
                        show(Some(l(&format!("buying.error.{code}"))), true);
                        return;
                    }
                    busy.set(true);
                    save.set_sensitive(false);
                    let sent_body = profile.body(form.version);
                    let (token, languages) = (token.clone(), languages.clone());
                    let (w, show, load, busy, save) = (
                        w.clone(),
                        show.clone(),
                        load.clone(),
                        busy.clone(),
                        save.clone(),
                    );
                    gtk::glib::spawn_future_local(async move {
                        let answer = gtk::gio::spawn_blocking(move || {
                            crate::kiff::cloud_send(
                                &token,
                                &languages,
                                "PUT",
                                PATH,
                                Some(&sent_body),
                            )
                        })
                        .await
                        .ok()
                        .and_then(Result::ok);
                        busy.set(false);
                        save.set_sensitive(true);
                        let l = |k: &str| w.line(k).unwrap_or_default();
                        let reload = load.borrow().clone();
                        match answer.map(|a| tafs_core::buying::sent(a.status, &a.body)) {
                            Some(Sent::Kept(_)) => {
                                if let Some(reload) = reload {
                                    reload(Some((l("buying.saved"), false)));
                                }
                            }
                            Some(Sent::Stale) => {
                                if let Some(reload) = reload {
                                    reload(Some((l("buying.error.stale"), true)));
                                }
                            }
                            Some(Sent::Refused(key)) => show(Some(l(&key)), true),
                            Some(Sent::Failed(Some(why))) => show(Some(why), true),
                            Some(Sent::Failed(None)) | None => show(Some(l("error.offline")), true),
                        }
                    });
                });
            }
        })
    };

    // Reads the profile as kept; a read that fails says why and draws no form, so nothing is sent
    // over a profile not seen.
    let read: Reader = {
        let (w, body, show, draw) = (w.clone(), body.clone(), show.clone(), draw.clone());
        Rc::new(move |say: Say| {
            let (token, languages) = (token.clone(), languages.clone());
            let (w, body, show, draw) = (w.clone(), body.clone(), show.clone(), draw.clone());
            gtk::glib::spawn_future_local(async move {
                let got =
                    gtk::gio::spawn_blocking(move || crate::kiff::cloud(&token, &languages, PATH))
                        .await
                        .ok()
                        .and_then(Result::ok);
                let kept = got
                    .as_ref()
                    .filter(|a| (200..300).contains(&a.status))
                    .and_then(|a| serde_json::from_slice(&a.body).ok())
                    .and_then(|v| Kept::of(&v));
                match kept {
                    Some(kept) => {
                        draw(kept);
                        match say {
                            Some((line, no)) => show(Some(line), no),
                            None => show(None, false),
                        }
                    }
                    None => {
                        while let Some(c) = body.first_child() {
                            body.remove(&c);
                        }
                        let why = got
                            .and_then(|a| serde_json::from_slice::<serde_json::Value>(&a.body).ok())
                            .and_then(|v| {
                                v.get("error").and_then(|e| e.as_str()).map(str::to_owned)
                            })
                            .unwrap_or_else(|| w.line("error.offline").unwrap_or_default());
                        show(
                            Some(
                                w.get(
                                    "common.could_not_read_why",
                                    &[
                                        ("what", &w.line("buying.title").unwrap_or_default()),
                                        ("why", &why),
                                    ],
                                )
                                .unwrap_or_default(),
                            ),
                            true,
                        );
                    }
                }
            });
        })
    };
    *load.borrow_mut() = Some(read.clone());
    read(None);
    scroller.upcast()
}
