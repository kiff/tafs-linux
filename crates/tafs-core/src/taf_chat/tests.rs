use super::*;
use crate::coach_send::{message_body, sent, steer_body, steered};

fn en() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

fn at(s: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
}

fn fixture(name: &str) -> Vec<u8> {
    let path = format!("{}/../tafs-app/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    serde_json::to_vec(&file["answer"]).unwrap()
}

fn thread(json: &str) -> Option<TafThread> {
    TafThread::read(json.as_bytes())
}

fn owner(text: &str, at_: &str, session: &str) -> String {
    format!(
        r#"{{"at":"{at_}","from":"owner","kind":"message","text":"{text}","session":"{session}"}}"#
    )
}

fn taf(text: &str, at_: &str, session: &str) -> String {
    format!(
        r#"{{"at":"{at_}","from":"taf","kind":"message","text":"{text}","session":"{session}"}}"#
    )
}

fn chat_of(json: &str) -> TafChat {
    let mut c = TafChat::new("taf-1");
    c.took(&en(), thread(json).unwrap(), at("2026-11-16T10:00:00Z"));
    c
}

#[test]
fn the_conversation_is_the_live_chat_s() {
    assert_eq!(
        conversation_path("taf 1"),
        "/v1/tafs/taf%201/conversation?spoken_turns=1"
    );
    // A taf's message goes into its live chat: no session, no new chat.
    let body: Value =
        serde_json::from_slice(&message_body("Hi", &ChatTarget::default(), &[], None)).unwrap();
    assert_eq!(body, serde_json::json!({"text": "Hi"}));
    // Files go with it by their ids (`MessageBody.attachments`), none when there are none.
    let file = crate::coach::Attachment {
        id: "att_1".into(),
        kind: "image".into(),
        media_type: "image/jpeg".into(),
        name: "receipt.jpg".into(),
        size: 10,
    };
    let body: Value =
        serde_json::from_slice(&message_body("", &ChatTarget::default(), &[file], None)).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"text": "", "attachments": ["att_1"]})
    );
}

#[test]
fn the_fixture_reads_as_the_ipad_reads_it() {
    let t = TafThread::read(&fixture("taf-chat.json")).unwrap();
    // A message sent with a file: the file goes with it, by its id, name and kind.
    let sent = t
        .messages
        .iter()
        .find(|m| !m.attachments.is_empty())
        .unwrap();
    assert_eq!(sent.attachments[0].id, "att_label");
    assert_eq!(sent.attachments[0].media_type, "image/jpeg");
    assert_eq!(t.messages.len(), 8);
    assert_eq!(t.working, None);
    assert_eq!(
        t.capped,
        Some(Capped {
            run: "run7".into(),
            stop: "cost_cap".into()
        })
    );
    // Only the ask_coach card: a taf's other cards aren't drawn.
    assert_eq!(t.ask_coach.len(), 1);
    assert_eq!(t.ask_coach[0].id, "raise-limit");
    assert_eq!(t.ask_coach[0].session, "sesn_9");
    let s = t.steering.unwrap();
    assert_eq!(s.not_sent.len(), 1);
    assert!(s.over());
    let w = TafThread::read(&fixture("taf-chat-working.json")).unwrap();
    assert_eq!(w.working.as_deref(), Some("sesn_9"));
    assert_eq!(w.working_run.as_deref(), Some("run8"));
    assert_eq!(
        w.steering.unwrap().held.unwrap().text,
        "Then tell me the total"
    );
}

#[test]
fn the_messages_and_working_are_strict() {
    let m = owner("Hi", "2026-11-16T09:00:00Z", "s");
    assert!(thread(&format!(r#"{{"messages":[{m}]}}"#)).is_some());
    // No messages, or one it can't read: no thread.
    assert!(thread("{}").is_none());
    assert!(
        thread(r#"{"messages":[{"at":"2026-11-16T09:00:00Z","from":"owner","text":"Hi"}]}"#)
            .is_none()
    );
    // `working` is read whole when it's there.
    assert!(thread(&format!(
        r#"{{"messages":[{m}],"working":{{"session":1}}}}"#
    ))
    .is_none());
    assert!(thread(&format!(
        r#"{{"messages":[{m}],"working":{{"session":"s","run":2}}}}"#
    ))
    .is_none());
    assert!(thread(&format!(r#"{{"messages":[{m}],"working":null}}"#))
        .unwrap()
        .working
        .is_none());
    let w = thread(&format!(
        r#"{{"messages":[{m}],"working":{{"session":"s"}}}}"#
    ))
    .unwrap();
    assert_eq!((w.working.as_deref(), w.working_run), (Some("s"), None));
}

#[test]
fn the_steering_the_stop_and_the_cards_are_lenient() {
    let m = owner("Hi", "2026-11-16T09:00:00Z", "s");
    // A steering or a stop it can't read is none, never the thread.
    let t = thread(&format!(
        r#"{{"messages":[{m}],"steering":{{"run":"r"}},"stopped":{{"run":"r"}},"capped":7}}"#
    ))
    .unwrap();
    assert_eq!((t.steering, t.capped), (None, None));
    // `stopped` names any stop; `capped` stands in for it from an older tafs cloud.
    let t = thread(&format!(
        r#"{{"messages":[{m}],"stopped":{{"run":"r","stop":"max_token"}},"capped":{{"run":"r","stop":"cost_cap"}}}}"#
    ))
    .unwrap();
    assert_eq!(t.capped.unwrap().stop, "max_token");
    let t = thread(&format!(
        r#"{{"messages":[{m}],"stopped":{{"run":"r"}},"capped":{{"run":"r","stop":"turn_cap"}}}}"#
    ))
    .unwrap();
    assert_eq!(t.capped.unwrap().stop, "turn_cap");
    // Each card leniently: another kind, blank words or a time it can't read leave it out.
    let card = |kind: &str, text: &str, at_: &str| {
        format!(
            r#"{{"at":"{at_}","session":"s","component":{{"type":"{kind}","id":"c","text":"{text}"}}}}"#
        )
    };
    let t = thread(&format!(
        r#"{{"messages":[{m}],"components":[{},{},{},{},{{"at":"2026-11-16T09:00:00Z"}}]}}"#,
        card("ask_coach", "Raise it", "2026-11-16T09:00:01Z"),
        card("ask_coach", "  ", "2026-11-16T09:00:01Z"),
        card("confirm", "Go?", "2026-11-16T09:00:01Z"),
        card("ask_coach", "Raise it", "yesterday"),
    ))
    .unwrap();
    assert_eq!(t.ask_coach.len(), 1);
    assert_eq!(t.ask_coach[0].text, "Raise it");
    // A card with no session is the thread's own; one whose session isn't words, none.
    let t = thread(&format!(
        r#"{{"messages":[{m}],"components":[{{"at":"2026-11-16T09:00:01Z","component":{{"type":"ask_coach","id":"c","text":"x"}}}},{{"at":"2026-11-16T09:00:01Z","session":3,"component":{{"type":"ask_coach","id":"d","text":"x"}}}}]}}"#
    ))
    .unwrap();
    assert_eq!(t.ask_coach.len(), 1);
    assert_eq!(t.ask_coach[0].session, "");
    // `components` itself must be a list.
    assert!(thread(&format!(r#"{{"messages":[{m}],"components":{{}}}}"#)).is_none());
}

#[test]
fn a_cap_shows_only_once_nothing_is_at_work_and_a_stop_is_over_at_once() {
    let w = en();
    let mut c = chat_of(std::str::from_utf8(&fixture("taf-chat.json")).unwrap());
    assert_eq!(c.capped.as_deref(), Some("cost_cap"));
    let lines = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: false,
        },
        &[],
        at("2026-11-16T10:00:00Z"),
    )
    .unwrap();
    assert!(lines
        .capped
        .unwrap()
        .starts_with("Rae stopped: this task would cost more"));
    // At work: no cap.
    c.took(
        &w,
        TafThread::read(&fixture("taf-chat-working.json")).unwrap(),
        at("2026-11-16T10:03:00Z"),
    );
    assert_eq!(c.capped, None);
    assert!(c.thinking());
    // Stopped here: over at once, though tafs cloud still says it works.
    assert_eq!(c.stop().as_deref(), Some("sesn_9"));
    c.stopped("sesn_9");
    assert!(!c.thinking());
    assert_eq!(c.ended, Some(Ended::Stopped));
    // Once tafs cloud no longer has it at work, the stop is done with.
    let mut idle = TafThread::read(&fixture("taf-chat-working.json")).unwrap();
    idle.working = None;
    c.took(&w, idle, at("2026-11-16T10:04:00Z"));
    assert_eq!(c.stopped, None);
}

#[test]
fn stop_takes_the_session_at_work_else_the_thread_s_latest() {
    let mut c = chat_of(&format!(
        r#"{{"messages":[{},{}]}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s1"),
        taf("Hello", "2026-11-16T09:00:05Z", "s2")
    ));
    c.awaiting = Some(at("2026-11-16T09:59:00Z"));
    assert_eq!(c.stop().as_deref(), Some("s2"));
    assert_eq!(c.awaiting, None);
    assert_eq!(TafChat::default().stop(), None);
}

#[test]
fn what_a_run_never_read_shows_once_as_not_sent() {
    let w = en();
    let mut c = chat_of(std::str::from_utf8(&fixture("taf-chat.json")).unwrap());
    assert_eq!(c.unsent.len(), 1);
    assert_eq!(c.unsent[0].text, "And skip 4412 too");
    assert_eq!(c.unsent[0].why, "You stopped it before it read this.");
    // Read again: not again.
    c.took(
        &w,
        TafThread::read(&fixture("taf-chat.json")).unwrap(),
        at("2026-11-16T10:01:00Z"),
    );
    assert_eq!(c.unsent.len(), 1);
    // What a run that's over listed unread, in the app's words: stopped, or ended.
    let m = owner("Go", "2026-11-16T09:00:00Z", "s");
    let unread = |status: &str| {
        chat_of(&format!(
            r#"{{"messages":[{m}],"steering":{{"run":"r","status":"{status}","untaken":[{{"text":"and more","at":"2026-11-16T09:00:01Z"}}]}}}}"#
        ))
        .unwrap_why()
    };
    assert_eq!(
        unread("CANCELLED"),
        vec!["You stopped it before it read this."]
    );
    assert_eq!(
        unread("COMPLETED"),
        vec!["It wasn't read before the work ended."]
    );
    assert!(unread("RUNNING").is_empty());
}

trait Whys {
    fn unwrap_why(&self) -> Vec<String>;
}

impl Whys for TafChat {
    fn unwrap_why(&self) -> Vec<String> {
        self.unsent.iter().map(|u| u.why.clone()).collect()
    }
}

#[test]
fn send_goes_now_or_to_the_run_at_work() {
    let w = en();
    let now = at("2026-11-16T10:05:00Z");
    let mut c = chat_of(std::str::from_utf8(&fixture("taf-chat.json")).unwrap());
    assert_eq!(c.submit(&w, "   ", now).unwrap(), Submit::Stay);
    // Too long: it stays in the box, with why.
    let long = "a".repeat(CHAT_LIMIT + 1);
    assert_eq!(c.submit(&w, &long, now).unwrap(), Submit::Stay);
    assert_eq!(
        c.error.as_deref(),
        Some("That's longer than 2,000 characters. Say it in fewer words.")
    );
    let Submit::Send(d) = c.submit(&w, " Refund 4410 ", now).unwrap() else {
        panic!("a message")
    };
    assert_eq!(d.text, "Refund 4410");
    assert_eq!(d.target, ChatTarget::default());
    assert_eq!(c.error, None);
    // Shown at once, after the thread's latest, faded until tafs cloud's copy comes.
    let mine = c.thread.messages.last().unwrap();
    assert_eq!((mine.session.as_str(), mine.at), (PENDING, now));
    // One at a time: while it goes, words go to the run, and with no run yet they stay.
    assert!(c.sending);
    assert_eq!(c.submit(&w, "more", now).unwrap(), Submit::Stay);
    c.delivered(
        &d,
        &sent(br#"{"session":"sesn_9","new_session":false,"message":{"id":"run9.in"}}"#).unwrap(),
        now,
    );
    assert_eq!(c.awaiting, Some(now));
    assert!(c.thinking());
    // tafs cloud's copy takes its place by its id, whatever its time.
    let mut t = TafThread::read(&fixture("taf-chat.json")).unwrap();
    t.messages.push(ChatMessage {
        at: at("2026-11-16T10:04:59Z"),
        server_id: Some("run9.in".into()),
        session: "sesn_9".into(),
        ..mine_like("Refund 4410")
    });
    t.working = Some("sesn_9".into());
    t.working_run = Some("run9".into());
    c.took(&w, t, now);
    assert_eq!(
        c.thread
            .messages
            .iter()
            .filter(|m| m.text == "Refund 4410")
            .count(),
        1
    );
    // At work: Send writes to its run.
    assert!(matches!(
        c.submit(&w, "and 4411", now).unwrap(),
        Submit::Steer { run, text, client_id }
            if run == "run9" && text == "and 4411" && client_id.len() == 36
    ));
}

fn mine_like(text: &str) -> ChatMessage {
    ChatMessage {
        at: at("2026-11-16T10:00:00Z"),
        from: From::Owner,
        kind: MessageKind::Message,
        text: text.into(),
        session: PENDING.into(),
        door: None,
        work: None,
        attachments: vec![],
        server_id: None,
        answers: None,
        delivered: None,
        counted: None,
        refused: None,
        page_turn: false,
    }
}

#[test]
fn words_written_to_the_run_show_at_once() {
    let w = en();
    let now = at("2026-11-16T10:05:00Z");
    let mut c = chat_of(std::str::from_utf8(&fixture("taf-chat-working.json")).unwrap());
    let body: Value = serde_json::from_slice(&steer_body("run8", "and 4411", None)).unwrap();
    assert_eq!(
        body,
        serde_json::json!({"run": "run8", "text": "and 4411", "hold": true})
    );
    c.steered(
        "run8",
        "and 4411",
        &steered(br#"{"status":"RUNNING"}"#).unwrap(),
        now,
    );
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: false,
        },
        &[],
        now,
    )
    .unwrap();
    assert_eq!(
        l.steering,
        vec![
            (
                "Leave out orders from Spain".to_string(),
                "Rae reads this at its next step".to_string()
            ),
            (
                "and 4411".to_string(),
                "Rae reads this at its next step".to_string()
            ),
        ]
    );
    assert_eq!(
        l.queued,
        Some((
            "Then tell me the total".into(),
            "Waits until it's done, then goes as your next message".into()
        ))
    );
    // Kept, and sent at once as the next message: awaited.
    c.awaiting = None;
    c.steered(
        "run8",
        "x",
        &steered(br#"{"sent":{"run":"run10","session":"sesn_9"},"held":{"text":"x","at":"2026-11-16T10:05:00Z"}}"#).unwrap(),
        now,
    );
    assert_eq!(c.awaiting, Some(now));
    assert_eq!(
        c.thread
            .steering
            .as_ref()
            .unwrap()
            .held
            .as_ref()
            .unwrap()
            .text,
        "x"
    );
    // A run that's paused reads it when it carries on; with no name, "It".
    c.thread.steering.as_mut().unwrap().status = "PAUSED".into();
    let l = lines(
        &w,
        &c,
        &Whose {
            name: None,
            ask_coach: false,
        },
        &[],
        now,
    )
    .unwrap();
    assert_eq!(l.steering[0].1, "It reads this when it carries on");
}

#[test]
fn a_refusal_shows_as_the_ipad_shows_it() {
    let w = en();
    let r = |status: u16, body: &str| Refusal::read(status, body.as_bytes());
    // Too many too fast, with no words of tafs cloud's: the app's, kept as not sent.
    assert_eq!(
        refused(&w, &r(429, "{}"), "Rae", false).unwrap(),
        SendRefused::NotSent {
            why: "That's a lot of messages in a few minutes. Give Rae a moment, then try again."
                .into(),
            halted: None,
            busy: true
        }
    );
    // A refusal with words says them, as they are: a halt too.
    assert_eq!(
        refused(&w, &r(429, r#"{"words":"Slow down"}"#), "Rae", false).unwrap(),
        SendRefused::NotSent {
            why: "Slow down".into(),
            halted: None,
            busy: false
        }
    );
    assert_eq!(
        refused(
            &w,
            &r(
                409,
                r#"{"error":"halted","words":"Rae is halted. Resume it to send.","halted":"taf"}"#
            ),
            "Rae",
            false
        )
        .unwrap(),
        SendRefused::NotSent {
            why: "Rae is halted. Resume it to send.".into(),
            halted: Some("taf".into()),
            busy: false
        }
    );
    assert_eq!(
        refused(
            &w,
            &r(403, r#"{"code":"ai_consent_required"}"#),
            "Rae",
            false
        )
        .unwrap(),
        SendRefused::Consent
    );
    assert_eq!(
        refused(
            &w,
            &r(
                409,
                r#"{"code":"credits_used_up","words":"Your credits are used up."}"#
            ),
            "Rae",
            true
        )
        .unwrap(),
        SendRefused::Box("Your credits are used up.".into())
    );
    // More than tafs cloud holds: its error as it is, the words back in the box.
    assert_eq!(
        refused(
            &w,
            &r(
                409,
                r#"{"code":"held_full","error":"Up to 10 messages can wait."}"#
            ),
            "Rae",
            true
        )
        .unwrap(),
        SendRefused::Box("Up to 10 messages can wait.".into())
    );
    // On a message, held_full is any refusal.
    assert_eq!(
        refused(
            &w,
            &r(
                409,
                r#"{"code":"held_full","error":"Up to 10 messages can wait."}"#
            ),
            "Rae",
            false
        )
        .unwrap(),
        SendRefused::NotSent {
            why: "Up to 10 messages can wait.".into(),
            halted: None,
            busy: false
        }
    );
    assert_eq!(
        refused(&w, &r(500, "nope"), "Rae", false).unwrap(),
        SendRefused::NotSent {
            why: "tafs cloud answered 500".into(),
            halted: None,
            busy: false
        }
    );
}

#[test]
fn not_sent_rows_and_a_halt_this_computer_cant_resume() {
    let w = en();
    let now = at("2026-11-16T10:05:00Z");
    let mut c = chat_of(&format!(
        r#"{{"messages":[{}]}}"#,
        taf("Hello", "2026-11-16T09:00:00Z", "s")
    ));
    let d = c.deliver("Refund 4410", now).unwrap();
    c.not_sent(
        &d,
        "Rae is halted. Resume it to send.",
        Some("taf".into()),
        false,
        Some(409),
        now,
    );
    assert!(!c.sending);
    assert!(c.thread.messages.iter().all(|m| m.session != PENDING));
    let d = c.deliver("Refund 4411", now).unwrap();
    c.not_sent(&d, "Rae is halted", None, false, None, now);
    let d = c.deliver("Refund 4412", now).unwrap();
    c.not_sent(&d, "It didn't reach tafs cloud.", None, false, None, now);
    let whose = Whose {
        name: Some("Rae"),
        ask_coach: false,
    };
    let l = lines(&w, &c, &whose, &[], now).unwrap();
    // A halt tafs cloud names: its words, and in Resume's place why this computer can't.
    let halt = &l.unsent[0];
    assert_eq!(halt.note, "Not sent · Rae is halted. Resume it to send.");
    assert!(halt.halted && halt.cant.is_some() && halt.edit.is_none());
    assert_eq!(halt.retry.as_deref(), Some("Retry"));
    // An older tafs cloud's halt, by its words: that it's halted, and nothing reaches it.
    let old = &l.unsent[1];
    assert_eq!(old.note, "Rae is halted");
    assert!(old.resume_note.is_some() && old.cant.is_some() && old.retry.is_none());
    let plain = &l.unsent[2];
    assert_eq!(plain.note, "Not sent · It didn't reach tafs cloud.");
    assert_eq!(
        (plain.edit.as_deref(), plain.retry.as_deref()),
        (Some("Edit"), Some("Retry"))
    );
    assert!(plain.cant.is_none());
    // Each has its menu, Copy and Delete.
    assert!(l
        .unsent
        .iter()
        .all(|u| (u.copy.as_str(), u.delete.as_str()) == ("Copy", "Delete")));
    // Edit takes it out, its words back in the box.
    assert_eq!(c.edit(c.unsent[2].id).as_deref(), Some("Refund 4412"));
    assert_eq!(c.unsent.len(), 2);
    // Delete takes one out, not sent; the others stay in their order.
    let gone = c.unsent[1].id;
    c.discard(gone);
    assert_eq!(c.unsent.len(), 1);
    assert_eq!(c.unsent[0].text, "Refund 4410");
    // Retry takes it out of its place; not taken, it goes back there.
    let (i, u) = c.retry(c.unsent[0].id).unwrap();
    assert!(c.unsent.is_empty());
    c.retry_back(i, u);
    assert_eq!(c.unsent[0].text, "Refund 4410");
}

#[test]
fn a_message_that_goes_takes_a_too_fast_one_away() {
    let now = at("2026-11-16T10:05:00Z");
    let mut c = chat_of(&format!(
        r#"{{"messages":[{}]}}"#,
        taf("Hello", "2026-11-16T09:00:00Z", "s")
    ));
    let d = c.deliver("one", now).unwrap();
    c.not_sent(&d, "too many", None, true, Some(429), now);
    let d = c.deliver("two", now).unwrap();
    c.delivered(
        &d,
        &sent(br#"{"session":"s","new_session":false}"#).unwrap(),
        now,
    );
    assert!(c.unsent.is_empty());
    // A retry kept again still owes its steering row.
    let mut c = chat_of(std::str::from_utf8(&fixture("taf-chat.json")).unwrap());
    let (_, u) = c.retry(c.unsent[0].id).unwrap();
    let left = c.unsent.len();
    c.steer_not_sent(&u.text, ("id", None), "again", None, false, now);
    c.retry_kept(left, &u);
    assert_eq!(c.unsent[0].settle, u.settle);
    // Still owed: not remembered across launches.
    assert!(c.taken.is_empty());
}

#[test]
fn the_wait_ends_with_an_answer_work_or_two_minutes() {
    let w = en();
    let since = at("2026-11-16T09:00:00Z");
    let json = format!(
        r#"{{"messages":[{}]}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s")
    );
    let mut c = chat_of(&json);
    c.awaiting = Some(since);
    c.took(&w, thread(&json).unwrap(), at("2026-11-16T09:01:00Z"));
    assert!(c.awaiting.is_some());
    c.took(&w, thread(&json).unwrap(), at("2026-11-16T09:02:01Z"));
    assert!(c.awaiting.is_none());
    c.awaiting = Some(since);
    let answered = format!(
        r#"{{"messages":[{},{}]}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s"),
        taf("Hello", "2026-11-16T09:00:03Z", "s")
    );
    c.took(&w, thread(&answered).unwrap(), at("2026-11-16T09:00:10Z"));
    assert!(c.awaiting.is_none());
}

/// Attack: somebody writes while their taf's card waits, and the chat isn't read again: "reads this when it carries on" stands there
/// after it carried on, and its answer isn't shown until they come back.
#[test]
fn what_a_paused_run_holds_is_followed_until_it_was_read_or_the_run_is_over() {
    let held = |status: &str, untaken: &str| {
        chat_of(&format!(
            r#"{{"messages":[{},{}],"steering":{{"run":"r","status":"{status}","untaken":[{untaken}]}}}}"#,
            owner("Hi", "2026-11-16T09:00:00Z", "s"),
            taf("Shall I?", "2026-11-16T09:00:03Z", "s")
        ))
    };
    let one = r#"{"text":"is it done?","at":"2026-11-16T09:01:00Z"}"#;
    let c = held("PAUSED", one);
    assert!(!c.awaiting_reply() && !c.thinking());
    assert!(c.follows());
    assert_eq!(c.followed_for(), crate::follow::COACH_CARD_WINDOW);
    // Followed by what it holds: a second message begins the window again.
    let two = held(
        "PAUSED",
        &format!(r#"{one},{{"text":"well?","at":"2026-11-16T09:05:00Z"}}"#),
    );
    assert!(c.to_follow().is_some() && two.to_follow() != c.to_follow());
    // Held to go next: the run is over, and it's the next read that sends it on.
    let next = chat_of(&format!(
        r#"{{"messages":[{},{}],"steering":{{"run":"r","status":"COMPLETED","untaken":[],"held":{one}}}}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s"),
        taf("Done.", "2026-11-16T09:00:03Z", "s")
    ));
    assert!(next.follows() && next.to_follow().is_some());
    assert_eq!(next.followed_for(), crate::follow::COACH_CARD_WINDOW);
    // Read by now, or the run is over: nothing to follow.
    for over in [
        held("PAUSED", ""),
        held("COMPLETED", one),
        held("CANCELLED", one),
    ] {
        assert!(!over.follows());
        assert_eq!(over.to_follow(), None);
        assert_eq!(over.followed_for(), crate::follow::CHAT_WINDOW);
    }
}

#[test]
fn reads_follow_the_owners_last_message_while_the_taf_owes_an_answer() {
    let mut c = chat_of(&format!(
        r#"{{"messages":[{}]}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s")
    ));
    assert!(c.awaiting_reply());
    let first = c.to_follow();
    assert!(first.is_some());
    // Another message: that one is followed, its window from the start (`follow`'s tests).
    c.thread.messages.push(mine_like("again"));
    assert!(c.to_follow().is_some() && c.to_follow() != first);
    assert_eq!(polls().step_now(), crate::follow::CHAT[0]);
    // Answered and idle: no reads.
    let c = chat_of(&format!(
        r#"{{"messages":[{},{}]}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s"),
        taf("Hello", "2026-11-16T09:00:03Z", "s")
    ));
    assert_eq!(c.to_follow(), None);
    // Nothing of the owner's to follow: no reads, as the iPad's.
    let c = chat_of(r#"{"messages":[],"working":{"session":"s","run":"r"}}"#);
    assert!(c.thinking());
    assert_eq!(c.to_follow(), None);
}

#[test]
fn a_held_card_goes_after_the_words_that_ask_for_it_and_waits_for_them() {
    let json = format!(
        r#"{{"messages":[{},{},{}]}}"#,
        owner("Refund 4410", "2026-11-16T09:00:00Z", "s"),
        taf("It waits for your approval.", "2026-11-16T09:00:30Z", "s"),
        taf("Anything else?", "2026-11-16T09:00:31Z", "s")
    );
    let t = thread(&json).unwrap();
    let held = vec![("call-1".to_string(), at("2026-11-16T09:00:10Z"))];
    let ids: Vec<String> = items(&t, &held, at("2026-11-16T09:01:00Z"))
        .iter()
        .map(Item::id)
        .collect();
    assert_eq!(ids.len(), 4);
    assert!(ids[..3].iter().all(|i| i.starts_with("m|")), "{ids:?}");
    assert_eq!(ids.last().unwrap(), "k|call-1", "past that turn's words");
    // Only past that turn's words: another session's after them stay below the card.
    let json = format!(
        r#"{{"messages":[{},{},{}]}}"#,
        owner("Refund 4410", "2026-11-16T09:00:00Z", "s"),
        taf("It waits for you.", "2026-11-16T09:00:30Z", "s"),
        taf("Scheduled report", "2026-11-16T09:00:40Z", "sched")
    );
    let t = thread(&json).unwrap();
    let held = vec![("call-1".to_string(), at("2026-11-16T09:00:10Z"))];
    let it = items(&t, &held, at("2026-11-16T09:10:00Z"));
    assert!(matches!(it[2], Item::Held { .. }));
    assert!(matches!(it[3], Item::Message(m) if m.session == "sched"));
    // Held after the owner's last message, with no words since: hidden for 45 s, then shown.
    let json = format!(
        r#"{{"messages":[{}]}}"#,
        owner("Refund 4410", "2026-11-16T09:00:00Z", "s")
    );
    let t = thread(&json).unwrap();
    let held = vec![("call-1".to_string(), at("2026-11-16T09:00:10Z"))];
    assert_eq!(items(&t, &held, at("2026-11-16T09:00:54Z")).len(), 1);
    assert_eq!(items(&t, &held, at("2026-11-16T09:00:55Z")).len(), 2);
    // The same key twice: once.
    let held = vec![
        ("call-1".to_string(), at("2026-11-16T09:00:10Z")),
        ("call-1".to_string(), at("2026-11-16T09:00:11Z")),
    ];
    assert_eq!(items(&t, &held, at("2026-11-16T10:00:00Z")).len(), 2);
}

#[test]
fn the_chat_draws_the_ipad_s_lines() {
    let w = en();
    let now = at("2026-11-16T10:00:00Z");
    let c = chat_of(std::str::from_utf8(&fixture("taf-chat.json")).unwrap());
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: true,
        },
        &[],
        now,
    )
    .unwrap();
    assert_eq!(l.empty, None);
    assert_eq!(l.thinking, None);
    assert_eq!(l.menu.0, "Send again");
    // A time under each message but a run's start, which has its own.
    assert!(l.lines.iter().all(|x| match x {
        Line::Owner { sent, .. } | Line::Taf { sent, .. } => sent.is_some(),
        _ => true,
    }));
    let mut kinds = l.lines.iter();
    // The day's header over the first message; the rest of the thread is the same day.
    assert_eq!(kinds.next(), Some(&Line::Day("Today".into())));
    assert!(
        matches!(kinds.next(), Some(Line::Kickoff(k)) if k.ends_with("· Work the refund queue: every open refund request since your last run."))
    );
    match kinds.next() {
        Some(Line::Taf {
            delivered,
            counted,
            refused,
            stamp,
            ..
        }) => {
            assert_eq!(
                delivered.as_deref(),
                Some("Sent to Google Sheets · Refunds 2026")
            );
            assert_eq!(
                counted.as_deref(),
                Some("From the Record — done: 3 · waiting for you: 1")
            );
            assert_eq!((refused, stamp), (&None, &None));
        }
        other => panic!("{other:?}"),
    }
    // An hour and more later, the same day: no header.
    assert!(matches!(
        kinds.next(),
        Some(Line::Owner {
            menu: true,
            stamp: None,
            pending: false,
            ..
        })
    ));
    assert!(matches!(kinds.next(), Some(Line::Taf { .. })));
    assert_eq!(
        kinds.next(),
        Some(&Line::AskCoach {
            text: "Raise Rae's limit for one refund to €200, so orders like 4410 go through without waiting.".into(),
            ask: Some("Ask Coach".into())
        })
    );
    // A door's message: by its door, with no menu; its answer, how it went back.
    assert_eq!(
        kinds.next(),
        Some(&Line::Owner {
            text: "Please refund order 4415, it arrived broken.".into(),
            answered: None,
            stamp: Some("BY EMAIL · ana@example.com".into()),
            menu: false,
            pending: false,
            files: vec![],
            sent: Some(crate::chat_time::time("en", &at("2026-11-16T09:40:00Z"))),
            at: at("2026-11-16T09:40:00Z"),
        })
    );
    assert!(
        matches!(kinds.next(), Some(Line::Taf { stamp: Some((s, false)), .. }) if s == "↩ SENT BACK BY EMAIL · SAME THREAD")
    );
    assert!(matches!(kinds.next(), Some(Line::Owner { .. })));
    match kinds.next() {
        Some(Line::Taf {
            refused: Some(r), ..
        }) => assert_eq!(r.lines().len(), 3),
        other => panic!("{other:?}"),
    }
    assert_eq!(kinds.next(), None);
    assert_eq!(l.unsent.len(), 1);
    // Someone who can't change the taf reads the card alone.
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: false,
        },
        &[],
        now,
    )
    .unwrap();
    assert!(l
        .lines
        .iter()
        .any(|x| matches!(x, Line::AskCoach { ask: None, .. })));
}

#[test]
fn an_empty_chat_says_what_it_s_for_and_the_box_says_who() {
    let w = en();
    let now = at("2026-11-16T10:00:00Z");
    let c = chat_of(r#"{"messages":[]}"#);
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: false,
        },
        &[],
        now,
    )
    .unwrap();
    assert!(l.empty.unwrap().starts_with("Ask Rae what it did"));
    let l = lines(
        &w,
        &c,
        &Whose {
            name: None,
            ask_coach: false,
        },
        &[],
        now,
    )
    .unwrap();
    assert!(l.empty.unwrap().starts_with("Ask it what it did"));
    let k = composer(&w, Some("Rae"), false).unwrap();
    assert_eq!(
        (k.placeholder.as_str(), k.send.as_str(), k.stop.as_str()),
        ("Message Rae", "Send", "Stop")
    );
    let k = composer(&w, Some("Rae"), true).unwrap();
    assert_eq!(
        (k.placeholder.as_str(), k.send.as_str()),
        ("Write the next message", "Send to Rae while it works")
    );
    assert_eq!(
        composer(&w, None, false).unwrap().placeholder,
        "Message your taf"
    );
}

#[test]
fn every_cap_has_its_words_and_door_stamps_say_how_it_went() {
    let w = en();
    for stop in CAP_STOPS {
        assert!(cap_words(&w, stop, "Rae")
            .unwrap()
            .unwrap()
            .starts_with("Rae stopped:"));
    }
    assert_eq!(cap_words(&w, "end_turn", "Rae").unwrap(), None);
    let mark = |reply: Option<&str>, why: Option<&str>| crate::coach::DoorMark {
        app: "whatsapp".into(),
        from: None,
        subject: None,
        reply: reply.map(str::to_string),
        why: why.map(str::to_string),
    };
    assert_eq!(
        door_stamp(&w, &mark(None, None), true).unwrap().0,
        "BY WHATSAPP"
    );
    assert_eq!(
        door_stamp(&w, &mark(None, None), false).unwrap().0,
        "GOES BACK BY WHATSAPP WHEN DONE"
    );
    assert_eq!(
        door_stamp(&w, &mark(Some("not_sent"), Some("No number")), false).unwrap(),
        ("NOT SENT BACK · No number".into(), true)
    );
    assert!(
        halted_words("Halted: resume first")
            && halted_words("Rae is halted")
            && !halted_words("Not halting")
    );
}

#[test]
fn a_taf_s_answer_carries_its_work_folded_in_its_words() {
    let w = en();
    let c = chat_of(std::str::from_utf8(&fixture("taf-chat.json")).unwrap());
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: false,
        },
        &[],
        at("2026-11-16T10:00:00Z"),
    )
    .unwrap();
    let works: Vec<&WorkLines> = l
        .lines
        .iter()
        .filter_map(|x| match x {
            Line::Taf {
                work: Some(work), ..
            } => Some(work),
            _ => None,
        })
        .collect();
    assert_eq!(works.len(), 2);
    let report = works[0];
    assert_eq!(report.summary, "Worked for 12 s");
    let rows: Vec<(&str, Option<&str>)> = report
        .steps
        .iter()
        .map(|r| (r.words.as_str(), r.note.as_deref()))
        .collect();
    // Tries of one step after a failed one are one row; the failure is left out once it worked.
    assert_eq!(
        rows,
        vec![
            ("Reading its notes", None),
            // A connected tool's title is planque's, which this computer doesn't read: its name
            // in KIFF in words, as `KIFFMapping.toolWords` gives it.
            ("Asking KIFF to run list payments k3f9", None),
            ("Asking KIFF to run create refund k3f9", Some("2 tries")),
            ("Checking what waits for you", None),
        ]
    );
    assert!(report
        .steps
        .iter()
        .all(|r| r.status == crate::coach_lines::StepStatus::Done));
    assert_eq!(report.accessible, "Worked for 12 s, 4 steps");
    // The owner's messages and a message without work have none.
    assert!(l
        .lines
        .iter()
        .any(|x| matches!(x, Line::Taf { work: None, .. })));
}

#[test]
fn only_the_taf_s_answers_with_an_id_can_be_reported() {
    let w = en();
    let c = chat_of(std::str::from_utf8(&fixture("taf-chat.json")).unwrap());
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: false,
        },
        &[],
        at("2026-11-16T10:00:00Z"),
    )
    .unwrap();
    let reported: Vec<crate::report::Reported> = l
        .lines
        .iter()
        .filter_map(|x| match x {
            Line::Taf { report, .. } => report.clone(),
            _ => None,
        })
        .collect();
    let ids: Vec<&str> = reported.iter().map(|r| r.message.as_str()).collect();
    assert_eq!(ids, ["run4.3", "run5.2", "door1.2", "run7.4"]);
    assert_eq!(reported[1].session, "sesn_9");
}

#[test]
fn a_streamed_answer_shows_as_written_its_steps_before_its_words() {
    let w = en();
    let rae = Whose {
        name: Some("Rae"),
        ask_coach: false,
    };
    let json = format!(
        r#"{{"messages":[{}]}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s1")
    );
    let mut c = chat_of(&json);
    let now = at("2026-11-16T10:00:00Z");
    let d = c.deliver("Refund order 42", now).unwrap();
    c.streaming(now);
    assert!(c.thinking() && !c.sending);
    let mut f = Following::default();
    let mut take =
        |c: &mut TafChat, e: Event| c.stream_event(&w, &e, Some(&d.local), &mut f).unwrap();
    take(
        &mut c,
        Event::Session {
            session: "s1".into(),
            new_session: false,
            run: Some("run1".into()),
            message: Some("m42".into()),
        },
    );
    assert!(c
        .thread
        .messages
        .iter()
        .any(|m| m.server_id.as_deref() == Some("m42")));
    take(&mut c, Event::Text("Looking it up. ".into()));
    // A tool call: the words so far are done, and the step shows.
    take(
        &mut c,
        Event::Activity {
            tool: "kiff__stripe_refund".into(),
            step: None,
            call: Some("c1".into()),
        },
    );
    take(&mut c, Event::Text("Refunded.".into()));
    let l = lines(&w, &c, &rae, &[], now).unwrap();
    assert_eq!(l.thinking, None);
    let texts: Vec<&str> = l
        .lines
        .iter()
        .filter_map(|x| match x {
            Line::Taf { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, vec!["Looking it up. ", "Refunded."]);
    // Its work block goes before its first words, under the owner's message.
    let (work, place) = l.live.unwrap();
    let first = l
        .lines
        .iter()
        .position(|x| matches!(x, Line::Taf { .. }))
        .unwrap();
    assert_eq!(place, Some(first));
    // The step it began runs until tafs cloud says it ended: it's the line.
    assert_eq!(
        work.line,
        crate::coach_lines::taf_activity_words(&w, "kiff__stripe_refund").unwrap()
    );
    // Its end: failed part-way, after a refund went through, said with what went through.
    take(
        &mut c,
        Event::End {
            status: "ERROR".into(),
            stop: String::new(),
            done: vec![DoneCall {
                tool: "kiff__stripe_refund".into(),
                resource: Some("ch_42".into()),
                invocation: None,
            }],
            code: None,
            words: None,
            retry: Some(false),
        },
    );
    c.stream_over(&f, &d.text);
    c.live_gone();
    assert!(!c.thinking());
    let l = lines(&w, &c, &rae, &[], now).unwrap();
    let (failed, retry) = l.failed.unwrap();
    assert!(
        failed.starts_with("Rae stopped part-way, after this went through: "),
        "{failed}"
    );
    assert!(failed.contains("on ch_42"), "{failed}");
    // The refund went through, and tafs cloud says so: nothing sends the message again.
    assert_eq!(retry, None);
    assert_eq!(c.retry_run(), None);
    assert!(matches!(c.ended, Some(Ended::Failed { .. })));
}

#[test]
fn a_run_stopped_at_its_cap_says_why_and_words_already_recorded_show_once() {
    let w = en();
    let json = format!(
        r#"{{"messages":[{},{}]}}"#,
        owner("Hi", "2026-11-16T09:59:00Z", "s1"),
        taf("Done for today.", "2026-11-16T10:00:05Z", "s1")
    );
    let mut c = chat_of(&json);
    let now = at("2026-11-16T10:00:00Z");
    c.streaming(now);
    let mut f = Following::default();
    for e in [
        Event::Session {
            session: "s1".into(),
            new_session: false,
            run: None,
            message: None,
        },
        Event::Text("Done for".into()),
        Event::End {
            status: "DONE".into(),
            stop: "turn_cap".into(),
            done: vec![],
            code: None,
            words: None,
            retry: None,
        },
    ] {
        c.stream_event(&w, &e, None, &mut f).unwrap();
    }
    // The thread holds those words already: shown there, not twice.
    let it = items_with(&c.thread, &[], c.live.as_ref(), now);
    assert!(!it.iter().any(|i| matches!(i, Item::Streaming { .. })));
    c.stream_over(&f, "Hi");
    assert_eq!(c.capped.as_deref(), Some("turn_cap"));
    assert!(c.ended.is_none() && c.awaiting.is_none());
    // Failed with tafs cloud's words and nothing done: its words alone; none at all: the taf's.
    assert_eq!(
        failed_words(
            &w,
            "Rae",
            &[],
            &HashMap::new(),
            Some("It lost the connection.")
        )
        .unwrap(),
        "It lost the connection."
    );
    assert_eq!(
        failed_words(&w, "Rae", &[], &HashMap::new(), None).unwrap(),
        w.get("work.stopped_part_way_before_finished", &[("taf", "Rae")])
            .unwrap()
    );
}

#[test]
fn a_run_at_work_is_picked_back_up_once_unless_stopped_or_followed() {
    let now = at("2026-11-16T10:03:00Z");
    let working = || {
        let mut c = TafChat::new("taf-1");
        c.took(
            &en(),
            TafThread::read(&fixture("taf-chat-working.json")).unwrap(),
            now,
        );
        c
    };
    let mut c = working();
    assert_eq!(c.to_resume(), Some(("run8".into(), "sesn_9".into())));
    // Once per run.
    assert_eq!(c.to_resume(), None);
    let asked = c
        .thread
        .messages
        .iter()
        .rev()
        .find(|m| m.from == From::Owner)
        .unwrap()
        .clone();
    let text = c.resuming("run8", "sesn_9", now);
    assert_eq!(text, asked.text);
    let live = c.live.as_ref().unwrap();
    assert_eq!(live.run.as_deref(), Some("run8"));
    assert_eq!(live.started, asked.at.timestamp());
    // The owner stopped it, or a message is on its way, or an answer streams: not picked up.
    let mut stopped = working();
    stopped.stopped("sesn_9");
    assert_eq!(stopped.to_resume(), None);
    let mut sending = working();
    sending.sending = true;
    assert_eq!(sending.to_resume(), None);
    let mut streaming = working();
    streaming.streaming(now);
    assert_eq!(streaming.to_resume(), None);
}

/// A live answer that held two calls, at tafs cloud's times: the first held before any word was
/// recorded, the second a minute on.
fn two_held_calls(c: &mut TafChat, w: &WordBook) {
    let now = at("2026-11-16T09:00:00Z");
    c.streaming(now);
    let mut f = Following::default();
    let call = |tool: &str| Event::Activity {
        tool: tool.into(),
        step: Some("Refunding".into()),
        call: None,
    };
    let held = |e: &str| Event::Held {
        exception: e.into(),
        invocation: format!("inv-{e}"),
    };
    for e in [
        Event::Session {
            session: "s1".into(),
            new_session: false,
            run: None,
            message: None,
        },
        Event::Text("Checking 4410.".into()),
        call("stripe.refund"),
        held("exc-a"),
        Event::Text("4410 waits for you; now 4411.".into()),
        call("stripe.refund"),
        held("exc-b"),
        Event::Text("Both wait for you.".into()),
    ] {
        c.stream_event(w, &e, None, &mut f).unwrap();
    }
}

#[test]
fn a_call_held_in_a_live_answer_shows_where_it_was_made() {
    let w = en();
    let json = format!(
        r#"{{"messages":[{}]}}"#,
        owner("Refund 4410 and 4411", "2026-11-16T09:00:00Z", "s1")
    );
    let mut c = chat_of(&json);
    two_held_calls(&mut c, &w);
    let held = vec![
        ("card-a".to_string(), at("2026-11-16T09:00:10Z")),
        ("card-b".to_string(), at("2026-11-16T09:01:00Z")),
    ];
    let now = at("2026-11-16T09:02:00Z");
    // KIFF not read yet: its calls aren't known as the answer's, and go by time.
    let by_time: Vec<String> = items_of(&c, &held, now).iter().map(Item::id).collect();
    assert_eq!(by_time[1], "k|card-a", "{by_time:?}");
    // Read: each in the answer, after the words it was made after and those that ask for it.
    c.know_held([
        ("exc-a".to_string(), "card-a".to_string()),
        ("exc-b".to_string(), "card-b".to_string()),
    ]);
    let ids: Vec<String> = items_of(&c, &held, now).iter().map(Item::id).collect();
    let pos = |id: &str| ids.iter().position(|i| i == id).unwrap();
    assert!(pos("k|card-a") > pos("s|live|0"), "{ids:?}");
    assert!(pos("k|card-a") < pos("k|card-b"), "{ids:?}");
    assert!(pos("k|card-b") > pos("s|live|1"), "{ids:?}");
    assert_eq!(ids.iter().filter(|i| i.starts_with("k|")).count(), 2);
    // Answered, so no longer held: its card goes, and nothing else moves.
    let one = vec![held[1].clone()];
    let ids: Vec<String> = items_of(&c, &one, now).iter().map(Item::id).collect();
    assert!(!ids.contains(&"k|card-a".to_string()) && ids.contains(&"k|card-b".to_string()));
}

#[test]
fn once_recorded_each_held_call_stays_after_what_came_before_it() {
    let w = en();
    let json = format!(
        r#"{{"messages":[{}]}}"#,
        owner("Refund 4410 and 4411", "2026-11-16T09:00:00Z", "s1")
    );
    let mut c = chat_of(&json);
    two_held_calls(&mut c, &w);
    c.know_held([
        ("exc-a".to_string(), "card-a".to_string()),
        ("exc-b".to_string(), "card-b".to_string()),
    ]);
    // tafs cloud records the answer's words at its end, after both calls were held.
    let json = format!(
        r#"{{"messages":[{},{},{},{}]}}"#,
        owner("Refund 4410 and 4411", "2026-11-16T09:00:00Z", "s1"),
        taf("Checking 4410.", "2026-11-16T09:05:00Z", "s1"),
        taf(
            "4410 waits for you; now 4411.",
            "2026-11-16T09:05:01Z",
            "s1"
        ),
        taf("Both wait for you.", "2026-11-16T09:05:02Z", "s1")
    );
    c.took(&w, thread(&json).unwrap(), at("2026-11-16T09:05:03Z"));
    c.anchor_held();
    c.live_gone();
    assert_eq!(c.anchors.len(), 2);
    let held = vec![
        ("card-a".to_string(), at("2026-11-16T09:00:10Z")),
        ("card-b".to_string(), at("2026-11-16T09:01:00Z")),
    ];
    let it = items_of(&c, &held, at("2026-11-16T09:06:00Z"));
    let order: Vec<&str> = it
        .iter()
        .map(|i| match i {
            Item::Message(m) => m.text.as_str(),
            Item::Held { key, .. } => key,
            _ => "?",
        })
        .collect();
    // By time, both cards came straight after the owner's message; each now stays in the answer,
    // after the words that ask for it, as while it streamed.
    assert_eq!(
        order,
        [
            "Refund 4410 and 4411",
            "Checking 4410.",
            "4410 waits for you; now 4411.",
            "card-a",
            "Both wait for you.",
            "card-b"
        ]
    );
    // Without the anchors, the first would stay right under the owner's message.
    c.anchors.clear();
    let it = items_of(&c, &held, at("2026-11-16T09:06:00Z"));
    assert!(matches!(it[1], Item::Held { key: "card-a", .. }));
}

#[test]
fn each_message_goes_under_its_own_id_and_retry_under_the_same() {
    let w = en();
    let now = at("2026-11-16T10:00:00Z");
    let mut c = chat_of(r#"{"messages":[]}"#);
    let Submit::Send(d) = c.submit(&w, "Refund 4410", now).unwrap() else {
        panic!("a message");
    };
    // A v4 UUID, on the stream's body and on the plain send's: one body, the same id.
    let id = d.client_id.clone();
    assert_eq!((id.len(), &id[14..15]), (36, "4"));
    let body: Value =
        serde_json::from_slice(&message_body(&d.text, &d.target, &d.files, Some(&id))).unwrap();
    assert_eq!(body["client_message_id"], serde_json::json!(id));
    // Not sent: its row keeps the id, and Retry sends under it again.
    c.not_sent(&d, "It didn't go.", None, false, None, now);
    assert_eq!(c.unsent[0].client_id.as_deref(), Some(id.as_str()));
    let (_, again) = c.retry(c.unsent[0].id).unwrap();
    let d2 = c.deliver(&again.text, now).unwrap();
    assert_eq!(d2.client_id, id);
    // Sent: the next message is another, with its own.
    c.delivered(
        &d2,
        &Sent {
            session: "s".into(),
            new_session: false,
            message: None,
        },
        now,
    );
    let d3 = c.deliver("And 4411", now).unwrap();
    assert_ne!(d3.client_id, id);
    // Edit takes the words back to the box: what's sent from there is a new message.
    c.not_sent(&d3, "It didn't go.", None, false, None, now);
    let row = c.unsent.last().unwrap().id;
    let words = c.edit(row).unwrap();
    let d4 = c.deliver(&words, now).unwrap();
    assert_ne!(d4.client_id, d3.client_id);
    // A Retry that wasn't taken leaves no id for the next message.
    c.not_sent(&d4, "It didn't go.", None, false, None, now);
    let row = c.unsent.last().unwrap().id;
    let (at_, m) = c.retry(row).unwrap();
    c.retry_back(at_, m);
    assert_ne!(
        c.deliver("Something else", now).unwrap().client_id,
        d4.client_id
    );
    // A trial's chat, and an improvement, send none.
    let body: Value =
        serde_json::from_slice(&message_body("Hi", &ChatTarget::default(), &[], None)).unwrap();
    assert!(body.get("client_message_id").is_none());
}

#[test]
fn a_steer_goes_under_its_id_and_its_retry_too() {
    let w = en();
    let now = at("2026-11-16T10:05:00Z");
    let mut c = chat_of(std::str::from_utf8(&fixture("taf-chat-working.json")).unwrap());
    let Submit::Steer {
        run,
        text,
        client_id,
    } = c.submit(&w, "and 4411", now).unwrap()
    else {
        panic!("a steer");
    };
    let body: Value = serde_json::from_slice(&steer_body(&run, &text, Some(&client_id))).unwrap();
    assert_eq!(body["client_message_id"], serde_json::json!(client_id));
    c.steer_not_sent(&text, (&client_id, None), "It didn't go.", None, false, now);
    let row = c.unsent.last().unwrap().id;
    c.retry(row).unwrap();
    let Submit::Steer {
        client_id: again, ..
    } = c.submit(&w, "and 4411", now).unwrap()
    else {
        panic!("a steer");
    };
    assert_eq!(again, client_id);
}

#[test]
fn an_id_already_used_for_other_words_says_so() {
    let w = en();
    let r = Refusal::read(
        409,
        br#"{"code":"dedup_key_conflict","error":"dedup key names another message"}"#,
    );
    let why = w.line("error.sent_with_other_text").unwrap();
    assert_eq!(r.words(&w).unwrap(), why);
    // Written to a run, it's the first try that arrived; any other refusal isn't.
    assert!(r.arrived_before());
    let ended = Refusal::read(
        409,
        br#"{"error":"the run has ended: send it as a new message"}"#,
    );
    assert!(!ended.arrived_before());
    match refused(&w, &r, "Rae", false).unwrap() {
        SendRefused::NotSent { why: said, .. } => assert_eq!(said, why),
        other => panic!("{other:?}"),
    }
}

#[test]
fn retry_keeps_the_id_only_where_tafs_cloud_may_have_taken_the_message() {
    let w = en();
    let now = at("2026-11-16T10:00:00Z");
    // (what answered, whether Retry goes under the same id)
    for (answered, same) in [
        (None, true),
        (Some(0), true),
        (Some(408), true),
        (Some(503), true),
        (Some(500), true),
        (Some(200), true),
        (Some(409), false),
        (Some(400), false),
        (Some(429), false),
    ] {
        let mut c = chat_of(r#"{"messages":[]}"#);
        let Submit::Send(d) = c.submit(&w, "Refund 4410", now).unwrap() else {
            panic!("a message");
        };
        c.not_sent(
            &d,
            "It didn't go.",
            None,
            answered == Some(429),
            answered,
            now,
        );
        assert_eq!(c.unsent[0].client_id.is_some(), same, "{answered:?}");
        let (_, again) = c.retry(c.unsent[0].id).unwrap();
        let d2 = c.deliver(&again.text, now).unwrap();
        let body: Value = serde_json::from_slice(&message_body(
            &d2.text,
            &d2.target,
            &d2.files,
            Some(&d2.client_id),
        ))
        .unwrap();
        assert_eq!(
            body["client_message_id"] == serde_json::json!(d.client_id),
            same,
            "{answered:?}"
        );
    }
    // A steer refused as another message's (409) is a new one on Retry too.
    let mut c = chat_of(std::str::from_utf8(&fixture("taf-chat-working.json")).unwrap());
    let Submit::Steer {
        text, client_id, ..
    } = c.submit(&w, "and 4411", now).unwrap()
    else {
        panic!("a steer");
    };
    c.steer_not_sent(
        &text,
        (&client_id, Some(409)),
        "Sent with other text",
        None,
        false,
        now,
    );
    let row = c.unsent.last().unwrap().id;
    c.retry(row).unwrap();
    let Submit::Steer {
        client_id: again, ..
    } = c.submit(&w, "and 4411", now).unwrap()
    else {
        panic!("a steer");
    };
    assert_ne!(again, client_id);
}

/// The Record's lines for `agent-rae`'s calls, from KIFF's activity as it sends it, under the taf
/// `taf-1`.
fn record_of(calls: &[String]) -> Vec<crate::record::Entry> {
    let body = format!(r#"{{"calls":[{}]}}"#, calls.join(","));
    let calls = crate::record::read_activity(body.as_bytes()).unwrap();
    let taf_of = |a: &str| (a == "agent-rae").then(|| "taf-1".to_string());
    crate::record::record(&en(), &calls, &taf_of, &Default::default()).unwrap()
}

/// One call in KIFF's activity: its proposal, outcome, what the tool did, when it was made and
/// recorded, and the owner's answer with its time, when given.
fn call(
    proposal: &str,
    outcome: &str,
    tool: Option<&str>,
    made: &str,
    answered: Option<&str>,
) -> String {
    let tool = tool.map_or(String::new(), |s| {
        format!(r#","tool_outcome":{{"status":"{s}"}}"#)
    });
    let answer = answered.map_or(String::new(), |a| {
        format!(r#","answer":{{"decision":"approved","you":true,"at":"{a}"}}"#)
    });
    format!(
        r#"{{"proposal_id":"{proposal}","action_name":"stripe.refund","title":"Refund","actor_id":"agent-rae","outcome":"{outcome}","held":true,"created_at":"2026-11-16T09:30:00Z","made_at":"{made}","entity_id":"inv-{proposal}","amount":{{"value":"5.00","unit":"USD"}}{tool}{answer}}}"#
    )
}

#[test]
fn the_record_reads_when_a_call_was_made_and_answered() {
    let r = record_of(&[call(
        "p1",
        "allowed",
        Some("done"),
        "2026-11-16T09:00:10Z",
        Some("2026-11-16T09:02:00Z"),
    )]);
    assert_eq!(r[0].made_at, Some(at("2026-11-16T09:00:10Z")));
    assert_eq!(
        r[0].answer.as_ref().and_then(|a| a.at),
        Some(at("2026-11-16T09:02:00Z"))
    );
    // A held call's key in its chat is its Record line's.
    assert_eq!(
        crate::record::held_key(Some("p1"), Some("exc-1"), "card"),
        r[0].id
    );
    assert_eq!(
        crate::record::held_key(None, Some("exc-1"), "card"),
        crate::record::record_id("exc-1")
    );
    assert_eq!(crate::record::held_key(None, None, "card"), "card");
}

#[test]
fn a_held_call_answered_becomes_its_outcome_where_its_card_was() {
    let w = en();
    let json = format!(
        r#"{{"messages":[{}]}}"#,
        owner("Refund 4410 and 4411", "2026-11-16T09:00:00Z", "s1")
    );
    let mut c = chat_of(&json);
    two_held_calls(&mut c, &w);
    let (a, b) = (
        crate::record::record_id("prop-a"),
        crate::record::record_id("prop-b"),
    );
    c.know_held([
        ("exc-a".to_string(), a.clone()),
        ("exc-b".to_string(), b.clone()),
    ]);
    let held = vec![
        (a.clone(), at("2026-11-16T09:00:10Z")),
        (b.clone(), at("2026-11-16T09:01:00Z")),
    ];
    let now = at("2026-11-16T09:02:00Z");
    let before: Vec<String> = items_of(&c, &held, now).iter().map(Item::id).collect();
    // The first is answered and done: KIFF holds only the second, and the Record has the first.
    c.record = record_of(&[call(
        "prop-a",
        "allowed",
        Some("done"),
        "2026-11-16T09:00:10Z",
        Some("2026-11-16T09:01:30Z"),
    )]);
    let one = vec![held[1].clone()];
    let it = items_of(&c, &one, now);
    let after: Vec<String> = it.iter().map(Item::id).collect();
    // The same row, where it was made in the answer, now its outcome. Answered, it no longer
    // moves past the words that ask for it (`isCard`), as on the iPad.
    let sorted = |v: &[String]| {
        let mut v = v.to_vec();
        v.sort();
        v
    };
    assert_eq!(sorted(&before), sorted(&after));
    let pos = after.iter().position(|i| *i == format!("k|{a}")).unwrap();
    let at_ = |id: &str| after.iter().position(|i| i == id).unwrap();
    assert!(
        pos > at_("s|live|0") && pos < at_(&format!("k|{b}")),
        "{after:?}"
    );
    assert!(matches!(it[pos], Item::Outcome(e) if e.id == a));
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: false,
        },
        &one,
        now,
    )
    .unwrap();
    assert!(l
        .lines
        .iter()
        .any(|l| matches!(l, Line::Outcome(o) if o.text == "Refund: approved by you, done")));
}

#[test]
fn an_outcome_goes_where_it_was_answered_and_without_that_time_where_it_was_made() {
    let w = en();
    let json = format!(
        r#"{{"messages":[{},{},{}]}}"#,
        owner("Refund 4410", "2026-11-16T09:00:00Z", "s1"),
        taf(
            "4410 waits for your approval.",
            "2026-11-16T09:00:20Z",
            "s1"
        ),
        taf("Refunded.", "2026-11-16T09:05:00Z", "s2")
    );
    let mut c = chat_of(&json);
    let now = at("2026-11-16T10:00:00Z");
    let texts = |c: &TafChat| -> Vec<String> {
        items_of(c, &[], now)
            .iter()
            .map(|i| match i {
                Item::Message(m) => m.text.clone(),
                Item::Outcome(_) => "outcome".into(),
                other => other.id(),
            })
            .collect()
    };
    // Answered at 9:03: between the taf asking and what it did next.
    c.record = record_of(&[call(
        "p1",
        "allowed",
        Some("done"),
        "2026-11-16T09:00:10Z",
        Some("2026-11-16T09:03:00Z"),
    )]);
    assert_eq!(
        texts(&c),
        [
            "Refund 4410",
            "4410 waits for your approval.",
            "outcome",
            "Refunded."
        ]
    );
    // No answer's time: where its card was, when it was made, and after the words that ask for it.
    c.record = record_of(&[call("p1", "denied", None, "2026-11-16T09:00:10Z", None)]);
    assert_eq!(
        texts(&c),
        [
            "Refund 4410",
            "4410 waits for your approval.",
            "outcome",
            "Refunded."
        ]
    );
    // An unanswered outcome keeps the place its card was anchored to.
    let k = crate::record::record_id("p1");
    c.anchors
        .insert(k.clone(), format!("m|{}", c.thread.messages[2].id()));
    assert_eq!(
        texts(&c),
        [
            "Refund 4410",
            "4410 waits for your approval.",
            "Refunded.",
            "outcome"
        ]
    );
    let _ = w;
}

#[test]
fn only_what_the_owner_should_know_shows_and_only_since_the_chat_began() {
    let json = format!(
        r#"{{"messages":[{}]}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s1")
    );
    let mut c = chat_of(&json);
    let mut done_alone = call(
        "p-done",
        "allowed",
        Some("done"),
        "2026-11-16T09:10:00Z",
        None,
    );
    done_alone = done_alone.replace(r#""held":true"#, r#""held":false"#);
    let mut not_done_alone = call(
        "p-nd",
        "allowed",
        Some("refused_by_tool"),
        "2026-11-16T09:10:00Z",
        None,
    );
    not_done_alone = not_done_alone.replace(r#""held":true"#, r#""held":false"#);
    let early = call("p-early", "denied", None, "2026-11-16T08:00:00Z", None)
        .replace("2026-11-16T09:30:00Z", "2026-11-16T08:00:00Z");
    c.record = record_of(&[
        done_alone,
        not_done_alone,
        early,
        call(
            "p-held",
            "owner_required",
            None,
            "2026-11-16T09:10:00Z",
            None,
        ),
        call(
            "p-sent",
            "allowed",
            Some("sending"),
            "2026-11-16T09:10:00Z",
            Some("2026-11-16T09:11:00Z"),
        ),
        call("p-refused", "denied", None, "2026-11-16T09:10:00Z", None),
    ]);
    let shown: Vec<String> = outcomes(&c.record, c.thread.messages.first().map(|m| m.at))
        .filter_map(|e| e.proposal.clone())
        .collect();
    assert_eq!(shown, ["p-sent", "p-refused"]);
    // No message yet: none.
    assert_eq!(outcomes(&c.record, None).count(), 0);
}

#[test]
fn an_outcome_says_what_became_of_the_call_in_its_tone_and_mark() {
    use crate::coach_lines::{Mark, Tone};
    use crate::record::Kind;
    let w = en();
    // Held, then allowed with no answer from the owner (its Card changed): the Card's (kiff/tafs#2225).
    let card = record_of(&[call(
        "p0",
        "allowed",
        Some("done"),
        "2026-11-16T09:00:10Z",
        None,
    )])
    .remove(0);
    assert_eq!(card.kind, Kind::Done);
    assert!(!card.owner_approved);
    let mut e = record_of(&[call(
        "p1",
        "allowed",
        Some("done"),
        "2026-11-16T09:00:10Z",
        Some("2026-11-16T09:02:00Z"),
    )])
    .remove(0);
    let line = |e: &crate::record::Entry| {
        let o = outcome_line(&w, e).unwrap();
        (o.text, o.tone, o.mark)
    };
    assert_eq!(e.kind, Kind::Approved);
    assert!(e.owner_approved);
    e.answer = None;
    assert_eq!(
        line(&e),
        ("Refund: approved, done".into(), Tone::Ok, Mark::Check)
    );
    e.answer = Some(crate::record::Answer {
        decision: "approved".into(),
        by: None,
        you: Some(true),
        signed: None,
        device: None,
        at: None,
    });
    assert_eq!(line(&e).0, "Refund: approved by you, done");
    e.kind = Kind::Refused;
    assert_eq!(
        line(&e),
        ("Refund: refused, not sent".into(), Tone::Dim, Mark::Cross)
    );
    e.kind = Kind::Sending;
    assert_eq!(
        line(&e),
        (
            "Refund: sent, waiting for the app".into(),
            Tone::Amber,
            Mark::Clock
        )
    );
    e.kind = Kind::Unknown;
    assert_eq!(
        line(&e),
        (
            "Refund: outcome unknown".into(),
            Tone::Amber,
            Mark::Question
        )
    );
    e.kind = Kind::NotDone;
    e.detail = "Stripe refused it".into();
    assert_eq!(
        line(&e),
        ("Refund: Stripe refused it".into(), Tone::No, Mark::Cross)
    );
}

#[test]
fn what_went_through_says_what_each_call_moved() {
    let w = en();
    let record = record_of(&[call(
        "p1",
        "allowed",
        Some("done"),
        "2026-11-16T09:00:10Z",
        None,
    )]);
    let amounts = call_amounts(&w, &record).unwrap();
    let five = record[0].amount_text(&w).unwrap().unwrap();
    assert_eq!(amounts.get("inv-p1"), Some(&five));
    let done = |tool: &str, on: Option<&str>, key: Option<&str>| DoneCall {
        tool: tool.into(),
        resource: on.map(Into::into),
        invocation: key.map(Into::into),
    };
    let refund = done("kiff__stripe_refund", Some("ch_1"), Some("inv-p1"));
    let words = crate::held::tool_words("kiff__stripe_refund");
    assert_eq!(
        failed_words(&w, "Refunds", std::slice::from_ref(&refund), &amounts, None).unwrap(),
        format!("Refunds stopped part-way, after this went through: {words} on ch_1, {five}.")
    );
    // One the Record doesn't have says no amount; several are listed with theirs.
    let mail = done("kiff__send_email", None, Some("inv-other"));
    let mail_words = crate::held::tool_words("kiff__send_email");
    assert_eq!(
        failed_words(
            &w,
            "Refunds",
            &[refund, mail],
            &amounts,
            Some("It lost the connection. ")
        )
        .unwrap(),
        format!(
            "It lost the connection. This went through: {words} on ch_1, {five}; {mail_words}."
        )
    );
}

/// A door's knocks as tafs cloud reads them (`GET /v1/tafs/{id}/doors`): one at `at_`, and its
/// day's line when `line`.
fn knocks_at(items: &[(&str, &str, bool)]) -> Vec<crate::doors::Knock> {
    let knocks: Vec<String> = items
        .iter()
        .map(|(id, at_, line)| {
            let rest = if *line { r#","rest":"others","dropped":4"# } else { "" };
            format!(
                r#"{{"id":"{id}","door":"door_1","app":"email","from":"sam@example.org","text":"Hi","at":"{at_}"{rest}}}"#
            )
        })
        .collect();
    let body = format!(
        r#"{{"doors":[],"apps":[],"knocks":[{}]}}"#,
        knocks.join(",")
    );
    crate::doors::read(body.as_bytes()).unwrap().open_knocks()
}

#[test]
fn a_door_s_knocks_sit_at_their_times_among_the_messages() {
    let w = en();
    let json = format!(
        r#"{{"messages":[{},{},{}]}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s1"),
        taf("Hello.", "2026-11-16T09:00:20Z", "s1"),
        taf("Later words.", "2026-11-16T09:30:00Z", "s2")
    );
    let mut c = chat_of(&json);
    c.knocks = knocks_at(&[
        ("k1", "2026-11-16T09:10:00Z", false),
        ("k2", "2026-11-16T09:40:00Z", true),
    ]);
    let now = at("2026-11-16T10:00:00Z");
    let ids: Vec<String> = items_of(&c, &[], now).iter().map(Item::id).collect();
    let pos = |id: &str| ids.iter().position(|i| i == id).unwrap();
    // Between the words before it and the reply newer than it; a day's line at its time too.
    assert!(pos("d|k1") > pos(&format!("m|{}", c.thread.messages[1].id())));
    assert!(pos("d|k1") < pos(&format!("m|{}", c.thread.messages[2].id())));
    assert_eq!(ids.last().map(String::as_str), Some("d|k2"));
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: false,
        },
        &[],
        now,
    )
    .unwrap();
    let drawn: Vec<&str> = l
        .lines
        .iter()
        .filter_map(|l| match l {
            Line::Knock(k) => Some(k.id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(drawn, ["k1", "k2"]);
}

#[test]
fn a_knock_doesn_t_count_as_the_taf_s_words_for_a_held_card() {
    let json = format!(
        r#"{{"messages":[{}]}}"#,
        owner("Refund 4410", "2026-11-16T09:00:00Z", "s1")
    );
    let mut c = chat_of(&json);
    c.knocks = knocks_at(&[("k1", "2026-11-16T09:00:30Z", false)]);
    let held = vec![("card".to_string(), at("2026-11-16T09:00:10Z"))];
    // Held 20 s ago, with no words from the taf since: still waiting for them, knock or not.
    let ids: Vec<String> = items_of(&c, &held, at("2026-11-16T09:00:30Z"))
        .iter()
        .map(Item::id)
        .collect();
    assert!(!ids.contains(&"k|card".to_string()), "{ids:?}");
    assert!(ids.contains(&"d|k1".to_string()));
}

#[test]
fn an_approval_after_its_run_ended_says_nothing_ran_and_offers_retry() {
    let w = en();
    let json = format!(
        r#"{{"messages":[{},{}],"working":{{"session":"s1"}}}}"#,
        owner("Refund pi_1", "2026-11-16T09:59:00Z", "s1"),
        taf("It's held for your yes.", "2026-11-16T10:00:05Z", "s1")
    );
    let mut c = chat_of(&json);
    let now = at("2026-11-16T10:01:00Z");
    let rae = Whose {
        name: Some("Rae"),
        ask_coach: false,
    };
    let words = "That run had ended, so nothing ran.";
    assert!(c.thinking());
    // Blank words change nothing.
    assert!(!c.run_ended_after_approval("  "));
    assert!(c.ended.is_none());
    assert!(c.run_ended_after_approval(words));
    assert!(!c.thinking());
    let l = lines(&w, &c, &rae, &[], now).unwrap();
    let (failed, retry) = l.failed.unwrap();
    assert_eq!(failed, words);
    assert_eq!(retry, w.line("chat.retry").ok());
    assert_eq!(c.retry_run().as_deref(), Some("Refund pi_1"));

    // No message of the owner's to send again: the words go above the box.
    let mut c = chat_of(r#"{"messages":[]}"#);
    assert!(c.run_ended_after_approval(words));
    assert!(c.ended.is_none());
    assert_eq!(c.error.as_deref(), Some(words));
}

/// A loop card as tafs cloud lists it in a thread's `components`.
fn loop_card(id: &str, at_: &str, answer: &str) -> String {
    format!(
        r#"{{"at":"{at_}","session":"s1","component":{{"type":"confirm","id":"{id}","loop":{{"tool":"wiki_list","pages":4}},"title":"Still reading","text":"Rae has read 4 pages of the same list.","options":[{{"label":"Read on","value":"tafs_loop_continue"}},{{"label":"Stop here","value":"tafs_loop_summarise"}},{{"label":" ","value":"x"}}]}}{answer}}}"#
    )
}

#[test]
fn a_loop_card_reads_as_the_ipads_and_nothing_else_does() {
    let m = taf("Reading.", "2026-11-23T09:00:00Z", "s1");
    let t = thread(&format!(
        r#"{{"messages":[{m}],"components":[{},{},{},{},{}]}}"#,
        loop_card("tafs-loop-1", "2026-11-23T09:00:05Z", ""),
        // Answered: tafs cloud's words for how.
        loop_card(
            "tafs-loop-2",
            "2026-11-23T09:01:00Z",
            r#","answer":{"state":"answered","words":"You chose Read on"}"#
        ),
        // Not a loop card: another id, or a confirm with no `loop`.
        loop_card("tafs-other", "2026-11-23T09:00:05Z", ""),
        r#"{"at":"2026-11-23T09:00:05Z","component":{"type":"confirm","id":"tafs-loop-3","options":[{"label":"Go","value":"go"}]}}"#,
        // No answer with both a label and a value: none.
        r#"{"at":"2026-11-23T09:00:05Z","component":{"type":"confirm","id":"tafs-loop-4","loop":{},"options":[{"label":"","value":"go"}]}}"#,
    ))
    .unwrap();
    assert_eq!(t.loop_cards.len(), 2);
    let c = &t.loop_cards[0];
    assert_eq!(c.id, "tafs-loop-1");
    assert_eq!(c.session, "s1");
    assert_eq!(c.title, "Still reading");
    // The blank answer is left out; the two keep tafs cloud's words and values.
    assert_eq!(
        c.options
            .iter()
            .map(|o| (o.label.as_str(), o.value.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Read on", "tafs_loop_continue"),
            ("Stop here", "tafs_loop_summarise")
        ]
    );
    assert_eq!(c.answered, None);
    assert_eq!(
        t.loop_cards[1].answered.as_deref(),
        Some("You chose Read on")
    );
    // The ask_coach read is untouched by them.
    assert!(t.ask_coach.is_empty());
}

#[test]
fn a_loop_card_sits_at_its_time_and_is_answered_once() {
    let w = en();
    let m = taf("Reading.", "2026-11-23T09:00:00Z", "s1");
    let later = taf("Done.", "2026-11-23T09:05:00Z", "s1");
    let mut c = TafChat::new("taf-1");
    c.took(
        &w,
        thread(&format!(
            r#"{{"messages":[{m},{later}],"components":[{}]}}"#,
            loop_card("tafs-loop-1", "2026-11-23T09:00:05Z", "")
        ))
        .unwrap(),
        at("2026-11-23T09:06:00Z"),
    );
    let whose = Whose {
        name: Some("Rae"),
        ask_coach: false,
    };
    let drawn = |c: &TafChat| {
        lines(&w, c, &whose, &[], at("2026-11-23T09:06:00Z"))
            .unwrap()
            .lines
            .into_iter()
            .filter(|l| !matches!(l, Line::Day(_)))
            .collect::<Vec<_>>()
    };
    let l = drawn(&c);
    // Between the words before it and after it.
    assert!(
        matches!(&l[1], Line::Loop { id, taken: false, answered: None, .. } if id == "tafs-loop-1")
    );
    // A value it doesn't offer, or a card it doesn't have: nothing goes.
    assert!(c.answer_loop("tafs-loop-1", "x").is_none());
    assert!(c.answer_loop("tafs-loop-9", "tafs_loop_continue").is_none());
    let (id, body, what) = c.answer_loop("tafs-loop-1", "tafs_loop_continue").unwrap();
    assert_eq!(id, "tafs-loop-1");
    assert_eq!(what, "Still reading");
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        serde_json::json!({"answer": "tafs_loop_continue", "session": "s1"})
    );
    // Taken: its answers are off, and a second tap sends nothing.
    assert!(matches!(&drawn(&c)[1], Line::Loop { taken: true, .. }));
    assert!(c
        .answer_loop("tafs-loop-1", "tafs_loop_summarise")
        .is_none());
    // It didn't go: the answers are back, with why.
    c.loop_not_taken("tafs-loop-1", Some("Couldn't send".into()));
    assert!(matches!(&drawn(&c)[1], Line::Loop { taken: false, .. }));
    assert_eq!(c.error.as_deref(), Some("Couldn't send"));
    // It went: the taf is at work again, and its run is followed again.
    c.answer_loop("tafs-loop-1", "tafs_loop_continue").unwrap();
    assert_eq!(c.error, None);
    c.loop_answered("run7", at("2026-11-23T09:06:01Z"));
    assert_eq!(c.awaiting, Some(at("2026-11-23T09:06:01Z")));
}

#[test]
fn a_connected_tool_is_said_by_its_connections_title_once_read() {
    let w = en();
    let mut titles = HashMap::new();
    titles.insert(
        "kiff__stripe_list_charges_ab12".to_string(),
        "Reading List payments (charges)".to_string(),
    );
    // With its connection's title: the title, never its name in KIFF.
    assert_eq!(
        crate::coach_lines::taf_activity_words_titled(
            &w,
            "kiff__stripe_list_charges_ab12",
            &titles
        )
        .unwrap(),
        "Asking KIFF: Reading List payments (charges)…"
    );
    // A tool with no title, and the taf's own tools, keep their words.
    assert_eq!(
        crate::coach_lines::taf_activity_words_titled(&w, "kiff__stripe_refund", &titles).unwrap(),
        crate::coach_lines::taf_activity_words(&w, "kiff__stripe_refund").unwrap()
    );
    assert_eq!(
        crate::coach_lines::taf_activity_words_titled(&w, "memory", &titles).unwrap(),
        w.line("taf.activity.reading_notes").unwrap()
    );
    // A taf's folded steps take the chat's titles.
    let work = crate::coach::Work {
        ms: 1200,
        steps: vec![crate::coach::WorkStep {
            tool: "kiff__stripe_list_charges_ab12".into(),
            error: false,
            not_made: false,
        }],
    };
    let lines = crate::coach_lines::taf_work_lines_titled(&w, &work, &titles).unwrap();
    assert!(format!("{lines:?}").contains("Reading List payments (charges)"));
}

#[test]
fn an_unread_row_taken_here_stays_taken_across_launches() {
    let json = std::str::from_utf8(&fixture("taf-chat.json"))
        .unwrap()
        .to_string();
    let mut c = chat_of(&json);
    let shown: Vec<_> = c
        .unsent
        .iter()
        .filter(|u| u.settle.is_some())
        .cloned()
        .collect();
    assert!(!shown.is_empty(), "the fixture has a run's unread message");
    // Only shown: nothing kept, so a restart shows it again.
    assert!(c.taken.is_empty());
    assert_eq!(chat_of(&json).unsent.len(), c.unsent.len());
    // Deleted: its hash is kept, never its text.
    c.discard(shown[0].id);
    let key = shown[0].settle.clone().unwrap();
    assert_eq!(c.taken, std::slice::from_ref(&key));
    assert!(!key.contains(&shown[0].text));
    // The next launch remembers it: that row doesn't come back; the others do.
    let mut again = TafChat::new("taf-1");
    again.remember([key.clone()]);
    let fresh = chat_of(&json);
    again.took(&en(), fresh.thread.clone(), at("2026-11-16T10:05:00Z"));
    assert!(again.unsent.iter().all(|u| u.settle.as_ref() != Some(&key)));
    assert_eq!(again.unsent.len(), fresh.unsent.len() - 1);
    // Retry that went through takes it too; one not taken at all goes back, unremembered.
    let mut c = chat_of(&json);
    let (i, u) = c.retry(shown[0].id).unwrap();
    c.retry_back(i, u);
    assert!(c.taken.is_empty());
    let (_, u) = c.retry(shown[0].id).unwrap();
    let left = c.unsent.len();
    c.retry_kept(left, &u);
    assert_eq!(c.taken, std::slice::from_ref(&key));
    // Edit takes one too.
    let mut c = chat_of(&json);
    c.edit(shown[0].id).unwrap();
    assert_eq!(c.taken, std::slice::from_ref(&key));
    // At most 500 kept, the newest last, none twice.
    let mut kept: Vec<String> = (0..SETTLED_KEPT).map(|i| i.to_string()).collect();
    kept = keep_settled(kept, "new");
    assert_eq!(kept.len(), SETTLED_KEPT);
    assert_eq!(
        (kept[0].as_str(), kept.last().unwrap().as_str()),
        ("1", "new")
    );
    assert_eq!(keep_settled(vec!["a".into(), "b".into()], "a"), ["b", "a"]);
}

#[test]
fn voice_is_read_as_said_and_talk_drawn_only_when_available() {
    let with = |voice: &str| thread(&format!(r#"{{"messages":[],"voice":{voice}}}"#)).unwrap();
    let on = with(r#"{"available":true}"#).voice;
    assert_eq!(
        on,
        Some(Voice {
            available: true,
            why: None
        })
    );
    assert!(Voice::talk_drawn(on.as_ref()));
    for why in [
        "off",
        "coach",
        "no_agent",
        "not_shared",
        "day_used",
        "a_new_word",
    ] {
        let off = with(&format!(r#"{{"available":false,"why":"{why}"}}"#)).voice;
        assert_eq!(
            off,
            Some(Voice {
                available: false,
                why: Some(why.into())
            })
        );
        assert!(!Voice::talk_drawn(off.as_ref()));
    }
    // A `why` beside `available: true` changes nothing.
    let odd = with(r#"{"available":true,"why":"off"}"#).voice;
    assert_eq!(
        odd,
        Some(Voice {
            available: true,
            why: None
        })
    );
}

#[test]
fn a_voice_the_app_cant_read_is_none_never_the_thread() {
    let absent = thread(r#"{"messages":[]}"#).unwrap();
    assert_eq!(absent.voice, None);
    assert!(!Voice::talk_drawn(absent.voice.as_ref()));
    for voice in [
        r#""yes""#,
        "null",
        "{}",
        r#"{"available":"true"}"#,
        r#"{"available":false,"why":3}"#,
    ] {
        let t = thread(&format!(r#"{{"messages":[],"voice":{voice}}}"#));
        let t = t.unwrap_or_else(|| panic!("the thread with voice {voice} was dropped"));
        assert_eq!(t.voice, None, "{voice}");
        assert!(!Voice::talk_drawn(t.voice.as_ref()));
    }
}

#[test]
fn the_conversation_contracts_carry_voice_where_tafs_cloud_puts_it() {
    // tafs#3081 adds `voice` beside `messages`; until the pin carries it, a contract without it
    // reads as not drawn.
    for name in ["coach-conversation.json", "conversation-failed.json"] {
        let path = format!(
            "{}/../../shared/contracts/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let answer = &file["answer"];
        let t = TafThread::read(&serde_json::to_vec(answer).unwrap())
            .unwrap_or_else(|| panic!("{name} doesn't read"));
        match answer.get("voice") {
            None => assert_eq!(t.voice, None, "{name}"),
            Some(_) => assert!(t.voice.is_some(), "{name}: voice there but not read"),
        }
    }
}

#[test]
fn a_call_s_turns_read_beside_typed_words_and_the_thread_reads() {
    // As tafs cloud's voice-call-turns contract serves a call's turns: the person's spoken words
    // as `owner`, the voice's own as `voice`, both marked spoken.
    let json = format!(
        r#"{{"messages":[{},{{"at":"2026-12-06T09:00:00.000Z","from":"owner","kind":"message","text":"Hello!","session":"sess1","spoken":true}},{{"at":"2026-12-06T09:00:00.000Z","from":"voice","kind":"message","text":"Hi, I'm Rae.","session":"sess1","spoken":true}},{}],"components":[]}}"#,
        owner("Plan my week", "2026-12-06T08:59:00Z", "sess1"),
        taf("Done", "2026-12-06T09:01:00Z", "sess1"),
    );
    let t = thread(&json).expect("the thread reads");
    let read: Vec<(&str, From)> = t
        .messages
        .iter()
        .map(|m| (m.text.as_str(), m.from))
        .collect();
    assert_eq!(
        read,
        [
            ("Plan my week", From::Owner),
            ("Hello!", From::OwnerSpoken),
            ("Hi, I'm Rae.", From::Voice),
            ("Done", From::Taf)
        ]
    );
    // A message it can't read still fails the thread: a sender that isn't words, or none.
    let broken = json.replace(r#""from":"voice""#, r#""from":5"#);
    assert!(thread(&broken).is_none());
    let none = json.replace(r#","from":"voice""#, "");
    assert!(thread(&none).is_none());
}

fn said(by: &str, text: &str, at_: &str, session: &str) -> String {
    format!(
        r#"{{"at":"{at_}","from":"{by}","kind":"message","text":"{text}","session":"{session}","spoken":true}}"#
    )
}

#[test]
fn a_call_s_turns_are_read_as_said_never_as_typed_or_as_the_taf_s() {
    let t = thread(&format!(
        r#"{{"messages":[{},{},{},{}]}}"#,
        said("owner", "Hello!", "2026-12-06T09:00:00.000Z", "sess1"),
        said("voice", "Hi, I'm Rae.", "2026-12-06T09:00:01.000Z", "sess1"),
        // The voice's words are said in a call, marked or not.
        r#"{"at":"2026-12-06T09:00:02.000Z","from":"voice","kind":"message","text":"On it.","session":"sess1"}"#,
        // A sender this build doesn't know is still left out, never the thread.
        r#"{"at":"2026-12-06T09:00:03.000Z","from":"echo","kind":"message","text":"x","session":"sess1"}"#
    ))
    .expect("the thread");
    let from: Vec<_> = t.messages.iter().map(|m| m.from).collect();
    assert_eq!(from, [From::OwnerSpoken, From::Voice, From::Voice]);
    assert!(t.messages.iter().all(|m| m.from.spoken()));
    // A typed message stays the owner's; `spoken` is only ever `true`.
    let t = thread(&format!(
        r#"{{"messages":[{},{}]}}"#,
        owner("Typed", "2026-12-06T09:00:00Z", "s"),
        r#"{"at":"2026-12-06T09:00:01Z","from":"owner","kind":"message","text":"T","session":"s","spoken":"yes"}"#
    ))
    .unwrap();
    assert!(t.messages.iter().all(|m| m.from == From::Owner));
    // A call's turn is never a run's start, and never the same message as typed words.
    let t = thread(&format!(
        r#"{{"messages":[{},{}]}}"#,
        r#"{"at":"2026-12-06T09:00:00Z","from":"voice","kind":"kickoff","text":"Go","session":"s","spoken":true}"#,
        r#"{"at":"2026-12-06T09:00:00Z","from":"owner","kind":"kickoff","text":"Go","session":"s","spoken":true}"#
    ))
    .unwrap();
    assert!(t.messages.iter().all(|m| m.kind == MessageKind::Message));
    let typed = thread(&format!(
        r#"{{"messages":[{}]}}"#,
        owner("Go", "2026-12-06T09:00:00Z", "s")
    ))
    .unwrap();
    assert_ne!(typed.messages[0].id(), t.messages[1].id());
    assert_ne!(t.messages[0].id(), t.messages[1].id());
    // With tafs cloud's own ids: a said turn is never the typed message or the voice's turn with that id.
    let t = thread(
        r#"{"messages":[
        {"id":"m1","at":"2026-12-06T09:00:00Z","from":"owner","kind":"message","text":"Go","session":"s"},
        {"id":"m1","at":"2026-12-06T09:00:00Z","from":"owner","kind":"message","text":"Go","session":"s","spoken":true},
        {"id":"m1","at":"2026-12-06T09:00:00Z","from":"voice","kind":"message","text":"Go","session":"s","spoken":true}]}"#,
    )
    .unwrap();
    let ids: Vec<_> = t.messages.iter().map(|m| m.id()).collect();
    assert_eq!(ids, ["s|owner|m1", "s|said|owner|m1", "s|said|voice|m1"]);
}

#[test]
fn a_call_s_turns_never_start_or_end_the_wait_for_the_taf_s_answer() {
    // Typed, then said in the call: the taf still owes its answer.
    let c = chat_of(&format!(
        r#"{{"messages":[{},{},{}]}}"#,
        owner("Refund order 12", "2026-11-16T09:00:00Z", "s"),
        said("owner", "and tell them", "2026-11-16T09:00:01Z", "s"),
        said("voice", "Sure.", "2026-11-16T09:00:02Z", "s")
    ));
    assert!(c.awaiting_reply());
    // Answered, then said in the call: nothing is owed.
    let c = chat_of(&format!(
        r#"{{"messages":[{},{},{}]}}"#,
        owner("Hi", "2026-11-16T09:00:00Z", "s"),
        taf("Hello", "2026-11-16T09:00:03Z", "s"),
        said("owner", "thanks", "2026-11-16T09:00:04Z", "s")
    ));
    assert!(!c.awaiting_reply());
    assert_eq!(c.to_follow(), None);
    // Only said: no wait.
    let c = chat_of(&format!(
        r#"{{"messages":[{}]}}"#,
        said("owner", "hello", "2026-11-16T09:00:00Z", "s")
    ));
    assert!(!c.awaiting_reply());
}

#[test]
fn a_call_s_turns_draw_as_said_the_voice_under_its_own_name() {
    let w = en();
    let c = chat_of(&format!(
        r#"{{"messages":[{},{},{}]}}"#,
        said("owner", "Hello!", "2026-11-16T09:00:00Z", "s"),
        said("voice", "Hi, I'm Rae.", "2026-11-16T09:00:01Z", "s"),
        taf("Done.", "2026-11-16T09:00:05Z", "s")
    ));
    let l = lines(
        &w,
        &c,
        &Whose {
            name: Some("Rae"),
            ask_coach: true,
        },
        &[],
        at("2026-11-16T10:00:00Z"),
    )
    .unwrap();
    let said: Vec<_> = l
        .lines
        .iter()
        .filter_map(|x| match x {
            Line::Said {
                voice,
                by,
                text,
                mark,
                sent,
            } => Some((
                *voice,
                by.clone(),
                text.clone(),
                mark.clone(),
                sent.is_some(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        said,
        [
            (false, None, "Hello!".into(), "Said in a call".into(), true),
            (
                true,
                Some("The voice".into()),
                "Hi, I'm Rae.".into(),
                "Said in a call".into(),
                true
            ),
        ]
    );
    // Only the taf's own answer is the taf's; no said line is the owner's, or held by the pin.
    let tafs: Vec<_> = l
        .lines
        .iter()
        .filter_map(|x| match x {
            Line::Taf { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(tafs, ["Done."]);
    assert!(!l.lines.iter().any(|x| matches!(x, Line::Owner { .. })));
    assert!(l.pins.is_empty());
}

/// contracts/conversation-failed.json's conversation, with no `failed` and `ended` set (a JSON
/// value, or left out), then changed by `edit`.
fn with_ended(
    ended: Option<Value>,
    edit: impl FnOnce(&mut serde_json::Map<String, Value>),
) -> TafChat {
    let path = format!(
        "{}/../../shared/contracts/conversation-failed.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    let mut answer = file["answer"].as_object().unwrap().clone();
    answer.remove("failed");
    if let Some(e) = ended {
        answer.insert("ended".into(), e);
    }
    edit(&mut answer);
    chat_of(&Value::Object(answer).to_string())
}

const ENDED_LINE: &str = "Ended at 11:23 · 1 action's outcome isn't known";

fn ended_shown(c: &TafChat) -> Option<String> {
    lines(
        &en(),
        c,
        &Whose {
            name: Some("Rae"),
            ask_coach: false,
        },
        &[],
        at("2026-11-16T10:00:00Z"),
    )
    .unwrap()
    .ended
}

#[test]
fn how_a_silent_run_ended_is_tafs_cloud_s_words_as_they_are_last_in_the_chat() {
    let c = with_ended(
        Some(serde_json::json!({"run": "r-7", "words": format!("  {ENDED_LINE} ")})),
        |_| {},
    );
    assert_eq!(
        c.thread.ended,
        Some(RunEnded {
            run: "r-7".into(),
            words: ENDED_LINE.into()
        })
    );
    assert_eq!(ended_shown(&c).as_deref(), Some(ENDED_LINE));
}

#[test]
fn an_ended_without_its_run_or_words_or_not_an_object_is_no_line_never_the_thread() {
    for e in [
        serde_json::json!({"words": ENDED_LINE}),
        serde_json::json!({"run": "", "words": ENDED_LINE}),
        serde_json::json!({"run": "r-7"}),
        serde_json::json!({"run": "r-7", "words": " "}),
        serde_json::json!({"run": 7, "words": ENDED_LINE}),
        serde_json::json!(ENDED_LINE),
        serde_json::json!([]),
        Value::Null,
    ] {
        let c = with_ended(Some(e.clone()), |_| {});
        assert!(c.loaded, "{e}: the thread still reads");
        assert_eq!(c.thread.ended, None, "{e}");
        assert_eq!(ended_shown(&c), None, "{e}");
    }
    assert_eq!(with_ended(None, |_| {}).thread.ended, None);
}

#[test]
fn not_while_failed_is_served_the_taf_is_at_work_or_the_chat_is_busy() {
    let e = || Some(serde_json::json!({"run": "r-7", "words": ENDED_LINE}));
    // A failed run says its own line.
    let failed = with_ended(e(), |a| {
        a.insert(
            "failed".into(),
            serde_json::json!({"run": "r-7", "words": "The taf stopped before it finished."}),
        );
    });
    assert_eq!(ended_shown(&failed), None);
    // A null `failed` is none.
    let null = with_ended(e(), |a| {
        a.insert("failed".into(), Value::Null);
    });
    assert_eq!(ended_shown(&null).as_deref(), Some(ENDED_LINE));
    // At work: its dots say so.
    let working = with_ended(e(), |a| {
        a.insert(
            "working".into(),
            serde_json::json!({"session": "s-1", "run": "r-8"}),
        );
    });
    assert!(working.thinking());
    assert_eq!(ended_shown(&working), None);
    // Sending, the owner just wrote, or a run followed live: its end isn't yet.
    let mut sending = with_ended(e(), |_| {});
    sending.sending = true;
    assert_eq!(ended_shown(&sending), None);
    let mut awaiting = with_ended(e(), |_| {});
    awaiting.awaiting = Some(at("2026-11-16T10:00:00Z"));
    assert_eq!(ended_shown(&awaiting), None);
    let mut live = with_ended(e(), |_| {});
    live.streaming(at("2026-11-16T10:00:00Z"));
    live.awaiting = None;
    assert!(live.live.is_some());
    assert_eq!(ended_shown(&live), None);
    // A run that failed part-way here says its own line.
    let mut here = with_ended(e(), |_| {});
    here.ended = Some(Ended::Failed {
        retry: "Plan my week".into(),
        repeat: crate::coach_send::Repeat::Heard(None),
    });
    assert_eq!(ended_shown(&here), None);
}

#[test]
fn the_chat_draws_how_a_silent_run_ended_in_the_dim_colour_last() {
    let page = include_str!("../../../tafs-app/src/taf_chat.rs");
    let at = page
        .find("if let Some(ended) = &lines.ended {")
        .expect("the chat draws `ended`");
    let capped = page.find("if let Some(capped) = &lines.capped {").unwrap();
    assert!(at > capped, "after the cap's line");
    let end = at + page[at..].find("\n        }\n").expect("the block ends");
    let block = &page[at..end];
    assert!(
        block.contains(r#"let l = text(ended, 14, 400, &["tafs-dim"]);"#),
        "{block}"
    );
    assert!(
        block.contains(r#"l.set_widget_name("chat.ended");"#),
        "{block}"
    );
    // The words can be copied, as docs/chat.md says, and the line is in the chat at all.
    assert!(block.contains("l.set_selectable(true);"), "{block}");
    assert!(block.contains("column.append(&l);"), "{block}");
}

/// contracts/conversation-failed.json's `failed`, changed by `edit`, on its conversation.
fn with_failed(edit: impl FnOnce(&mut serde_json::Map<String, Value>)) -> TafChat {
    let path = format!(
        "{}/../../shared/contracts/conversation-failed.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let mut file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    edit(file["answer"]["failed"].as_object_mut().unwrap());
    chat_of(&file["answer"].to_string())
}

fn failed_shown(c: &TafChat) -> Option<(String, Option<String>)> {
    let whose = Whose {
        name: Some("Rae"),
        ask_coach: false,
    };
    lines(&en(), c, &whose, &[], at("2026-11-16T10:00:00Z"))
        .unwrap()
        .failed
}

/// Attack: a scheduled taf breaks off half way, and whoever opens its chat later finds no word of it; or finds Try again under
/// a run that had sent something, and one press does it twice.
#[test]
fn a_chat_read_again_says_that_a_run_failed_and_offers_only_what_is_safe() {
    let w = en();
    let c = with_failed(|_| {});
    let served = c.thread.failed.clone().unwrap();
    assert!(served.retry && !served.words.is_empty());
    // tafs cloud's own words, its own word on the button, and the message that began that run.
    assert_eq!(
        failed_shown(&c),
        Some((served.words.clone(), served.label.clone()))
    );
    let mut again = c.clone();
    assert_eq!(again.retry_run().as_deref(), Some("Connect my Stripe"));
    // Pressed, it isn't offered again for that run, though the thread still serves it.
    assert_eq!(again.retry_run(), None);
    assert_eq!(failed_shown(&again), Some((served.words.clone(), None)));
    // Not safe, not said, or no text of a yes: the line alone.
    for no in [Value::Bool(false), Value::Null, "true".into()] {
        let c = with_failed(|f| {
            f.insert("retry".into(), no.clone());
        });
        assert_eq!(failed_shown(&c), Some((served.words.clone(), None)), "{no}");
        assert_eq!(c.clone().retry_run(), None);
    }
    // Another run's, such as one on its hour: no message of this chat began it.
    let other = with_failed(|f| {
        f.insert("run".into(), "run7".into());
    });
    assert_eq!(failed_shown(&other), Some((served.words.clone(), None)));
    // No word for the button: the app's own.
    let plain = with_failed(|f| {
        f.remove("retry_label");
    });
    assert_eq!(failed_shown(&plain).unwrap().1, w.line("chat.retry").ok());
    // With no words it's no line, and the thread still reads.
    let none = with_failed(|f| {
        f.insert("words".into(), " ".into());
    });
    assert!(none.loaded && none.thread.failed.is_none() && failed_shown(&none).is_none());
    // Not while the taf is at work, or a message is on its way.
    let mut busy = c.clone();
    busy.sending = true;
    assert_eq!(failed_shown(&busy), None);
    let mut busy = c;
    busy.awaiting = Some(at("2026-11-16T10:00:00Z"));
    assert_eq!(failed_shown(&busy), None);
}

/// Attack: followed here to its end, a run that acted is offered again since an older read of the thread said that it's safe.
#[test]
fn a_run_followed_here_goes_by_its_own_end_first() {
    use crate::coach_send::Repeat;
    let ended = |repeat| {
        let mut c = with_failed(|_| {});
        c.ended = Some(Ended::Failed {
            retry: "Pay it".into(),
            repeat,
        });
        c
    };
    assert_eq!(ended(Repeat::Heard(Some(false))).retry_run(), None);
    for yes in [Repeat::Heard(Some(true)), Repeat::Heard(None)] {
        assert_eq!(ended(yes).retry_run().as_deref(), Some("Pay it"));
        // The end alone isn't enough: the thread says it too, or nothing is offered.
        let mut unread = ended(yes);
        unread.thread.failed = None;
        assert_eq!(unread.retry_run(), None);
    }
    // An approval that came after its run had ended: nothing ran, and Retry stands with no word of tafs cloud's.
    let mut late = ended(Repeat::AsIs);
    late.thread.failed = None;
    assert_eq!(late.retry_run().as_deref(), Some("Pay it"));
}

/// `taf-chat.json`'s conversation, with `handling_count` set to `handling` (none: left out).
fn with_handling(handling: Option<&str>) -> TafThread {
    let mut answer: Value = serde_json::from_slice(&fixture("taf-chat.json")).unwrap();
    if let Some(h) = handling {
        answer["handling_count"] = serde_json::from_str(h).unwrap();
    }
    TafThread::read(&serde_json::to_vec(&answer).unwrap()).unwrap()
}

/// The running list's line (`handling_count`) is tafs cloud's, drawn as it is, trimmed, with a
/// mark only while something needs the person.
#[test]
fn the_handling_line_is_tafs_clouds_drawn_as_it_is() {
    let h = with_handling(Some(
        r#"{"open": 11, "need_you": 2, "line": " Handling 11 · 2 need you\n"}"#,
    ))
    .handling
    .unwrap();
    assert_eq!(
        h,
        HandlingCount {
            open: 11,
            need_you: 2,
            line: "Handling 11 · 2 need you".into()
        }
    );
    assert!(h.needs_you());
    let quiet = with_handling(Some(r#"{"open": 3, "need_you": 0, "line": "Handling 3"}"#))
        .handling
        .unwrap();
    assert_eq!(
        (quiet.line.as_str(), quiet.needs_you()),
        ("Handling 3", false)
    );
    // All of them may need the person.
    let all = with_handling(Some(
        r#"{"open": 2, "need_you": 2, "line": "Handling 2 · 2 need you"}"#,
    ))
    .handling
    .unwrap();
    assert!(all.needs_you());
}

/// A count that can't be true draws nothing, neither its line nor its mark, as the phones and the
/// Mac read it: more needing the person than are open, or a need-you that isn't a whole number
/// from 0 (missing, negative, a fraction or text).
#[test]
fn a_count_that_cannot_be_true_draws_none() {
    for wrong in [
        r#"{"open": 1, "need_you": 5, "line": "Handling 1 · 5 need you"}"#,
        r#"{"open": 3, "need_you": 4, "line": "Handling 3 · 4 need you"}"#,
        r#"{"open": 3, "need_you": -1, "line": "Handling 3"}"#,
        r#"{"open": 3, "need_you": 1.5, "line": "Handling 3"}"#,
        r#"{"open": 3, "need_you": "2", "line": "Handling 3"}"#,
        r#"{"open": 3, "line": "Handling 3"}"#,
    ] {
        let t = with_handling(Some(wrong));
        assert_eq!(t.handling, None, "{wrong}");
        assert!(!t.messages.is_empty(), "{wrong}");
    }
}

/// Nothing open, no line, or a field of another type: no line, and the rest of the chat read as
/// ever.
#[test]
fn no_handling_count_or_no_line_draws_none() {
    for none in [
        None,
        Some("null"),
        Some(r#"{"open": 0, "need_you": 0, "line": "Handling 0"}"#),
        Some(r#"{"open": 2, "need_you": 1}"#),
        Some(r#"{"open": 2, "need_you": 1, "line": "   "}"#),
        Some(r#"{"open": 2, "need_you": 1, "line": 3}"#),
        Some(r#"{"open": "2", "need_you": 1, "line": "Handling 2 · 1 needs you"}"#),
        Some(r#"{"open": 2.5, "line": "Handling 2"}"#),
        Some(r#""Handling 2""#),
        Some("[]"),
    ] {
        let t = with_handling(none);
        assert_eq!(t.handling, None, "{none:?}");
        assert!(!t.messages.is_empty(), "{none:?}");
    }
}

fn question(id: &str, at_: &str, session: &str, options: &str, answer: &str) -> String {
    format!(
        r#"{{"at":"{at_}","session":"{session}","run":"run1","component":{{"type":"ask_owner","id":"{id}","text":"Which shop?"{options}}}{answer}}}"#
    )
}

const SHOPS: &str = r#","options":[{"label":"Decathlon","value":"decathlon"},{"label":"Fnac","value":"fnac"},{"label":" ","value":"x"},{"label":"Amazon","value":""}]"#;

/// A taf's own question (`ask_owner`, docs/chat.md "A taf's question"), as Android's
/// TafQuestionCardTest: at its time among the words, its choices in the taf's labels, a choice sent
/// once with the question's own chat, and nothing to send once it's answered.
#[test]
fn a_taf_s_question_sits_at_its_time_and_a_choice_is_sent_once_with_its_chat() {
    let w = en();
    let m = taf("Which shop should I use?", "2026-12-09T09:00:00Z", "s1");
    let later = taf("Thanks.", "2026-12-09T09:05:00Z", "s1");
    let mut c = TafChat::new("taf-1");
    c.took(
        &w,
        thread(&format!(
            r#"{{"messages":[{m},{later}],"components":[{}]}}"#,
            question("q1", "2026-12-09T09:00:05Z", "s1", SHOPS, "")
        ))
        .unwrap(),
        at("2026-12-09T09:06:00Z"),
    );
    let whose = Whose {
        name: Some("Rae"),
        ask_coach: false,
    };
    let drawn = |c: &TafChat| {
        lines(&w, c, &whose, &[], at("2026-12-09T09:06:00Z"))
            .unwrap()
            .lines
            .into_iter()
            .filter(|l| !matches!(l, Line::Day(_)))
            .collect::<Vec<_>>()
    };
    // Between the words before it and after it, with the choices that have a label and a value.
    match &drawn(&c)[1] {
        Line::Question {
            id,
            text,
            options,
            answered: None,
            taken: false,
            ..
        } => {
            assert_eq!(id, "q1");
            assert_eq!(text, "Which shop?");
            let labels: Vec<&str> = options.iter().map(|o| o.label.as_str()).collect();
            assert_eq!(labels, vec!["Decathlon", "Fnac"]);
        }
        other => panic!("not the question: {other:?}"),
    }
    // A value it doesn't offer, or a question it doesn't have: nothing goes.
    assert!(c.answer_question("q1", "amazon").is_none());
    assert!(c.answer_question("q1", "x").is_none());
    assert!(c.answer_question("q9", "fnac").is_none());
    let (id, body, what) = c.answer_question("q1", "fnac").unwrap();
    assert_eq!((id.as_str(), what.as_str()), ("q1", "Which shop?"));
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        serde_json::json!({"answer": "fnac", "session": "s1"})
    );
    // Taken: its choices are off, and a second tap sends nothing.
    assert!(matches!(&drawn(&c)[1], Line::Question { taken: true, .. }));
    assert!(c.answer_question("q1", "decathlon").is_none());
    // It didn't go: the choices are back, with why.
    c.loop_not_taken("q1", Some("Couldn't send".into()));
    assert!(matches!(&drawn(&c)[1], Line::Question { taken: false, .. }));
    assert_eq!(c.error.as_deref(), Some("Couldn't send"));
}

#[test]
fn a_taf_s_question_answered_or_with_no_chat_sends_nothing_and_one_with_no_choices_is_words() {
    let w = en();
    let m = taf("Hmm.", "2026-12-09T09:00:00Z", "s1");
    let mut c = TafChat::new("taf-1");
    c.took(
        &w,
        thread(&format!(
            r#"{{"messages":[{m}],"components":[{},{},{},{}]}}"#,
            question(
                "q1",
                "2026-12-09T09:00:05Z",
                "s1",
                SHOPS,
                r#","answer":{"state":"answered","words":" Fnac "}"#
            ),
            question("q2", "2026-12-09T09:00:06Z", "", SHOPS, ""),
            question("q3", "2026-12-09T09:00:07Z", "s1", "", ""),
            // Another card's kind is no question.
            r#"{"at":"2026-12-09T09:00:08Z","session":"s1","component":{"type":"confirm","id":"c1","options":[{"label":"Yes","value":"yes"}]}}"#
        ))
        .unwrap(),
        at("2026-12-09T09:06:00Z"),
    );
    let t = c.thread.questions.clone();
    assert_eq!(
        t.iter().map(|q| q.id.as_str()).collect::<Vec<_>>(),
        vec!["q1", "q2", "q3"]
    );
    assert_eq!(t[0].answered.as_deref(), Some("Fnac"));
    assert!(c.answer_question("q1", "fnac").is_none());
    // kiff/agents takes a choice only from the question's own chat: with none, nothing goes.
    assert!(c.answer_question("q2", "fnac").is_none());
    // A question answered in words has no button.
    assert!(t[2].options.is_empty());
    assert!(c.answer_question("q3", "fnac").is_none());
}

/// Attack: the person's words that Coach hands a taf written over what they'd typed there, or put
/// in twice when Coach's card is tapped again.
#[test]
fn coachs_words_go_ahead_of_what_was_typed_and_never_twice() {
    assert_eq!(brought("Send the invoice", ""), "Send the invoice");
    assert_eq!(brought("  Send the invoice \n", "  "), "Send the invoice");
    assert_eq!(
        brought("Send the invoice", "and copy me"),
        "Send the invoice\nand copy me"
    );
    let once = brought("Send the invoice", "and copy me");
    assert_eq!(
        brought("Send the invoice", &once),
        once,
        "a second tap adds nothing"
    );
    assert_eq!(
        brought("   ", "and copy me"),
        "and copy me",
        "no words, the box as it was"
    );
}

/// A line typed under a taf's question names it (`answers`), so it reaches the run that asked:
/// only the question still open and drawn last above the input, with its run and its card's id;
/// none under an answered one, one with anything drawn after it, or one that names no run.
#[test]
fn a_line_typed_under_a_tafs_open_question_names_it_and_under_none_names_nothing() {
    let w = en();
    let now = at("2026-12-09T09:30:00Z");
    let asked = taf("Is she staying?", "2026-12-09T09:00:00Z", "s1");
    let q = |answer: &str| question("q1", "2026-12-09T09:00:05Z", "s1", "", answer);
    let read = |messages: &str, components: &str| {
        let mut c = TafChat::new("taf-1");
        c.took(
            &w,
            thread(&format!(
                r#"{{"messages":[{messages}],"components":[{components}]}}"#
            ))
            .unwrap(),
            now,
        );
        c
    };
    let named = Some(("run1".to_string(), "q1".to_string()));
    assert_eq!(read(&asked, &q("")).answers(now), named);
    // Answered already: a line typed now answers nothing.
    let answered = q(r#","answer":{"words":"Yes"}"#);
    assert_eq!(read(&asked, &answered).answers(now), None);
    // The taf's own words after it: the question no longer stands last above the input.
    let after = taf("Anything else?", "2026-12-09T09:01:00Z", "s1");
    assert_eq!(read(&format!("{asked},{after}"), &q("")).answers(now), None);
    // The person's own line after it, a first try of the answer: skipped, so the next still names it.
    let mine = asked
        .replace(r#""from":"taf""#, r#""from":"owner""#)
        .replace("Is she staying?", "She's staying.")
        .replace("2026-12-09T09:00:00Z", "2026-12-09T09:01:00Z");
    assert!(mine.contains(r#""from":"owner""#), "{mine}");
    assert_eq!(read(&format!("{asked},{mine}"), &q("")).answers(now), named);
    // A held call drawn after it, the person's line between or not: it names nothing.
    let mut held = read(&format!("{asked},{mine}"), &q(""));
    held.held_drawn = vec![("held-1".into(), at("2026-12-09T09:00:30Z"))];
    assert_eq!(held.answers(now), None);
    // One held before it leaves it last.
    held.held_drawn = vec![("held-1".into(), at("2026-12-09T08:59:00Z"))];
    assert_eq!(held.answers(now), named);
    // No question at all.
    assert_eq!(read(&asked, "").answers(now), None);
    // A question that names no run is never named.
    let no_run = q("").replace(r#""run":"run1","#, "");
    assert_eq!(read(&asked, &no_run).answers(now), None);
}

/// A line typed under the taf's open question carries it (`answers`) on the message route, even
/// with a run at work, so it never goes to that run's `steer`; one under no open question goes as
/// before, and one with files carries none.
#[test]
fn a_line_under_the_tafs_open_question_is_sent_as_its_answer_and_any_other_as_before() {
    let w = en();
    let now = at("2026-12-09T09:02:00Z");
    let asked = taf("Is she staying?", "2026-12-09T09:00:00Z", "s1");
    let chat = |components: &str| {
        let mut c = TafChat::new("taf-1");
        c.took(
            &w,
            thread(&format!(
                r#"{{"messages":[{asked}],"components":[{components}],"working":{{"session":"s9","run":"run9"}}}}"#
            ))
            .unwrap(),
            now,
        );
        c
    };
    let open = question("q1", "2026-12-09T09:00:05Z", "s1", "", "");
    let mut c = chat(&open);
    assert!(c.thinking());
    match c.submit(&w, "Greta, the one you named.", now).unwrap() {
        Submit::Send(d) => assert_eq!(d.answers, Some(("run1".into(), "q1".into()))),
        other => panic!("{other:?}"),
    }
    // No open question: a run at work takes the line, as before.
    let mut c = chat("");
    assert!(matches!(
        c.submit(&w, "and 4411", now).unwrap(),
        Submit::Steer { run, .. } if run == "run9"
    ));
    // With files, it's a message of its own, answering nothing.
    let mut c = chat(&open);
    let file = crate::coach::Attachment {
        id: "file_1".into(),
        kind: "file".into(),
        media_type: "application/pdf".into(),
        name: "a.pdf".into(),
        size: 1,
    };
    let d = c.deliver_with("here it is", vec![file], now).unwrap();
    assert_eq!(d.answers, None);
    // The body carries it as tafs cloud reads it, and only when there's one.
    let body = crate::coach_send::answered_body(
        br#"{"text":"t"}"#.to_vec(),
        Some(&("run1".into(), "q1".into())),
    );
    let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        v["answers"],
        serde_json::json!({"run": "run1", "card": "q1"})
    );
    assert_eq!(
        crate::coach_send::answered_body(br#"{"text":"t"}"#.to_vec(), None),
        br#"{"text":"t"}"#.to_vec()
    );
}
