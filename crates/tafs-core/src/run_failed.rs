//! A run that ended without an answer, as tafs cloud's conversation says it (`failed: {run, words, retry, retry_label}`, tafs
//! docs/chat.md, "Stop, caps and failures"), and when its message may be sent again. A taf's chat and Coach's go by the same
//! rule, as on the iPad (`RunFailed`, `chatRetryLabel`) and on Android (`failedRetry`).

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::coach::{field, object, text, ChatMessage, From};
use crate::coach_send::{Ended, Repeat};

/// The latest run stopped, in tafs cloud's words, never the agent's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunFailed {
    pub run: String,
    pub words: String,
    /// Sending its message again is safe: tafs cloud reads it from what the run did, nothing that acted. Left out, or
    /// anything but true, is no Try again.
    pub retry: bool,
    /// The button's words, only with `retry`.
    pub label: Option<String>,
}

impl RunFailed {
    /// Leniently: one with no words, or of another shape, is no line, never the thread with it.
    pub fn read(r: &Map<String, Value>) -> Option<RunFailed> {
        let f = object(field(r, "failed")?).ok()?;
        let said = |k: &str| Some(text(f, k).ok()?.trim().to_string()).filter(|t| !t.is_empty());
        let retry = field(f, "retry") == Some(&Value::Bool(true));
        Some(RunFailed {
            run: said("run").unwrap_or_default(),
            words: said("words")?,
            retry,
            label: said("retry_label").filter(|_| retry),
        })
    }
}

/// What Try again sends, and its words (none: the app's own).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TryAgain {
    pub text: String,
    pub label: Option<String>,
}

/// Try again under a failed run's line, or none, so a run that acted before it broke off is never done twice with one press.
/// Followed here, its stream's own word goes first: a no is none, whatever the thread said before. Then the thread has to say
/// that it's safe. Read later, it's the message that began that very run, as typed: none is found, and nothing is offered.
/// `tried`: the runs whose message went again from here.
pub fn try_again(
    ended: Option<&Ended>,
    failed: Option<&RunFailed>,
    messages: &[ChatMessage],
    tried: &HashSet<String>,
) -> Option<TryAgain> {
    let safe = failed.filter(|f| f.retry && !tried.contains(&f.run));
    if let Some(Ended::Failed { retry, repeat }) = ended {
        let label = match repeat {
            Repeat::AsIs => None,
            Repeat::Heard(Some(false)) => return None,
            Repeat::Heard(_) => safe?.label.clone(),
        };
        return Some(TryAgain {
            text: retry.clone(),
            label,
        });
    }
    let f = safe.filter(|f| !f.run.is_empty())?;
    let began = format!("{}.in", f.run);
    let typed = messages
        .iter()
        .find(|m| m.from == From::Owner && m.server_id.as_ref() == Some(&began))?;
    // Its files can't go with it.
    (typed.attachments.is_empty() && !typed.text.trim().is_empty()).then(|| TryAgain {
        text: typed.text.clone(),
        label: f.label.clone(),
    })
}
