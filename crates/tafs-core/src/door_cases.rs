//! A door's mail threads, one case each, as tafs cloud serves them (`docs/doors.md`, "Cases":
//! `GET /v1/tafs/{id}/cases`, `GET …/cases/{case}`, `POST …/cases/{case}/actions`). Everything here
//! is tafs cloud's: the status, the taf's proposal and its reason, and the actions. The app draws
//! them and decides nothing: its buttons come only from a case's `actions`, never from its status or
//! the taf's reason.
//!
//! This computer can't sign (`approval::THIS_COMPUTER`), so the actions the route takes a signature
//! for (`signed`: Send and Reply myself) are never drawn as buttons here: the thread says they're
//! done on another device instead, as the cases' docs ask of an app that can't sign.

use serde::Deserialize;
use serde_json::Value;

use crate::words::WordBook;
use sha2::{Digest, Sha256};

/// The actions this build can take. Anything else tafs cloud offers later isn't drawn, never guessed
/// at.
pub const KNOWN: [&str; 10] = [
    "send",
    "edit",
    "reply_myself",
    "close",
    "archive",
    "keep",
    "undo",
    "pair",
    "do_it",
    "connect_app",
];

/// The actions that stay in the app and are never posted: Edit opens the draft's editor (the edit
/// goes with Send), and Connect an app (`connect_app`, for a writer the taf couldn't answer with no
/// app) opens Connect apps. tafs cloud answers either with 400.
pub const APP_ONLY: [&str; 2] = ["edit", "connect_app"];

/// The actions signed with a device's key (the fingerprint) and bound to the text's hash: an outside
/// mail goes. Signed whenever tafs cloud marks them so, and these always, so a missing flag never
/// sends one unsigned.
pub const SIGNED: [&str; 2] = ["send", "reply_myself"];

/// The taf's cases for Activity, waiting on the owner first; none for someone it's only shared
/// with, or while cases are off.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct CaseList {
    #[serde(default)]
    pub cases: Vec<CaseRow>,
}

/// A case as Activity lists it: who wrote, the subject, where it stands.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CaseRow {
    pub id: String,
    /// Its handle ("Case 12"): a number tafs cloud keeps per taf, never given twice.
    #[serde(default)]
    pub handle: Option<String>,
    pub door: String,
    #[serde(default)]
    pub app: String,
    pub from: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    /// `waiting_on_you`, `working`, `handled`, `waiting_on_them` or `closed`: tafs cloud's.
    pub status: String,
    #[serde(default)]
    pub at: String,
}

impl CaseRow {
    /// The writer as shown: their name, else their address.
    pub fn who(&self) -> String {
        who(self.name.as_deref(), &self.from)
    }

    /// Drawn with the amber edge every "needs you" has.
    pub fn waits_on_you(&self) -> bool {
        self.status == "waiting_on_you"
    }
}

/// One case's thread: its messages, the taf's proposal, and the actions allowed now.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CaseView {
    pub id: String,
    /// Its handle ("Case 12"), as the case list's.
    #[serde(default)]
    pub handle: Option<String>,
    pub door: String,
    #[serde(default)]
    pub app: String,
    pub from: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    pub status: String,
    #[serde(default)]
    pub messages: Vec<CaseMessage>,
    #[serde(default)]
    pub proposal: Option<CaseProposal>,
    #[serde(default)]
    pub actions: Vec<CaseAction>,
    /// Where the 20 messages before these are (`?older=`); none: the thread is whole.
    #[serde(default)]
    pub older: Option<String>,
}

impl CaseView {
    /// This read with the one before it (read with `older`) above it: its messages first, oldest
    /// first, each once (by id), and that read's `older`, so the thread is whole once a read names
    /// none. Everything else is this read's, the newest.
    pub fn with_earlier(mut self, earlier: CaseView) -> CaseView {
        let shown: Vec<&str> = self
            .messages
            .iter()
            .filter_map(|m| m.id.as_deref())
            .collect();
        let mut messages: Vec<CaseMessage> = earlier
            .messages
            .into_iter()
            .filter(|m| m.id.as_deref().is_none_or(|id| !shown.contains(&id)))
            .collect();
        messages.append(&mut self.messages);
        self.messages = messages;
        self.older = earlier.older.filter(|o| !o.is_empty());
        self
    }

    pub fn who(&self) -> String {
        who(self.name.as_deref(), &self.from)
    }
}

/// One message on the thread: in from the writer, or out (the taf's reply, or the owner's own).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CaseMessage {
    /// Its id, kept across reads of the thread; none from a server before paging.
    #[serde(default)]
    pub id: Option<String>,
    pub dir: String,
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub name: Option<String>,
    /// The text, plain, as tafs cloud kept it. Absent while cases keep no text.
    #[serde(default)]
    pub text: Option<String>,
    /// How many attachments it had, never opened: served as a count, their names only when kept.
    #[serde(default)]
    pub attachments: i64,
    #[serde(default)]
    pub attachment_names: Vec<String>,
    #[serde(default)]
    pub at: String,
}

impl CaseMessage {
    pub fn incoming(&self) -> bool {
        self.dir == "in"
    }

    pub fn who(&self) -> String {
        who(self.name.as_deref(), &self.from)
    }
}

/// The taf's proposal: a held draft (`draft`), what it needs from the owner (`needs_you`), or
/// nothing to answer (`archive`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CaseProposal {
    pub kind: String,
    #[serde(default)]
    pub reason: Option<CaseReason>,
    #[serde(default)]
    pub draft: Option<CaseDraft>,
    /// Why tafs cloud held the reply, in the person's language, as served (kiff/tafs
    /// `contracts/door-case-concerns.json`): read with `concerns`, never trusted to be a list.
    #[serde(default)]
    pub concerns: Option<Value>,
}

impl CaseProposal {
    /// Its reasons, read leniently as the iPad's `ConcernList`: each line with no direction mark or
    /// line break, blank ones left out; and whether some couldn't be read (not a list of lines, or
    /// an entry that isn't a line with words). None given is none.
    pub fn concerns(&self) -> (Vec<String>, bool) {
        match &self.concerns {
            None | Some(Value::Null) => (Vec::new(), false),
            Some(Value::Array(raw)) => {
                let lines: Vec<String> = raw
                    .iter()
                    .filter_map(Value::as_str)
                    .map(|l| crate::held::visible(l).trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect();
                let unread = lines.len() < raw.len();
                (lines, unread)
            }
            Some(_) => (Vec::new(), true),
        }
    }
}

/// What a thread draws above its draft and Send: why tafs cloud held the reply, its lines as
/// served, and, when some couldn't be read, that it was held for a reason this app couldn't read.
/// So Send is never drawn without them.
pub fn concerns_shown(w: &WordBook, p: Option<&CaseProposal>) -> Vec<String> {
    let Some(p) = p else { return Vec::new() };
    let (mut lines, unread) = p.concerns();
    if unread {
        lines.push(w.line("door.held_reason_unread").unwrap_or_default());
    }
    lines
}

/// The taf's own one-line reason, labelled as its words ("Note from Refunds"). tafs cloud has made it
/// plain text on one line; it's shown as the taf's, never in the app's voice, and never decides
/// anything.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct CaseReason {
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub text: String,
}

/// The taf's held reply: to the thread's sender only, with the hash of its exact text.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CaseDraft {
    pub to: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub subject: String,
    pub text: String,
    pub text_sha256: String,
}

/// A button tafs cloud offers now: its id and its label in the person's language. `signed` marks one
/// the route takes a device's signature for; `prompt` is the fingerprint prompt's words for it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CaseAction {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub signed: bool,
    #[serde(default)]
    pub prompt: Option<String>,
}

impl CaseAction {
    /// Signed when tafs cloud marks it so, or when it's one this build always signs.
    pub fn signs(&self) -> bool {
        self.signed || SIGNED.contains(&self.id.as_str())
    }
}

fn who(name: Option<&str>, from: &str) -> String {
    name.map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| from.to_string())
}

/// What a thread draws below its draft: the buttons, in tafs cloud's order, and whether it offered
/// an action only a device that signs can take (then the thread says so, with no button for it).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drawn {
    pub buttons: Vec<CaseAction>,
    pub signs_elsewhere: bool,
}

/// The buttons one case draws: tafs cloud's, each this build can take and with a label; a signed one
/// only where this device signs and tafs cloud sent its prompt's words (nothing is signed under words
/// of the app's own); Edit only beside Send, since Edit only leads to Send; and Connect an app only
/// where the page can open Connect apps (`opens_connect_apps`: for whoever manages the taf's Cards,
/// as the other apps).
pub fn drawn(actions: &[CaseAction], can_sign: bool, opens_connect_apps: bool) -> Drawn {
    let known: Vec<&CaseAction> = actions
        .iter()
        .filter(|a| {
            KNOWN.contains(&a.id.as_str())
                && crate::held::has_words(&a.label)
                && (a.id != "connect_app" || opens_connect_apps)
        })
        .collect();
    let signable =
        |a: &CaseAction| can_sign && a.prompt.as_deref().is_some_and(crate::held::has_words);
    let shown: Vec<CaseAction> = known
        .iter()
        .filter(|a| !a.signs() || signable(a))
        .map(|a| (*a).clone())
        .collect();
    let has_send = shown.iter().any(|a| a.id == "send");
    Drawn {
        signs_elsewhere: known.iter().any(|a| a.signs() && !signable(a)),
        buttons: shown
            .into_iter()
            .filter(|a| a.id != "edit" || has_send)
            .collect(),
    }
}

/// The reason to show: only one tafs cloud marks as the taf's, with both its label and its text.
pub fn reason_shown(p: Option<&CaseProposal>) -> Option<&CaseReason> {
    p.and_then(|p| p.reason.as_ref())
        .filter(|r| r.by == "taf" && !r.label.trim().is_empty() && !r.text.trim().is_empty())
}

/// The hash Send and Reply myself name: SHA-256 of the exact UTF-8 bytes of the text, lower-case
/// hex, as tafs cloud's `textSHA256`.
pub fn text_sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether the draft drawn is the one tafs cloud hashed.
pub fn drawn_as_served(d: &CaseDraft) -> bool {
    text_sha256(&d.text) == d.text_sha256
}

/// An action's body, the exact bytes sent: `{action}`, with the owner's words (`say`) for Do it when
/// they wrote some. The signed actions' bodies aren't made here: this computer never sends them.
pub fn body(action: &str, say: Option<&str>) -> Vec<u8> {
    let mut b = serde_json::Map::new();
    b.insert("action".into(), Value::from(action));
    if let Some(say) = say.map(str::trim).filter(|s| !s.is_empty()) {
        b.insert("say".into(), Value::from(say));
    }
    Value::Object(b).to_string().into_bytes()
}

pub fn list_path(taf: &str) -> String {
    format!("/v1/tafs/{}/cases", crate::work::segment(taf))
}

pub fn case_path(taf: &str, case: &str) -> String {
    format!(
        "/v1/tafs/{}/cases/{}",
        crate::work::segment(taf),
        crate::work::segment(case)
    )
}

/// A case's newest messages, or with `older` (a cursor a read gave) the 20 before.
pub fn case_page_path(taf: &str, case: &str, older: Option<&str>) -> String {
    match older.filter(|o| !o.is_empty()) {
        Some(o) => format!("{}?older={}", case_path(taf, case), crate::work::segment(o)),
        None => case_path(taf, case),
    }
}

pub fn action_path(taf: &str, case: &str) -> String {
    format!("{}/actions", case_path(taf, case))
}

/// The list, as served; `None` when it can't be read.
pub fn read_list(body: &[u8]) -> Option<CaseList> {
    serde_json::from_slice(body).ok()
}

/// One case, as served (bare, or under `case`); `None` when it can't be read.
pub fn read_case(body: &[u8]) -> Option<CaseView> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let case = v.get("case").filter(|c| c.is_object()).unwrap_or(&v);
    serde_json::from_value(case.clone()).ok()
}

#[cfg(test)]
mod tests {
    /// A label or a signed action's prompt that draws nothing is no label and no prompt (table B,
    /// B2g/B2h): the button isn't drawn, so nothing is signed under words no one can read.
    #[test]
    fn a_case_action_whose_words_draw_nothing_is_not_drawn() {
        let send = |label: &str, prompt: &str| CaseAction {
            id: "send".into(),
            label: label.into(),
            signed: true,
            prompt: Some(prompt.into()),
        };
        let shown = |a: CaseAction| drawn(&[a], true, false).buttons.len();
        assert_eq!(shown(send("Send", "Send it?")), 1);
        assert_eq!(shown(send("\u{200B}", "Send it?")), 0);
        assert_eq!(shown(send("Send", "\u{2060}\u{FEFF} \u{200E}")), 0);
    }

    use super::*;

    fn action(id: &str, signed: bool, prompt: Option<&str>) -> CaseAction {
        CaseAction {
            id: id.into(),
            label: id.to_uppercase(),
            signed,
            prompt: prompt.map(str::to_string),
        }
    }

    fn ids(d: &Drawn) -> Vec<&str> {
        d.buttons.iter().map(|a| a.id.as_str()).collect()
    }

    #[test]
    fn a_draft_on_this_computer_draws_close_and_says_send_is_elsewhere() {
        let offered = [
            action("send", true, Some("Send this reply to Ben")),
            action("edit", false, None),
            action("reply_myself", true, Some("Send this reply to Ben")),
            action("close", false, None),
        ];
        let here = drawn(&offered, false, false);
        assert_eq!(ids(&here), ["close"]);
        assert!(here.signs_elsewhere);
        // A device that signs draws them all, in tafs cloud's order.
        let phone = drawn(&offered, true, false);
        assert_eq!(ids(&phone), ["send", "edit", "reply_myself", "close"]);
        assert!(!phone.signs_elsewhere);
    }

    #[test]
    fn a_signed_action_is_never_drawn_without_its_flag_or_its_prompt() {
        // No `signed` flag: Send is still one this build signs, so it's not a plain button here.
        let unflagged = drawn(
            &[action("send", false, None), action("edit", false, None)],
            false,
            false,
        );
        assert!(ids(&unflagged).is_empty(), "Edit goes with Send");
        assert!(unflagged.signs_elsewhere);
        // A device that signs, with no prompt words from tafs cloud: not drawn.
        let unprompted = drawn(&[action("reply_myself", true, Some("  "))], true, false);
        assert!(ids(&unprompted).is_empty());
        assert!(unprompted.signs_elsewhere);
    }

    #[test]
    fn only_known_actions_with_a_label_are_drawn() {
        let mut blank = action("close", false, None);
        blank.label = " ".into();
        let d = drawn(
            &[
                action("pair", false, None),
                action("teleport", false, None),
                blank,
                action("do_it", false, None),
                action("archive", false, None),
                action("keep", false, None),
                action("undo", false, None),
            ],
            false,
            false,
        );
        assert_eq!(ids(&d), ["pair", "do_it", "archive", "keep", "undo"]);
        assert!(!d.signs_elsewhere);
    }

    #[test]
    fn connect_an_app_is_drawn_first_only_where_the_page_opens_connect_apps_and_never_posted() {
        // A writer the taf couldn't answer with no app: tafs cloud's order, Connect an app first.
        let cant_do = [
            action("connect_app", false, None),
            action("send", true, Some("Send this reply to Cara")),
            action("edit", false, None),
            action("reply_myself", true, Some("Send this reply to Cara")),
            action("close", false, None),
        ];
        let opens = drawn(&cant_do, false, true);
        assert_eq!(ids(&opens), ["connect_app", "close"]);
        assert!(opens.signs_elsewhere);
        assert_eq!(ids(&drawn(&cant_do, false, false)), ["close"]);
        assert_eq!(
            ids(&drawn(&cant_do, true, true)),
            ["connect_app", "send", "edit", "reply_myself", "close"]
        );
        assert_eq!(APP_ONLY, ["edit", "connect_app"]);
        assert!(!SIGNED.contains(&"connect_app"));
    }

    #[test]
    fn the_reason_shows_only_as_the_tafs_with_its_label() {
        let p = |by: &str, label: &str, text: &str| CaseProposal {
            kind: "draft".into(),
            reason: Some(CaseReason {
                by: by.into(),
                label: label.into(),
                text: text.into(),
            }),
            draft: None,
            concerns: None,
        };
        assert!(reason_shown(Some(&p("taf", "Note from Refunds", "Charged twice."))).is_some());
        assert!(reason_shown(Some(&p("tafs", "Note from Refunds", "Charged twice."))).is_none());
        assert!(reason_shown(Some(&p("taf", "", "Charged twice."))).is_none());
        assert!(reason_shown(Some(&p("taf", "Note from Refunds", " "))).is_none());
        assert!(reason_shown(None).is_none());
    }

    #[test]
    fn bodies_and_paths() {
        assert_eq!(body("close", None), br#"{"action":"close"}"#);
        assert_eq!(body("do_it", Some("  ")), br#"{"action":"do_it"}"#);
        assert_eq!(
            body("do_it", Some(" Refund it ")),
            br#"{"action":"do_it","say":"Refund it"}"#
        );
        assert_eq!(list_path("taf a"), "/v1/tafs/taf%20a/cases");
        assert_eq!(case_path("t1", "c/1"), "/v1/tafs/t1/cases/c%2F1");
        assert_eq!(action_path("t1", "c1"), "/v1/tafs/t1/cases/c1/actions");
    }

    #[test]
    fn a_case_reads_bare_or_under_case_and_a_list_reads_empty() {
        let bare = br#"{"id":"c1","door":"email","from":"ben@x.example","status":"handled","actions":[{"id":"archive","label":"Archive"}]}"#;
        let c = read_case(bare).unwrap();
        assert_eq!(
            (c.id.as_str(), c.who()),
            ("c1", "ben@x.example".to_string())
        );
        let wrapped = br#"{"case":{"id":"c2","door":"email","from":"a@x.example","name":" Ana ","status":"closed"}}"#;
        assert_eq!(read_case(wrapped).unwrap().who(), "Ana");
        assert!(read_case(b"{}").is_none());
        assert_eq!(read_list(b"{}").unwrap().cases, vec![]);
        assert!(read_list(b"[").is_none());
    }

    #[test]
    fn a_message_has_its_attachments_count_and_names_as_served() {
        let c = read_case(br#"{"id":"c1","door":"email","from":"a@x.example","status":"waiting_on_you","messages":[
            {"dir":"in","from":"a@x.example","text":"See attached","attachments":2,"attachment_names":["a.pdf"]},
            {"dir":"in","from":"a@x.example"}]}"#).unwrap();
        assert_eq!(
            (
                c.messages[0].attachments,
                c.messages[0].attachment_names.as_slice()
            ),
            (2, ["a.pdf".to_string()].as_slice())
        );
        assert_eq!(c.messages[1].attachments, 0);
    }

    #[test]
    fn concerns_read_leniently_and_one_that_cant_be_read_is_said() {
        let w = WordBook::load(&WordBook::default_root(), "en").unwrap();
        let unread_line = w.line("door.held_reason_unread").unwrap();
        let read = |concerns: Value| {
            let p: CaseProposal =
                serde_json::from_value(serde_json::json!({"kind": "draft", "concerns": concerns}))
                    .unwrap();
            (p.concerns(), concerns_shown(&w, Some(&p)))
        };
        let none: Vec<String> = Vec::new();
        assert_eq!(read(Value::Null), ((none.clone(), false), none.clone()));
        assert_eq!(
            read(serde_json::json!([])),
            ((none.clone(), false), none.clone())
        );
        assert_eq!(
            read(serde_json::json!("it names google drive")),
            ((none.clone(), true), vec![unread_line.clone()])
        );
        assert_eq!(
            read(serde_json::json!([
                "it names \u{202E}google drive",
                5,
                "  "
            ]))
            .1,
            ["it names google drive".to_string(), unread_line]
        );
        assert_eq!(
            read(serde_json::json!(["it links\na site"])).0,
            (vec!["it links a site".to_string()], false)
        );
        let bare: CaseProposal =
            serde_json::from_value(serde_json::json!({"kind": "draft"})).unwrap();
        assert_eq!(bare.concerns(), (none, false));
        assert!(concerns_shown(&w, None).is_empty());
    }

    fn page(handle: &str, ids: &[&str], older: Option<&str>) -> Vec<u8> {
        let messages: Vec<String> = ids
            .iter()
            .map(|id| format!(r#"{{"id": "{id}", "dir": "in", "from": "ben@partner.example", "text": "{id}", "at": "2026-12-15T09:00:00Z"}}"#))
            .collect();
        let older = older
            .map(|o| format!(r#", "older": "{o}""#))
            .unwrap_or_default();
        format!(
            r#"{{"case": {{"id": "c1", "handle": "{handle}", "door": "email", "from": "ben@partner.example", "status": "working", "messages": [{}]{older}}}}}"#,
            messages.join(", ")
        )
        .into_bytes()
    }

    fn texts(c: &CaseView) -> Vec<&str> {
        c.messages
            .iter()
            .filter_map(|m| m.text.as_deref())
            .collect()
    }

    #[test]
    fn a_case_reads_its_handle_and_where_its_earlier_messages_are() {
        let c = read_case(&page("Case 12", &["m21", "m22"], Some("20"))).unwrap();
        assert_eq!(c.handle.as_deref(), Some("Case 12"));
        assert_eq!(c.older.as_deref(), Some("20"));
        assert_eq!(c.messages[0].id.as_deref(), Some("m21"));
        // A case from before handles, and its whole thread: neither.
        let whole = read_case(
            br#"{"id": "c1", "door": "email", "from": "x@y.example", "status": "working"}"#,
        )
        .unwrap();
        assert_eq!((whole.handle, whole.older), (None, None));
        let rows = read_list(br#"{"cases": [{"id": "c1", "handle": "Case 3", "door": "email", "from": "x@y.example", "status": "working", "at": "2026-12-15T09:00:00Z"}]}"#).unwrap();
        assert_eq!(rows.cases[0].handle.as_deref(), Some("Case 3"));
    }

    /// A long thread: its newest 20, then the 20 before them, read with the `older` tafs cloud gave,
    /// go above, oldest first, each message once; the thread is whole when a read names no `older`.
    #[test]
    fn the_20_before_go_above_once_each_and_the_thread_ends_with_no_older() {
        let newest: Vec<String> = (20..40).map(|n| format!("m{n:02}")).collect();
        let before: Vec<String> = (0..21).map(|n| format!("m{n:02}")).collect();
        let shown = read_case(&page(
            "Case 12",
            &newest.iter().map(String::as_str).collect::<Vec<_>>(),
            Some("20"),
        ))
        .unwrap();
        let earlier = read_case(&page(
            "Case 12",
            &before.iter().map(String::as_str).collect::<Vec<_>>(),
            None,
        ))
        .unwrap();
        let both = shown.with_earlier(earlier);
        let want: Vec<String> = (0..40).map(|n| format!("m{n:02}")).collect();
        assert_eq!(
            texts(&both),
            want.iter().map(String::as_str).collect::<Vec<_>>()
        );
        assert_eq!(both.older, None);
        assert_eq!(
            case_page_path("t 1", "c/1", Some("20")),
            "/v1/tafs/t%201/cases/c%2F1?older=20"
        );
        assert_eq!(case_page_path("t1", "c1", None), case_path("t1", "c1"));
    }
}
