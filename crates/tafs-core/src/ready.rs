//! Get tafs ready, at the top of Home: tafs cloud's checklist for the person asking (`GET
//! /v1/ready`), each step ticked from the server's state, so it agrees on every device. Five
//! steps count; Chrome, a computer and a watch are optional, behind Show. A step whose state
//! couldn't be read (`unknown`) is drawn as still to do; a step id the app doesn't know is
//! skipped. The words are the app's own: tafs cloud sends none.

use serde_json::Value;

use crate::signin::Answer;
use crate::words::{WordBook, WordsError};

/// `GET /v1/ready` at tafs cloud, as the session.
pub const PATH: &str = "/v1/ready";

/// A step the app knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Plan,
    Alerts,
    App,
    Job,
    Card,
    Chrome,
    Computer,
    Watch,
}

impl Step {
    fn of(id: &str) -> Option<Step> {
        Some(match id {
            "plan" => Step::Plan,
            "alerts" => Step::Alerts,
            "app" => Step::App,
            "job" => Step::Job,
            "card" => Step::Card,
            "chrome" => Step::Chrome,
            "computer" => Step::Computer,
            "watch" => Step::Watch,
            _ => return None,
        })
    }
}

/// One step as tafs cloud says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Said {
    pub step: Step,
    /// `state` is exactly `done`; `todo` and `unknown` are both still to do.
    pub done: bool,
    pub optional: bool,
}

/// tafs cloud's checklist.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ready {
    pub steps: Vec<Said>,
}

impl Ready {
    /// tafs cloud's answer; none for a refusal, an answer that isn't JSON, or one without
    /// `steps` as a list. None hides the checklist.
    pub fn from_cloud(answer: &Answer) -> Option<Ready> {
        if !(200..300).contains(&answer.status) {
            return None;
        }
        Ready::read(&serde_json::from_slice(&answer.body).ok()?)
    }

    pub fn read(v: &Value) -> Option<Ready> {
        let steps = v
            .get("steps")?
            .as_array()?
            .iter()
            .filter_map(|s| {
                let step = Step::of(s.get("id")?.as_str()?)?;
                Some(Said {
                    step,
                    done: s.get("state").and_then(Value::as_str) == Some("done"),
                    optional: s.get("optional").and_then(Value::as_bool) == Some(true),
                })
            })
            .collect::<Vec<_>>();
        // Each step once: the first tafs cloud lists.
        let mut once: Vec<Said> = Vec::new();
        for s in steps {
            if !once.iter().any(|o| o.step == s.step) {
                once.push(s);
            }
        }
        Some(Ready { steps: once })
    }

    /// The counted steps.
    pub fn total(&self) -> usize {
        self.steps.iter().filter(|s| !s.optional).count()
    }

    pub fn done(&self) -> usize {
        self.steps.iter().filter(|s| !s.optional && s.done).count()
    }

    /// The counted steps not done yet (unknown counts as not done).
    pub fn left(&self) -> usize {
        self.total() - self.done()
    }

    /// Drawn while a counted step is left.
    pub fn shows(&self) -> bool {
        self.left() > 0
    }
}

/// What a step's button opens on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opens {
    /// Choose a plan, in Plan & usage.
    Plans,
    ConnectApps,
    Coach,
    Chrome,
    Devices,
}

/// One step's lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepLine {
    pub step: Step,
    pub title: String,
    pub why: Option<String>,
    pub done: bool,
    /// Its button and what it opens; none where the step is taken on the phone.
    pub button: Option<(String, Opens)>,
    /// Drawn in the button's place where the step is taken on the phone: "Turn alerts on in the
    /// tafs app on your phone."
    pub instead: Option<String>,
}

/// The checklist's lines.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadyLines {
    pub title: String,
    /// "3 of 5 done".
    pub progress: String,
    pub fraction: f64,
    pub steps: Vec<StepLine>,
    pub optional_label: Option<String>,
    pub show: String,
    pub optional: Vec<StepLine>,
    pub leaves: String,
    pub hide: String,
}

fn step_line(w: &WordBook, s: &Said) -> Result<StepLine, WordsError> {
    // Each step's title, why and button, and what the button opens. A line the word book at the
    // pin carries already is read under its own key; the others are 1.2's (`words::AHEAD`).
    let (title, why, button) = match s.step {
        Step::Plan => (
            w.line("usage.choose_plan")?,
            Some(w.ahead("ready.plan_why", &[])?),
            Some((w.line("common.choose")?, Opens::Plans)),
        ),
        // No alerts on this computer: they're turned on in the tafs app on the phone.
        Step::Alerts => (
            w.line("needs_you.turn_alerts")?,
            Some(w.ahead("ready.alerts_why", &[])?),
            None,
        ),
        Step::App => (
            w.ahead("ready.app", &[])?,
            Some(w.ahead("ready.app_why", &[])?),
            Some((w.line("connect.apps.connect")?, Opens::ConnectApps)),
        ),
        Step::Job => (
            w.ahead("ready.job", &[])?,
            Some(w.ahead("ready.job_why", &[])?),
            Some((w.line("coach.start")?, Opens::Coach)),
        ),
        // A Card is reviewed and signed with Coach on this computer.
        Step::Card => (
            w.ahead("ready.card", &[])?,
            Some(w.ahead("ready.card_why", &[])?),
            Some((w.ahead("ready.review", &[])?, Opens::Coach)),
        ),
        Step::Chrome => (
            w.line("chrome.pair")?,
            None,
            Some((w.line("setup.open")?, Opens::Chrome)),
        ),
        Step::Computer => (
            w.ahead("ready.computer", &[])?,
            None,
            Some((w.line("setup.open")?, Opens::Devices)),
        ),
        // A watch is added from the phone: nothing to press here.
        Step::Watch => (w.ahead("ready.watch", &[])?, None, None),
    };
    let instead = match s.step {
        Step::Alerts => Some(w.ahead("ready.alerts_desktop", &[])?),
        _ => None,
    };
    Ok(StepLine {
        step: s.step,
        title,
        why,
        done: s.done,
        // A step done has nothing left to press, or to say instead.
        button: button.filter(|_| !s.done),
        instead: instead.filter(|_| !s.done),
    })
}

/// The checklist drawn from tafs cloud's answer.
pub fn lines(w: &WordBook, r: &Ready) -> Result<ReadyLines, WordsError> {
    let (done, total) = (r.done(), r.total());
    let mut steps = Vec::new();
    let mut optional = Vec::new();
    for s in &r.steps {
        let line = step_line(w, s)?;
        if s.optional {
            optional.push(line);
        } else {
            steps.push(line);
        }
    }
    Ok(ReadyLines {
        title: w.ahead("ready.title", &[])?,
        progress: w.ahead(
            "ready.progress",
            &[("done", &done.to_string()), ("total", &total.to_string())],
        )?,
        fraction: if total == 0 {
            0.0
        } else {
            done as f64 / total as f64
        },
        steps,
        optional_label: if optional.is_empty() {
            None
        } else {
            Some(w.ahead("ready.optional", &[])?)
        },
        show: w.line("record.show")?,
        optional,
        leaves: w.ahead("ready.leaves", &[])?,
        hide: w.line("record.hide")?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The checklist contracts, copied byte for byte into the test tree until the pin carries
    /// them (`tests/contracts-ahead/README.md`).
    fn contract(name: &str) -> Value {
        let path = format!(
            "{}/tests/contracts-ahead/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn ready(answer: &Value) -> Ready {
        Ready::from_cloud(&Answer {
            status: 200,
            body: serde_json::to_vec(answer).unwrap(),
        })
        .unwrap()
    }

    fn en() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    #[test]
    fn a_new_account_has_five_of_five_left() {
        let c = contract("tafs-ready.json");
        let r = ready(&c["answer"]);
        assert_eq!(r.left(), 5);
        assert_eq!(r.left() as u64, c["answer"]["left"].as_u64().unwrap());
        assert!(r.shows());
        let l = lines(&en(), &r).unwrap();
        assert_eq!(l.title, "Get tafs ready");
        assert_eq!(l.progress, "0 of 5 done");
        assert_eq!(l.fraction, 0.0);
        let titles: Vec<_> = l.steps.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Choose a plan",
                "Turn on alerts",
                "Connect your first app",
                "Tell Coach the first job",
                "Sign the first Card",
            ]
        );
        let buttons: Vec<_> = l
            .steps
            .iter()
            .map(|s| s.button.as_ref().map(|(b, o)| (b.as_str(), *o)))
            .collect();
        assert_eq!(
            buttons,
            [
                Some(("Choose", Opens::Plans)),
                // Alerts are turned on on the phone: no button here.
                None,
                Some(("Connect", Opens::ConnectApps)),
                Some(("Start", Opens::Coach)),
                Some(("Review", Opens::Coach)),
            ]
        );
        assert_eq!(
            l.steps[0].why.as_deref(),
            Some("Credits for your tafs' AI each month.")
        );
        assert_eq!(
            l.steps[1].why.as_deref(),
            Some("So you know at once when a taf needs your yes.")
        );
        let instead: Vec<_> = l.steps.iter().map(|s| s.instead.as_deref()).collect();
        assert_eq!(
            instead,
            [
                None,
                Some("Turn alerts on in the tafs app on your phone."),
                None,
                None,
                None,
            ]
        );
        let whys: Vec<_> = l.steps[2..].iter().map(|s| s.why.as_deref()).collect();
        assert_eq!(
            whys,
            [
                Some("Your helpdesk, shop, mail or CRM: where the work is."),
                Some("In your own words, or pick a ready-made one."),
                Some("What the taf does alone, asks first, and never does."),
            ]
        );
        // The optional ones apart, behind Show.
        let optional: Vec<_> = l.optional.iter().map(|s| s.step).collect();
        assert_eq!(optional, [Step::Chrome, Step::Computer, Step::Watch]);
        assert_eq!(
            l.optional_label.as_deref(),
            Some("Optional: add Chrome, your computer or your watch")
        );
        assert_eq!(l.show, "Show");
        assert_eq!(l.hide, "Hide");
        assert_eq!(
            l.leaves,
            "The checklist leaves Home once every step is done, or when you hide it."
        );
        let titles: Vec<_> = l.optional.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Pair a Chrome",
                "Add your computer",
                "Ask something from your watch"
            ]
        );
        assert_eq!(
            l.optional[0].button,
            Some(("Open".to_string(), Opens::Chrome))
        );
        assert_eq!(
            l.optional[1].button,
            Some(("Open".to_string(), Opens::Devices))
        );
        assert_eq!(l.optional[2].button, None);
        assert!(l.optional.iter().all(|s| s.why.is_none()));
    }

    #[test]
    fn the_checklist_reads_in_every_language() {
        let r = ready(&contract("tafs-ready.json")["answer"]);
        for lang in crate::words::SHIPPED {
            let w = WordBook::load(&WordBook::default_root(), lang).unwrap();
            let l = lines(&w, &r).unwrap();
            // The lines the pin carries are its own, in the language.
            assert_eq!(l.steps[0].title, w.line("usage.choose_plan").unwrap());
            assert_eq!(l.steps[1].title, w.line("needs_you.turn_alerts").unwrap());
            assert_eq!(l.optional[0].title, w.line("chrome.pair").unwrap());
            assert_eq!(l.show, w.line("record.show").unwrap());
            assert!(!l.progress.contains('{'), "{lang}");
        }
    }

    #[test]
    fn some_done_has_two_left_and_unknown_is_drawn_as_todo() {
        let c = contract("tafs-ready-some.json");
        let r = ready(&c["answer"]);
        assert_eq!(r.left(), 2);
        assert_eq!(r.left() as u64, c["answer"]["left"].as_u64().unwrap());
        let l = lines(&en(), &r).unwrap();
        assert_eq!(l.progress, "3 of 5 done");
        assert!((l.fraction - 0.6).abs() < 1e-9);
        let app = l.steps.iter().find(|s| s.step == Step::App).unwrap();
        assert!(!app.done);
        assert!(app.button.is_some());
        let done: Vec<_> = l.steps.iter().filter(|s| s.done).map(|s| s.step).collect();
        assert_eq!(done, [Step::Plan, Step::Alerts, Step::Card]);
        // A step done has no button, nor a line in its place.
        assert!(l
            .steps
            .iter()
            .filter(|s| s.done)
            .all(|s| s.button.is_none() && s.instead.is_none()));
        // Chrome is done, apart from the count.
        assert!(l.optional[0].done);
    }

    #[test]
    fn an_unknown_step_id_is_skipped() {
        let mut answer = contract("tafs-ready-some.json")["answer"].clone();
        answer["steps"]
            .as_array_mut()
            .unwrap()
            .insert(2, serde_json::json!({ "id": "fax", "state": "todo" }));
        let r = ready(&answer);
        assert_eq!(r.total(), 5);
        assert_eq!(r.left(), 2);
        assert_eq!(r.steps.len(), 8);
        assert_eq!(lines(&en(), &r).unwrap().steps.len(), 5);
    }

    #[test]
    fn all_done_hides_and_a_failed_read_hides() {
        let mut answer = contract("tafs-ready.json")["answer"].clone();
        for s in answer["steps"].as_array_mut().unwrap() {
            if s.get("optional").is_none() {
                s["state"] = "done".into();
            }
        }
        assert!(!ready(&answer).shows());
        for status in [401, 404, 500, 503] {
            let a = Answer {
                status,
                body: serde_json::to_vec(&answer).unwrap(),
            };
            assert_eq!(Ready::from_cloud(&a), None);
        }
        for body in ["", "<html>", "null", "{}", r#"{"steps":{}}"#] {
            let a = Answer {
                status: 200,
                body: body.as_bytes().to_vec(),
            };
            assert_eq!(Ready::from_cloud(&a), None, "{body}");
        }
    }
}
