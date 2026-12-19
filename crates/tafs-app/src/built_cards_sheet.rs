//! The Cards tafs cloud built from the agreed rules (`built_cards`), on their own sheet before
//! anything is signed, as Windows' `BuiltCardsDialog` and the phones': KIFF's title in the bar,
//! then each Card's title (14) and lines (13, soft), as KIFF's own preview worded exactly the bytes
//! this computer signs (`sign_check`). Never tafs cloud's relayed preview. Approve goes on to the
//! security key; Cancel or closing it signs and sends nothing.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use tafs_core::sign_check::CardWords;
use tafs_core::words::WordBook;

use crate::widgets::text;

/// The sheet over `over`. `done` hears once: `true` on Approve, `false` when closed any other way.
pub fn present(
    w: &WordBook,
    title: &str,
    cards: &[CardWords],
    over: &impl IsA<gtk::Widget>,
    done: Rc<dyn Fn(bool)>,
) {
    let l = |k: &str| w.line(k).unwrap_or_default();
    let sheet = crate::sheet::new(
        title,
        &l("common.cancel"),
        Some(&l("approval.approve")),
        480,
    );
    sheet.column.set_spacing(8);
    sheet.column.set_widget_name("built-cards.sheet");
    for card in cards {
        if !card.title.is_empty() {
            sheet
                .column
                .append(&text(&card.title, 14, 600, &["tafs-ink"]));
        }
        for line in &card.lines {
            sheet.column.append(&text(line, 13, 400, &["tafs-soft"]));
        }
    }
    let heard = Rc::new(Cell::new(false));
    let once = {
        let heard = heard.clone();
        move |approved: bool| {
            if !heard.replace(true) {
                done(approved);
            }
        }
    };
    let once = Rc::new(once);
    if let Some(approve) = &sheet.confirm {
        approve.set_widget_name("built-cards.approve");
        let (once, d) = (once.clone(), sheet.dialog.downgrade());
        approve.connect_clicked(move |_| {
            once(true);
            if let Some(d) = d.upgrade() {
                d.close();
            }
        });
    }
    sheet.dialog.connect_closed(move |_| once(false));
    sheet.dialog.present(Some(over));
}
