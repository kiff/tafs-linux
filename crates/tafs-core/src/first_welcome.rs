//! The first-run welcome after signing in (the two pages of `first_pages`), once
//! per person on any device, as tafs cloud keeps it (`GET`/`POST /v1/me/welcome`, the shared flow
//! `contracts/flows/welcome.json`). An app asks tafs cloud and never decides by a mark of its own:
//! missing the welcome once is better than showing it again.

use std::time::Duration;

use serde_json::Value;

use crate::signin::{Answer, KiffError};

/// tafs cloud's route: `GET` asks, `POST` records Let's go.
pub const PATH: &str = "/v1/me/welcome";

/// How long the app waits for the read after a sign-in that worked: past it, no welcome, and the
/// app opens, so a slow tafs cloud never holds the person. Windows' wait (`Welcome.Wait`); one
/// number for every app is the shared flow's open question.
pub const WAIT: Duration = Duration::from_secs(2);

/// What Let's go sends: nothing more than that it was seen.
pub const SEEN_BODY: &[u8] = b"{}";

/// What the page on the yes sends when its button goes on: it's been read, on any device.
pub const YES_READ_BODY: &[u8] = br#"{"seen":"yes"}"#;

/// Whether the page on the yes shows before the first yes: unless tafs cloud says, whole, that this
/// person has read it. The other way round from [`shows`]: a second reading costs nothing, and a
/// yes asked for with no word of what it does is what the page is there to end. `None`: no answer.
pub fn yes_shows(read: Option<&Result<Answer, KiffError>>) -> bool {
    let Some(Ok(answer)) = read else {
        return true;
    };
    !(answer.status == 200
        && serde_json::from_slice::<Value>(&answer.body)
            .is_ok_and(|v| v.get("yes").and_then(|y| y.get("show")) == Some(&Value::Bool(false))))
}

/// What tafs cloud says of the first Card's page (`first_card.show`): whether this person has
/// approved a Card yet, kept by tafs cloud from KIFF's word of each yes, whatever app gave it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstCard {
    /// `show: true`: they've approved none yet.
    Show,
    /// `show: false`: they have.
    Done,
    /// No word: no answer, a refusal, an older tafs cloud, or another shape.
    NotSaid,
}

/// `first_card.show` in a 200's body, exactly `true` or `false`; anything else is no word.
pub fn first_card(read: Option<&Result<Answer, KiffError>>) -> FirstCard {
    let Some(Ok(answer)) = read else {
        return FirstCard::NotSaid;
    };
    if answer.status != 200 {
        return FirstCard::NotSaid;
    }
    match serde_json::from_slice::<Value>(&answer.body)
        .ok()
        .and_then(|v| v.get("first_card")?.get("show")?.as_bool())
    {
        Some(true) => FirstCard::Show,
        Some(false) => FirstCard::Done,
        None => FirstCard::NotSaid,
    }
}

/// Whether the first Card's page shows: tafs cloud's word where it gave one, and only where it
/// gave none, what this app's own list says (`list_first`: no taf of theirs approved on it).
pub fn first_card_goes(said: FirstCard, list_first: bool) -> bool {
    match said {
        FirstCard::Show => true,
        FirstCard::Done => false,
        FirstCard::NotSaid => list_first,
    }
}

/// What the window does once the read is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// The two pages, then Coach.
    Celebrate,
    /// The app, with no welcome.
    App,
    /// Nothing: the read was for a session that has ended or been replaced since.
    Nothing,
}

/// Whether tafs cloud said to show it: a 200 whose `welcome.show` is exactly `true`. A refusal, an
/// older tafs cloud (404), or an answer without `show` draws none, whatever its body says.
pub fn shows(answer: &Answer) -> bool {
    answer.status == 200
        && serde_json::from_slice::<Value>(&answer.body)
            .is_ok_and(|v| v.get("welcome").and_then(|w| w.get("show")) == Some(&Value::Bool(true)))
}

/// After the read: `read` is tafs cloud's answer, or why it didn't come (`Err`), and `None` when it
/// came after [`WAIT`]. The welcome shows only when tafs cloud said so in time, for the session
/// still signed in; an answer for another session changes nothing.
pub fn decide(read: Option<&Result<Answer, KiffError>>, same_session: bool) -> Next {
    if !same_session {
        return Next::Nothing;
    }
    match read {
        Some(Ok(answer)) if shows(answer) => Next::Celebrate,
        _ => Next::App,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, body: &str) -> Answer {
        Answer {
            status,
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn only_a_200_with_show_true_shows_it() {
        assert!(shows(&answer(200, r#"{"welcome":{"show":true}}"#)));
        assert!(shows(&answer(
            200,
            r#"{"welcome":{"show":true,"later":1}}"#
        )));
        for body in [
            r#"{"welcome":{"show":false}}"#,
            r#"{"welcome":{}}"#,
            r#"{"welcome":{"show":"true"}}"#,
            r#"{"welcome":{"show":1}}"#,
            r#"{"show":true}"#,
            r#"{"welcome":true}"#,
            r#"{"welcome":[{"show":true}]}"#,
            r#"{"welcome":null}"#,
            "[]",
            "<html>",
            "",
        ] {
            assert!(!shows(&answer(200, body)), "{body}");
        }
        // A refusal never shows it, whatever its body says.
        for status in [201, 204, 404, 500, 503] {
            assert!(
                !shows(&answer(status, r#"{"welcome":{"show":true}}"#)),
                "{status}"
            );
        }
    }

    #[test]
    fn after_the_read_the_celebration_the_app_or_nothing() {
        let yes = Ok(answer(200, r#"{"welcome":{"show":true}}"#));
        assert_eq!(decide(Some(&yes), true), Next::Celebrate);
        assert_eq!(decide(Some(&yes), false), Next::Nothing);
        assert_eq!(decide(None, true), Next::App);
        assert_eq!(decide(Some(&Err(KiffError::Offline)), true), Next::App);
        assert_eq!(SEEN_BODY, b"{}");
    }

    /// Attack: the first Card's page shown again after a yes given on another device, or held back
    /// before the first, because this app counted its own list where tafs cloud had said.
    #[test]
    fn the_first_cards_page_is_tafs_clouds_word_and_the_list_only_where_it_gave_none() {
        let read = |status: u16, body: &str| Some(Ok(answer(status, body)));
        let said = |r: Option<Result<Answer, KiffError>>| first_card(r.as_ref());
        assert_eq!(
            said(read(200, r#"{"first_card":{"show":true}}"#)),
            FirstCard::Show
        );
        assert_eq!(
            said(read(
                200,
                r#"{"first_card":{"show":false,"approved_at":"2026-12-30T10:00:00Z"}}"#
            )),
            FirstCard::Done
        );
        for none in [
            r#"{"welcome":{"show":true}}"#,
            r#"{"first_card":{"show":"false"}}"#,
            r#"{"first_card":true}"#,
            "not json",
        ] {
            assert_eq!(said(read(200, none)), FirstCard::NotSaid, "{none}");
        }
        assert_eq!(
            said(read(404, r#"{"first_card":{"show":false}}"#)),
            FirstCard::NotSaid
        );
        assert_eq!(said(None), FirstCard::NotSaid);
        // tafs cloud's word wins over the list both ways; the list counts only where it's silent.
        assert!(first_card_goes(FirstCard::Show, false));
        assert!(!first_card_goes(FirstCard::Done, true));
        assert!(first_card_goes(FirstCard::NotSaid, true));
        assert!(!first_card_goes(FirstCard::NotSaid, false));
    }
}
