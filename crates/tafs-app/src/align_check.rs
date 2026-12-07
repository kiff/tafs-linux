//! `--align-check <rtl-lines.json>`: the shared file's `align` cases drawn as this app draws a
//! line (`widgets::text`, wrapped, and `widgets::one_line`), each in the direction the screen's
//! language gives the whole app (`main.rs` sets GTK's default direction from it), and the side
//! each line's letters land on read from the drawn pixels. Prints what it saw and quits: 0 when
//! every line sits on its case's side, 1 when one doesn't (`tools/align-check.sh`, under a display).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use serde_json::Value;

thread_local! {
    /// The flow file to check, from `--align-check`.
    pub static FILE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The cases this app doesn't draw on their side yet, each with why. Each must still fail here, so
/// the change that closes one also takes it off this list.
const GAPS: &[(&str, &str)] = &[];

/// The fewest empty pixel rows between two drawn lines of one label.
const BETWEEN: usize = 3;

/// How wide each line's row is: room enough that a short line sits clearly at one side.
const ROW: i32 = 640;

struct Case {
    id: String,
    lang: String,
    line: String,
    right: bool,
}

fn cases(file: &str) -> Result<Vec<Case>, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| format!("{file}: {e}"))?;
    let cases = v["align"]["cases"]
        .as_array()
        .ok_or_else(|| format!("{file}: no align cases"))?;
    cases
        .iter()
        .map(|c| {
            let text = |k: &str| {
                c[k].as_str()
                    .map(str::to_string)
                    .ok_or_else(|| format!("{file}: a case without {k}: {c}"))
            };
            Ok(Case {
                id: text("id")?,
                lang: text("lang")?,
                line: text("line")?,
                right: match text("side")?.as_str() {
                    "right" => true,
                    "left" => false,
                    other => {
                        return Err(format!("{file}: a side this check doesn't know: {other}"))
                    }
                },
            })
        })
        .collect()
}

pub fn run(app: &adw::Application, file: &str) {
    let cases = match cases(file) {
        Ok(c) if !c.is_empty() => c,
        Ok(_) => fail_now("align-check FAILED: the file has no align cases"),
        Err(e) => fail_now(&format!("align-check FAILED: {e}")),
    };
    for (gap, _) in GAPS {
        if !cases.iter().any(|c| c.id == *gap) {
            fail_now(&format!(
                "align-check FAILED: {gap} is listed as a gap but the file has no such case"
            ));
        }
    }
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .default_width(ROW + 40)
        .default_height(200)
        .build();
    window.present();
    let failed = Rc::new(RefCell::new(Vec::<String>::new()));
    next(window, Rc::new(cases), 0, failed);
}

fn fail_now(line: &str) -> ! {
    println!("{line}");
    std::process::exit(1)
}

/// Case `i`: the app's direction for its language, its line drawn each way the app draws a line,
/// then, once drawn, each one's side read from its pixels.
fn next(
    window: gtk::ApplicationWindow,
    cases: Rc<Vec<Case>>,
    i: usize,
    failed: Rc<RefCell<Vec<String>>>,
) {
    let Some(case) = cases.get(i) else {
        let failed = failed.borrow();
        if failed.is_empty() {
            println!(
                "align-check ok: {} lines, each on the side its screen language says, {} of them a known gap",
                cases.len(),
                GAPS.len()
            );
        } else {
            // The log's last line is the summary either way: the step shows it, and the exit
            // status decides.
            println!(
                "align-check FAILED: {} failed of {} lines' drawings, each above",
                failed.len(),
                cases.len()
            );
        }
        std::process::exit(i32::from(!failed.is_empty()));
    };
    // As main.rs does for the app's language, before any widget is made.
    crate::widgets::lay_out_for(&case.lang);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 12);
    column.set_width_request(ROW);
    column.set_halign(gtk::Align::Start);
    column.set_margin_start(20);
    column.set_margin_end(20);
    let wrapped = crate::widgets::text(&case.line, 16, 400, &["tafs-ink"]);
    let single = crate::widgets::one_line(&case.line, 16, 400, &["tafs-ink"]);
    // A Coach answer, as `chat::answer_words` makes one: a label given markup, here bold from its
    // first letter, so the side is read from the words and never from the markup.
    let answer = crate::widgets::text("", 16, 400, &["tafs-ink"]);
    answer.set_markup(&tafs_core::coach_lines::linked_markup(&format!(
        "**{}**",
        case.line
    )));
    for l in [&wrapped, &single, &answer] {
        l.set_hexpand(true);
        column.append(l);
    }
    window.set_child(Some(&column));
    gtk::glib::timeout_add_local_once(Duration::from_millis(400), move || {
        let case = &cases[i];
        for (how, l) in [
            ("wrapped", &wrapped),
            ("one line", &single),
            ("a Coach answer in bold", &answer),
        ] {
            // Each drawn line on its own: a label of several paragraphs is read paragraph by paragraph.
            let width = f64::from(l.width());
            let lines = ink(&window, l).unwrap_or_default();
            let sides: Vec<bool> = lines
                .iter()
                .enumerate()
                .map(|(n, (from, to))| {
                    // Nearer the right edge than the left: on the right.
                    let right = width - to < *from;
                    let said = if right { "right" } else { "left" };
                    println!(
                        "align-check {}, {how} ({}), line {}: ink {from:.0}..{to:.0} of {width:.0}, {said}",
                        case.id,
                        case.lang,
                        n + 1
                    );
                    right
                })
                .collect();
            let side = match sides.as_slice() {
                [] => None,
                [first, rest @ ..] if rest.iter().all(|s| s == first) => Some(*first),
                // Lines on both sides: never the case's side, whichever it is.
                _ => Some(!case.right),
            };
            let gap = GAPS
                .iter()
                .find(|(g, _)| *g == case.id)
                .map(|(_, why)| *why);
            match (side == Some(case.right), gap) {
                (true, None) => {}
                (false, Some(why)) => println!("align-check gap, {}, {how}: {why}", case.id),
                (true, Some(_)) => {
                    let line = format!(
                        "align-check FAILED: {}, {how}: this gap is closed, take it off GAPS",
                        case.id
                    );
                    println!("{line}");
                    failed.borrow_mut().push(line);
                }
                (false, None) => {
                    let want = if case.right { "right" } else { "left" };
                    let line = format!(
                        "align-check FAILED: {}, {how} ({}): the file says {want}, drawn {}",
                        case.id,
                        case.lang,
                        match side {
                            Some(true) => "right",
                            Some(false) => "left",
                            None => "with no ink",
                        }
                    );
                    println!("{line}");
                    failed.borrow_mut().push(line);
                }
            }
        }
        next(window, cases, i + 1, failed);
    });
}

/// Each drawn line of the label, top to bottom: the first and last pixel columns with ink, from its
/// left edge. Lines are told apart by a few rows with no ink between them.
fn ink(window: &gtk::ApplicationWindow, l: &gtk::Label) -> Option<Vec<(f64, f64)>> {
    let (w, h) = (l.width(), l.height());
    if w <= 0 || h <= 0 {
        return None;
    }
    let paintable = gtk::WidgetPaintable::new(Some(l));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(w), f64::from(h));
    let node = snapshot.to_node()?;
    let renderer = window.renderer()?;
    let bounds = gtk::graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
    let texture = renderer.render_texture(&node, Some(&bounds));
    let (tw, th) = (texture.width() as usize, texture.height() as usize);
    let stride = tw * 4;
    let mut pixels = vec![0u8; stride * th];
    texture.download(&mut pixels, stride);
    // The label draws no background, so a pixel with any opacity is a letter's.
    let inked = |x: usize, y: usize| pixels[y * stride + x * 4 + 3] > 40;
    let row_inked = |y: usize| (0..tw).any(|x| inked(x, y));
    let scale = f64::from(w) / tw as f64;
    let mut lines = Vec::new();
    let mut y = 0;
    while y < th {
        while y < th && !row_inked(y) {
            y += 1;
        }
        if y >= th {
            break;
        }
        let top = y;
        let mut empty = 0;
        while y < th && empty < BETWEEN {
            empty = if row_inked(y) { 0 } else { empty + 1 };
            y += 1;
        }
        let bottom = y - empty;
        let column = |x: usize| (top..bottom).any(|y| inked(x, y));
        let from = (0..tw).find(|&x| column(x))?;
        let to = (0..tw).rev().find(|&x| column(x))?;
        lines.push((from as f64 * scale, (to + 1) as f64 * scale));
    }
    Some(lines)
}
