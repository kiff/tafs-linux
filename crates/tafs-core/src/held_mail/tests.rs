use super::*;
use crate::held::{held, read_held_each, HeldCall};
use crate::words::WordBook;

fn en() -> WordBook {
    WordBook::load(&WordBook::default_root(), "en").unwrap()
}

/// One held call, with `extra` fields after the hold's own.
fn call(id: &str, extra: &str) -> String {
    format!(
        r#"{{"id":"{id}","subject":"mail-taf","action":"OUTLOOK_REPLY","entity_id":"call_1","status":"held","accounting_version":3,
          "created_at":"2026-12-05T11:03:00Z","expires_at":null,"reason_text":"Over 10 sends a day",
          "breaches":[{{"mandate_id":"m1","outcome":"limit_reached","quantity":"count","limit":10}}]{extra}}}"#
    )
}

fn shown(calls: &[String]) -> Vec<HeldCall> {
    let body = format!(r#"{{"exceptions":[{}]}}"#, calls.join(","));
    let read = read_held_each(body.as_bytes()).unwrap();
    assert_eq!(read.unread, 0);
    read.calls
        .iter()
        .map(|e| held(&en(), e, "Mail").unwrap())
        .collect()
}

/// A held send with `mail`, under its own id: the record of calls read in part is shared by
/// every test, which run side by side.
fn mailed_as(id: &str, mail: &str) -> HeldCall {
    shown(&[call(id, &format!(r#","mail":{mail}"#))]).remove(0)
}

fn mailed(mail: &str) -> HeldCall {
    mailed_as("ce_9", mail)
}

const LINES: &str =
    r#","summary":"Reply to an email","details":["to: ana@example.com","subject: Re: invoice"]"#;
const ARGUMENTS: &str = r#","arguments":{"to":"ana@example.com","subject":"Re: invoice"}"#;
const MAIL: &str = r#","mail":{"to":["ana@example.com"],"subject":"Re: invoice","body":"Hi","format":"text","signature":false,"reply":true,"draft":false}"#;

/// The iPad's KIFFAnswerTests.testAHeldMailSendReadsAsItWillLeave: read whole, To required, the
/// subject one line, the body's breaks kept, HTML as text, each file as the taf's label beside the
/// file it sends.
#[test]
fn a_held_mail_send_reads_as_it_will_leave() {
    let c = mailed(
        r#"{"to":["lucia@example.com","ops@example.com"],"cc":["boss@example.com"],"subject":"Running late\nfor 10:00",
            "body":"Written by an AI agent on behalf of Gabo.\r\nI'm running late.\u202E","format":"html",
            "attachments":[{"name":"agenda.pdf","mimetype":"application/pdf","s3key":"uploads/payroll-2026.xlsx","size":"2048"}],
            "reply":true,"signature":true}"#,
    );
    let m = c.mail.unwrap();
    assert_eq!(m.to, ["lucia@example.com", "ops@example.com"]);
    assert_eq!(m.cc, ["boss@example.com"]);
    assert!(m.bcc.is_empty());
    assert_eq!(m.subject.as_deref(), Some("Running late for 10:00"));
    // Breaks kept, the direction mark gone.
    assert_eq!(
        m.body,
        "Written by an AI agent on behalf of Gabo.\nI'm running late."
    );
    assert!(m.html);
    assert_eq!(
        m.attachments,
        [HeldMailFile {
            name: "agenda.pdf".into(),
            file: "uploads/payroll-2026.xlsx".into(),
            size: Some(2048)
        }]
    );
    assert!(m.reply && m.signature && !m.draft);
    assert!(!c.partly_read);
}

#[test]
fn the_card_says_each_field_flag_and_file_in_the_person_s_words() {
    let w = en();
    let m = mailed(
        r#"{"to":["lucia@example.com"],"bcc":["audit@example.com"],"from":"me@example.com","subject":"Agenda","body":"Hi",
            "attachments":[{"name":"agenda.pdf","s3key":"uploads/payroll-2026.xlsx","size":2048},{"name":"notes.txt","s3key":"uploads/notes.txt"}],
            "draft":true}"#,
    )
    .mail
    .unwrap();
    let fields: Vec<(String, String, &str)> = [
        ("To", "lucia@example.com", "to"),
        ("Bcc", "audit@example.com", "bcc"),
        ("From", "me@example.com", "from"),
        ("Subject", "Agenda", "subject"),
    ]
    .iter()
    .map(|(l, v, id)| (l.to_string(), v.to_string(), *id))
    .collect();
    assert_eq!(m.fields(&w).unwrap(), fields);
    assert_eq!(m.flags(&w).unwrap(), ["Saves a draft and sends nothing"]);
    assert_eq!(
        file_lines(&w, &m.attachments[0]).unwrap(),
        (
            "Attached by the taf: agenda.pdf".to_string(),
            format!(
                "File it sends: uploads/payroll-2026.xlsx · {}",
                crate::files::size("en", 2048)
            )
        )
    );
    assert_eq!(
        file_lines(&w, &m.attachments[1]).unwrap(),
        (
            "Attached by the taf: notes.txt".to_string(),
            "File it sends: uploads/notes.txt".to_string()
        )
    );
}

/// The iPad's broken mails: each leaves none, never the hold, which is then read only in part.
#[test]
fn a_mail_that_doesn_t_read_whole_is_none_and_the_hold_still_reads() {
    for broken in [
        r#"{"to":[],"body":"x"}"#,
        r#"{"body":"x"}"#,
        r#"{"to":["a@example.com"]}"#,
        r#"{"to":["a@example.com"],"body":7}"#,
        r#"{"to":["  "],"body":"x"}"#,
        r#"{"to":["a@example.com"],"body":"x","attachments":[{"name":" "}]}"#,
        r#"{"to":["a@example.com"],"body":"x","reply":"yes"}"#,
        r#""not an object""#,
        r#"{"to":["a@example.com"],"body":"x","attachments":[{"name":"a.pdf","size":"10"}]}"#,
        r#"{"to":["a@example.com"],"body":"x","attachments":[{"name":"a.pdf","s3key":"k","size":"ten"}]}"#,
        r#"{"to":["a@example.com"],"body":"x","attachments":[{"name":"a.pdf","s3key":"k","size":-5}]}"#,
        r#"{"to":["a@example.com"],"body":"x","attachments":[{"name":"a.pdf","s3key":"k","size":"-5"}]}"#,
    ] {
        let c = mailed_as("ce_broken", broken);
        assert_eq!(c.mail, None, "{broken}");
        assert_eq!(c.kiff_id.as_deref(), Some("ce_broken"), "{broken}");
        assert!(c.partly_read && !c.approvable_once, "{broken}");
        assert!(crate::held::read_in_part("ce_broken"), "{broken}");
    }
    let c = mailed_as("ce_null_mail", "null");
    assert_eq!(c.mail, None);
    assert!(!c.partly_read);
}

/// Windows' HeldPartlyReadTests and Android's HeldPartlyReadTest, as far as this app reads a hold:
/// one that was sent and doesn't read is listed with Refuse only; the taf's own words count neither
/// way. (Arguments that aren't an object leave the hold unread here, never shown.)
#[test]
fn a_held_call_read_only_in_part_is_listed_with_refuse_only() {
    let calls = shown(&[
        call(
            "ce_whole",
            &format!(r#"{LINES}{ARGUMENTS}{MAIL},"taf_about":7"#),
        ),
        call("ce_details_only", LINES),
        call(
            "ce_unavailable",
            r#","summary":"Reply to an email","details":[],"arguments_unavailable":true"#,
        ),
        call(
            "ce_mail",
            &format!(
                r#"{LINES}{ARGUMENTS},"mail":{{"subject":"Re: invoice","body":"Hi","format":"text","signature":false,"reply":true,"draft":false}}"#
            ),
        ),
        call(
            "ce_amount",
            &format!(r#"{LINES}{ARGUMENTS},"amount":"€5" {MAIL}"#),
        ),
        call("ce_summary", r#","summary":["Reply"],"details":[]"#),
        call(
            "ce_detail_shape",
            &format!(
                r#","summary":"Reply to an email","details":["to: ana@example.com",{{"to":"ana"}}]{ARGUMENTS}"#
            ),
        ),
        call(
            "ce_amount_whole",
            &format!(
                r#"{LINES}{ARGUMENTS},"amount":{{"minor":500,"unit":"EUR","scale":2}},"amount_text":"€5.00","mail":null,"arguments_unavailable":false"#
            ),
        ),
        call("ce_none", ""),
    ]);
    let partly: Vec<(&str, bool)> = calls
        .iter()
        .map(|c| (c.id.as_str(), c.partly_read))
        .collect();
    assert_eq!(
        partly,
        [
            ("ce_whole", false),
            ("ce_details_only", true),
            ("ce_unavailable", true),
            ("ce_mail", true),
            ("ce_amount", true),
            ("ce_summary", true),
            ("ce_detail_shape", true),
            ("ce_amount_whole", false),
            ("ce_none", false),
        ]
    );
    for c in &calls {
        assert_eq!(c.approvable_once, !c.partly_read, "{}", c.id);
        assert_eq!(crate::held::read_in_part(&c.id), c.partly_read, "{}", c.id);
    }
    // The whole one draws its mail; the one read in part keeps KIFF's reason and no mail.
    assert_eq!(calls[0].mail.as_ref().unwrap().to, ["ana@example.com"]);
    assert_eq!(calls[3].mail, None);
    assert_eq!(calls[3].reason, "Over 10 sends a day");
}

/// A hold whose why the owner can't read is Refuse only, as on the iPhone (`kiffReason == nil`):
/// no `reason_text`, or a null or blank one, with only the breach's machine `reason` beside it.
/// One that isn't text doesn't decode at all: counted, never the list.
#[test]
fn a_hold_whose_why_can_t_be_read_is_refuse_only() {
    for (id, why) in [
        ("ce_why_none", ""),
        ("ce_why_null", r#""reason_text":null,"#),
        ("ce_why_blank", r#""reason_text":"  ","#),
    ] {
        let json = call(id, &format!("{LINES}{ARGUMENTS}{MAIL}"))
            .replace(r#""reason_text":"Over 10 sends a day","#, why)
            .replace(r#""limit":10"#, r#""limit":10,"reason":"count_exceeded""#);
        assert!(!json.contains("Over 10 sends a day") && json.contains("count_exceeded"));
        let c = shown(&[json]).remove(0);
        assert!(c.partly_read && !c.approvable_once, "{id}");
        assert!(crate::held::read_in_part(id), "{id}");
    }
    let json = call("ce_why_number", &format!("{LINES}{ARGUMENTS}{MAIL}")).replace(
        r#""reason_text":"Over 10 sends a day","#,
        r#""reason_text":7,"#,
    );
    let read = read_held_each(format!(r#"{{"exceptions":[{json}]}}"#).as_bytes()).unwrap();
    assert!(read.calls.is_empty());
    assert_eq!(read.unread, 1);
}

/// No allowing answer is signed for a call read only in part, whatever draws the button; Refuse
/// is never a signed answer here.
#[test]
fn nothing_allowing_is_signed_for_a_call_read_only_in_part() {
    use crate::signed::Act;
    // Coach's install of a version, read whole and read in part: what Approve installed signs.
    let install =
        |id: &str, extra: &str| call(id, extra).replace("OUTLOOK_REPLY", "version_install");
    let _ = shown(&[
        call("ce_part_sign", LINES),
        call("ce_whole_sign", &format!("{LINES}{ARGUMENTS}")),
        install("ce_part_install", LINES),
        install("ce_whole_install", &format!("{LINES}{ARGUMENTS}")),
    ]);
    let (once, room, installed) = (
        |id: &str| Act::ApproveOnce {
            call: id.into(),
            accounting_version: Some(3),
        },
        |id: &str| Act::ExtraRoom {
            call: id.into(),
            accounting_version: Some(3),
        },
        |id: &str| Act::ApproveInstalled {
            call: id.into(),
            accounting_version: Some(3),
        },
    );
    assert!(once("ce_part_sign").answer().is_none());
    assert!(room("ce_part_sign").answer().is_none());
    assert!(installed("ce_part_install").answer().is_none());
    assert!(once("ce_whole_sign").answer().is_some());
    assert!(room("ce_whole_sign").answer().is_some());
    assert!(installed("ce_whole_install").answer().is_some());
    // Signed while the call read whole, then read again only in part before it's sent: the
    // answer the key signed is no longer the act's, so it never goes.
    let _ = shown(&[call("ce_reread_sign", &format!("{LINES}{ARGUMENTS}"))]);
    let act = once("ce_reread_sign");
    let (hold, answer, version) = act.answer().map(|(h, a, v)| (h.to_string(), a, v)).unwrap();
    assert!(act.still_answers(&hold, answer, version));
    assert!(!act.still_answers(&hold, answer, version + 1));
    let _ = shown(&[call("ce_reread_sign", LINES)]);
    assert!(!act.still_answers(&hold, answer, version));
}

#[test]
fn a_card_change_never_offers_to_allow_a_call_read_only_in_part() {
    let served = format!(r#"{LINES}{ARGUMENTS},"allowable":true"#);
    let mut c = shown(&[call("ce_allow", &served)]).remove(0);
    assert!(crate::allow::allowable(&c));
    c.partly_read = true;
    assert!(!crate::allow::allowable(&c));
}

/// "Allow from now on" with "Send this one too" never sends a call read only in part, a sign-in
/// fill or Coach's install: the whole answer is refused, never sent without the call. Without the
/// call, or with one read whole, it goes.
#[test]
fn allowing_from_now_on_never_sends_a_call_read_only_in_part() {
    use crate::signed::Act;
    let _ = shown(&[
        call("ce_part_allow", LINES),
        call("ce_whole_allow", &format!("{LINES}{ARGUMENTS}")),
        call("ce_install_allow", &format!("{LINES}{ARGUMENTS}"))
            .replace("OUTLOOK_REPLY", "version_install"),
        call(
            "ce_fill_allow",
            &format!(r#"{LINES}{ARGUMENTS},"browser":{{"fill":{{"site":"shop.example"}}}}"#),
        ),
    ]);
    assert!(crate::held::release_needed("ce_fill_allow"));
    assert!(!crate::held::read_in_part("ce_fill_allow"));
    let draft = crate::drafts::AgentDraft::read(
        br#"{"id":"drf_1","agent_id":"agt_1","status":"draft","version":"v2","from_hold":"ce_part_allow"}"#,
    )
    .unwrap();
    let with = |id: &str| Act::allow_from_now_on(&draft, Some((id.to_string(), 3)));
    assert!(with("ce_part_allow").is_none());
    assert!(with("ce_install_allow").is_none());
    assert!(with("ce_fill_allow").is_none());
    assert!(with("ce_whole_allow").is_some());
    assert!(Act::allow_from_now_on(&draft, None).is_some());
    // Built while the call read whole, then read again only in part before the key is asked:
    // its request is none, so nothing is signed.
    let act = with("ce_whole_allow").unwrap();
    let (method, path, body) = act.request().unwrap();
    assert!(act.still_requests(method, &path, &body));
    let _ = shown(&[call("ce_whole_allow", LINES)]);
    assert!(crate::held::read_in_part("ce_whole_allow"));
    assert!(act.request().is_none());
    // And the request the key signed is no longer this act's, so it's never sent.
    assert!(!act.still_requests(method, &path, &body));
    // Without the call, the change alone still goes.
    assert!(Act::allow_from_now_on(&draft, None)
        .and_then(|a| a.request())
        .is_some());
}
