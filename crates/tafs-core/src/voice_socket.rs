//! A voice call's socket with the relay (`contracts/voice-call-socket.json`): the hello first,
//! then 16-bit PCM at 24 kHz mono both ways, and the relay's messages, read strictly. A text that
//! isn't a message, or a named type not as the contract says, ends the call; a type the contract
//! doesn't name is left, so a type the relay adds later can't end a call on an older app. Audio
//! that isn't whole 16-bit PCM of at most 16 KB is dropped. The app decides nothing, masks nothing and holds no key: it shows what the relay says.

use serde_json::Value;

use crate::voice::VoiceStart;
use crate::words::WordBook;

/// 24 kHz, mono, 16-bit little-endian, both ways.
pub const SAMPLE_RATE: u32 = 24_000;
/// The largest audio frame either side sends.
pub const MAX_FRAME: usize = 16 * 1024;
/// The hello goes first, within this, or the relay ends the call.
pub const HELLO_WITHIN_MS: u64 = 5_000;
/// How long the socket has to open, both dials together: a relay waking from zero takes about 24 s.
pub const OPEN_WITHIN_MS: u64 = 30_000;
/// How long one dial's TLS and WebSocket handshake may take.
pub const HANDSHAKE_WITHIN_MS: u64 = 25_000;
/// A first socket that fails before it opens is dialled once more, this long after.
pub const REDIAL_AFTER_MS: u64 = 1_000;

/// The line a socket's failure leaves in the log: numbers only, never the address, the ticket or
/// the session.
pub fn socket_failed_line(status: u16, opened: bool, after_ms: u128) -> String {
    format!("voice_socket_failed status={status} opened={opened} after_ms={after_ms}")
}

/// The first message: the start's ticket and session, never printed.
pub fn hello(start: &VoiceStart) -> String {
    serde_json::json!({"type": "hello", "ticket": start.ticket, "voice_session": start.voice_session})
        .to_string()
}

/// The tap during a call: cancels the send in its window, or stops the run.
pub fn stop() -> String {
    r#"{"type":"stop"}"#.into()
}

pub fn hangup() -> String {
    r#"{"type":"hangup"}"#.into()
}

/// Mute or Unmute from the call bar: the relay then waits longer before a quiet call ends. The
/// microphone's frames keep going, as silence, either way.
pub fn mute(on: bool) -> String {
    serde_json::json!({"type": "mute", "on": on}).to_string()
}

/// An audio frame either way: whole 16-bit samples, not empty, at most 16 KB.
pub fn audio_ok(frame: &[u8]) -> bool {
    !frame.is_empty() && frame.len().is_multiple_of(2) && frame.len() <= MAX_FRAME
}

/// How loud a frame is, 0 to 1 (its RMS against full scale, doubled and capped): the call's
/// rings follow it.
pub fn level(frame: &[u8]) -> f64 {
    if !audio_ok(frame) {
        return 0.0;
    }
    let n = frame.len() / 2;
    let sum: f64 = frame
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f64::from(i16::from_le_bytes(*b)) / 32768.0)
        .map(|x| x * x)
        .sum();
    ((sum / n as f64).sqrt() * 2.0).min(1.0)
}

/// How often an open call tells the relay what its microphone and socket did (`mic`).
pub const MIC_EVERY_MS: u64 = 5_000;

/// What a call's microphone and socket did so far, as whole numbers only: no audio and no words.
/// The relay logs the last it was sent on the call's end (`mic_*`), so a call it ends itself still
/// says whether the microphone heard, converted and sent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MicCounts {
    /// Buffers the microphone gave.
    pub buffers: u64,
    /// Of those, the ones that were the wire's 16-bit PCM, and their bytes.
    pub converted: u64,
    pub failed: u64,
    pub bytes: u64,
    /// What the microphone captured at.
    pub channels: u64,
    pub rate: u64,
    /// The socket's audio sends, and the ones that failed.
    pub sent: u64,
    pub send_failed: u64,
    /// Whether voice processing is on: 1 or 0.
    pub processed: u64,
    /// The loudest sample heard so far, 0 to 32768: 0 means every buffer was exact silence.
    pub peak: u64,
    /// The taf's voice: frames the speaker wrote (`played`), and frames it didn't (`play_dropped`:
    /// no speaker, a write that failed, or the call already ended), so the relay's end says whether
    /// the taf was heard here or no voice came. A frame the relay's `flush` dropped is neither.
    pub played: u64,
    pub play_dropped: u64,
}

impl MicCounts {
    /// A call on this computer before anything is heard: the audio server's simple API captures
    /// the wire's own 16-bit PCM, mono, at its rate, with no voice processing.
    pub fn here() -> MicCounts {
        MicCounts {
            channels: 1,
            rate: u64::from(SAMPLE_RATE),
            processed: 0,
            ..MicCounts::default()
        }
    }

    /// One buffer the microphone gave: whole PCM counts as converted, with its bytes and its
    /// loudest sample; anything else as failed.
    pub fn heard(&mut self, frame: &[u8]) {
        self.buffers += 1;
        if audio_ok(frame) {
            self.converted += 1;
            self.bytes += frame.len() as u64;
            self.peak = self.peak.max(peak(frame));
        } else {
            self.failed += 1;
        }
    }
}

/// A frame's loudest sample, as the wire's 16-bit magnitude (0 to 32768).
pub fn peak(frame: &[u8]) -> u64 {
    frame
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| u64::from(i16::from_le_bytes(*b).unsigned_abs()))
        .max()
        .unwrap_or(0)
}

/// The `mic` message: the counts, each a whole number from 0 to 2^31 − 1, and nothing else.
pub fn mic(c: &MicCounts) -> String {
    let n = |v: u64| v.min(0x7fff_ffff);
    serde_json::json!({
        "type": "mic",
        "buffers": n(c.buffers),
        "converted": n(c.converted),
        "failed": n(c.failed),
        "bytes": n(c.bytes),
        "channels": n(c.channels),
        "rate": n(c.rate),
        "sent": n(c.sent),
        "send_failed": n(c.send_failed),
        "processed": n(c.processed),
        "peak": n(c.peak),
        "played": n(c.played),
        "play_dropped": n(c.play_dropped),
    })
    .to_string()
}

/// What the relay says doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    Listening,
    Heard,
    Holding,
    /// The request goes to the taf after this window, unless the tap cancels it.
    Sending {
        window_ms: u64,
    },
    Working,
    Speaking,
}

/// A message from the relay, read strictly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromRelay {
    State(Doing),
    /// Stop playing now.
    Flush,
    /// The person's words as heard.
    Words {
        turn: String,
        text: String,
    },
    /// The voice's own note: shown labelled, never sent.
    Note(String),
    /// What went to the taf, as a message in its chat.
    Sent {
        message: String,
        text: String,
    },
    Cancelled,
    /// A call held for the person: its card's id.
    Held(String),
    Ended(String),
    /// A message whose type the contract doesn't name: read and left, never shown and
    /// never a hang-up, so a type the relay adds later can't end a call on an app built
    /// before it.
    Other(String),
}

/// The types the contract names. Any other type is `FromRelay::Other`.
const NAMED: [&str; 8] = [
    "state",
    "flush",
    "words",
    "note",
    "sent",
    "cancelled",
    "held",
    "ended",
];

impl FromRelay {
    /// None for what isn't a message (not JSON, or no type) or a named type that isn't as
    /// the contract says: the call ends. A type the contract doesn't name is `Other`.
    pub fn read(text: &str) -> Option<FromRelay> {
        let v: Value = serde_json::from_str(text).ok()?;
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(String::from);
        let kind = s("type")?;
        if !NAMED.contains(&kind.as_str()) {
            return Some(FromRelay::Other(kind));
        }
        Some(match kind.as_str() {
            "state" => FromRelay::State(match s("state")?.as_str() {
                "listening" => Doing::Listening,
                "heard" => Doing::Heard,
                "holding" => Doing::Holding,
                "sending" => Doing::Sending {
                    window_ms: v.get("window_ms").and_then(Value::as_u64)?,
                },
                "working" => Doing::Working,
                "speaking" => Doing::Speaking,
                _ => return None,
            }),
            "flush" => FromRelay::Flush,
            "words" => FromRelay::Words {
                turn: s("turn")?,
                text: s("text")?,
            },
            "note" => FromRelay::Note(s("text")?),
            "sent" => FromRelay::Sent {
                message: s("message")?,
                text: s("text")?,
            },
            "cancelled" => FromRelay::Cancelled,
            "held" => FromRelay::Held(s("card")?),
            "ended" => FromRelay::Ended(s("reason")?),
            _ => return None,
        })
    }
}

/// What the call screen shows, as the relay's messages come.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Call {
    pub doing: Option<Doing>,
    /// The latest words as heard, with no "You:" before them.
    pub words: Option<String>,
    pub note: Option<String>,
    /// Why it ended, once the relay says, or the app ends it.
    pub ended: Option<String>,
    /// What went to the taf, by message id.
    pub sent: Vec<String>,
    pub held: Vec<String>,
    /// Muted from the call bar: the voice hears silence until Unmute, and the status says Muted.
    pub muted: bool,
}

/// What the app does with a message, besides showing it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Then {
    Show,
    /// Stop playing at once, then show.
    StopPlaying,
    /// Close the socket, the microphone and the speaker.
    End,
}

impl Call {
    /// A message's text from the relay. One that isn't a message, or a named type not as the
    /// contract says, ends the call (`error`); a type the contract doesn't name changes nothing.
    pub fn take_text(&mut self, text: &str) -> Then {
        match FromRelay::read(text) {
            Some(m) => self.take(m),
            None => {
                self.ended.get_or_insert_with(|| "error".into());
                Then::End
            }
        }
    }

    pub fn take(&mut self, m: FromRelay) -> Then {
        if self.ended.is_some() {
            return Then::End;
        }
        match m {
            FromRelay::State(d) => self.doing = Some(d),
            FromRelay::Flush => return Then::StopPlaying,
            FromRelay::Words { text, .. } => {
                let t = text.trim();
                if !t.is_empty() {
                    self.words = Some(t.to_string());
                    self.note = None;
                }
            }
            FromRelay::Note(n) => self.note = Some(n).filter(|n| !n.trim().is_empty()),
            FromRelay::Sent { message, .. } => self.sent.push(message),
            FromRelay::Cancelled => {}
            FromRelay::Held(id) => self.held.push(id),
            FromRelay::Ended(why) => {
                self.ended = Some(why);
                return Then::End;
            }
            FromRelay::Other(_) => {}
        }
        Then::Show
    }

    /// The status under the mascot: Connecting… until the relay says, then Listening…,
    /// Thinking… (heard, holding, sending, working) or Speaking….
    pub fn status(&self, w: &WordBook) -> String {
        let key = match self.doing {
            None => "voice.call.connecting",
            Some(_) if self.muted => "voice.call.muted",
            Some(Doing::Listening) => "voice.call.listening",
            Some(Doing::Speaking) => "voice.call.speaking",
            Some(_) => "voice.call.thinking",
        };
        w.line(key).unwrap_or_default()
    }

    /// Why it ended, in the app's words.
    pub fn ended_line(&self, w: &WordBook) -> Option<String> {
        self.ended
            .as_deref()
            .map(|r| crate::voice::ended_line(r, w))
    }

    /// What the app does once the call has ended, besides saying why.
    pub fn after(&self) -> After {
        match self.ended.as_deref() {
            // Consent A was withdrawn or changed: the next tap asks it again.
            Some("consent") => After::AskConsent,
            Some("signed_out") => After::SignOut,
            _ => After::Nothing,
        }
    }
}

/// What goes to the relay in a frame's place while the call is muted: as long, and silent, so the
/// voice hears nothing and the call keeps its pace.
pub fn silence(frame: &[u8]) -> Vec<u8> {
    vec![0; frame.len()]
}

/// The call's time on the call bar, as a phone call shows it: 0:42, 12:05, 1:02:03.
pub fn call_time(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Whether a turn just ended, so the chat under the call bar is read again for it: the call went
/// from the person's side (Listening) to the taf's (heard, thinking, speaking), or back.
pub fn turn_ended(before: Option<Doing>, now: Option<Doing>) -> bool {
    let listening = |d: Doing| matches!(d, Doing::Listening);
    match (before, now) {
        (Some(b), Some(n)) => listening(b) != listening(n),
        _ => false,
    }
}

/// After the call: nothing, consent A again at the next tap, or signed out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum After {
    Nothing,
    AskConsent,
    SignOut,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract() -> Value {
        let path = format!(
            "{}/../../shared/contracts/voice-call-socket.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let file: Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        file["answer"].clone()
    }

    fn en() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    /// Muted, the status says so whatever the voice is doing; connecting still says Connecting…,
    /// and Unmute gives the status back.
    #[test]
    fn muted_says_muted_until_unmute() {
        let w = en();
        let mut call = Call {
            muted: true,
            ..Call::default()
        };
        assert_eq!(call.status(&w), "Connecting…");
        for d in [Doing::Listening, Doing::Working, Doing::Speaking] {
            call.doing = Some(d);
            assert_eq!(call.status(&w), "Muted");
        }
        call.muted = false;
        assert_eq!(call.status(&w), "Speaking…");
        assert_eq!(silence(&[1, 2, 3, 4]), vec![0, 0, 0, 0]);
        assert!(audio_ok(&silence(&[7; 3200])));
        assert_eq!(level(&silence(&[7; 3200])), 0.0);
    }

    #[test]
    fn the_call_bar_counts_minutes_then_hours() {
        assert_eq!(call_time(0), "0:00");
        assert_eq!(call_time(42), "0:42");
        assert_eq!(call_time(725), "12:05");
        assert_eq!(call_time(3723), "1:02:03");
    }

    /// The chat under the call bar is read again each time the call changes sides, never on every
    /// message: Listening to Thinking is the person's turn done, Speaking to Listening the voice's.
    #[test]
    fn a_turn_ends_when_the_call_changes_sides() {
        let (l, h, w, s) = (
            Some(Doing::Listening),
            Some(Doing::Heard),
            Some(Doing::Working),
            Some(Doing::Speaking),
        );
        assert!(turn_ended(l, h));
        assert!(turn_ended(s, l));
        assert!(!turn_ended(h, w));
        assert!(!turn_ended(w, s));
        assert!(!turn_ended(l, l));
        assert!(!turn_ended(None, l));
    }

    /// The failure line is the same as the phones': numbers and a yes or no, nothing else.
    #[test]
    fn a_socket_failure_is_numbers_only() {
        assert_eq!(
            socket_failed_line(503, false, 1240),
            "voice_socket_failed status=503 opened=false after_ms=1240"
        );
        assert_eq!(
            socket_failed_line(0, true, 0),
            "voice_socket_failed status=0 opened=true after_ms=0"
        );
        // A cold relay (about 24 s) fits in the open's window, a dial fits in what's left, and
        // the hello's rule stays the relay's own.
        const { assert!(OPEN_WITHIN_MS >= 30_000 && HANDSHAKE_WITHIN_MS < OPEN_WITHIN_MS) };
        const { assert!(HELLO_WITHIN_MS < HANDSHAKE_WITHIN_MS) };
    }

    #[test]
    fn the_apps_messages_are_the_contracts() {
        let a = contract();
        let start: Value = serde_json::from_slice(
            &std::fs::read(format!(
                "{}/../../shared/contracts/voice-call.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        )
        .unwrap();
        let s = VoiceStart::read(&serde_json::to_vec(&start["answer"]["start"]["answer"]).unwrap())
            .unwrap();
        let hello: Value = serde_json::from_str(&hello(&s)).unwrap();
        assert_eq!(hello["type"], a["from_app"][0]["type"]);
        let keys = |v: &Value| {
            let mut k: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
            k.sort();
            k
        };
        assert_eq!(keys(&hello), keys(&a["from_app"][0]));
        assert_eq!(hello["ticket"], s.ticket.as_str());
        // Each of the app's other messages is the contract's, word for word, wherever it's listed.
        let from_app = a["from_app"].as_array().unwrap();
        for m in [stop(), hangup(), mute(true), mute(false)] {
            let m: Value = serde_json::from_str(&m).unwrap();
            assert!(from_app.contains(&m), "{m} isn't in the contract");
        }
    }

    #[test]
    fn the_contracts_call_plays_through() {
        let w = en();
        let mut call = Call::default();
        assert_eq!(call.status(&w), "Connecting…");
        let mut seen = Vec::new();
        for m in contract()["from_relay"].as_array().unwrap() {
            let then = call.take_text(&m.to_string());
            seen.push((call.status(&w), then));
        }
        assert_eq!(seen[0].0, "Listening…");
        assert_eq!(seen[1].0, "Thinking…");
        assert_eq!(call.words.as_deref(), Some("Book the dentist"));
        assert_eq!(call.sent.len(), 1);
        assert_eq!(seen.last().unwrap().1, Then::End);
        assert_eq!(call.ended_line(&w).as_deref(), Some("The call ended."));
        // Once ended, nothing more is taken.
        assert_eq!(
            call.take_text(r#"{"type":"state","state":"speaking"}"#),
            Then::End
        );
        assert_eq!(call.doing, Some(Doing::Listening));
    }

    /// A type the contract doesn't name is read and left: the call goes on as it was, so a type
    /// the relay adds later can't end a call on an app built before it.
    #[test]
    fn a_type_the_contract_doesnt_name_keeps_the_call() {
        for other in [
            r#"{"type":"minutes","included_seconds_left":120}"#,
            r#"{"type":"nudge","on":true}"#,
            r#"{"type":"low_credit","left_seconds":90,"credits_per_minute":10}"#,
            r#"{"type":"open_url","url":"https://example.test"}"#,
            r#"{"type":"surprise"}"#,
        ] {
            assert!(
                matches!(FromRelay::read(other), Some(FromRelay::Other(_))),
                "{other}"
            );
            let mut call = Call::default();
            call.take_text(r#"{"type":"words","turn":"t1","text":"Book the dentist"}"#);
            call.take_text(r#"{"type":"state","state":"listening"}"#);
            let before = call.clone();
            assert_eq!(call.take_text(other), Then::Show, "{other}");
            assert_eq!(call, before, "{other}");
            assert_eq!(call.take_text(r#"{"type":"flush"}"#), Then::StopPlaying);
        }
    }

    #[test]
    fn what_the_contract_doesnt_name_ends_the_call() {
        for bad in [
            "hello",
            "{}",
            r#"{"type":"state","state":"dancing"}"#,
            r#"{"type":"state","state":"sending"}"#,
            r#"{"type":"words","text":"no turn"}"#,
            r#"{"type":5}"#,
            r#"{"type":"held","id":"c-1"}"#,
        ] {
            let mut call = Call::default();
            assert_eq!(call.take_text(bad), Then::End, "{bad}");
            assert_eq!(call.ended.as_deref(), Some("error"));
        }
        let mut call = Call::default();
        assert_eq!(call.take_text(r#"{"type":"flush"}"#), Then::StopPlaying);
        assert_eq!(
            call.take_text(r#"{"type":"state","state":"sending","window_ms":2500}"#),
            Then::Show
        );
        assert_eq!(call.doing, Some(Doing::Sending { window_ms: 2500 }));
    }

    #[test]
    fn a_note_shows_until_new_words_come() {
        let mut call = Call::default();
        call.take_text(r#"{"type":"note","text":"I'll read it back first."}"#);
        assert_eq!(call.note.as_deref(), Some("I'll read it back first."));
        call.take_text(r#"{"type":"words","turn":"i2","text":"  yes  "}"#);
        assert_eq!(
            (call.words.as_deref(), call.note.as_deref()),
            (Some("yes"), None)
        );
        // Blank words leave the latest ones.
        call.take_text(r#"{"type":"words","turn":"i3","text":" "}"#);
        assert_eq!(call.words.as_deref(), Some("yes"));
    }

    #[test]
    fn audio_is_whole_16_bit_frames_of_at_most_16_kb() {
        assert!(audio_ok(&[0, 0]));
        assert!(audio_ok(&vec![0; MAX_FRAME]));
        assert!(!audio_ok(&[]));
        assert!(!audio_ok(&[0, 0, 0]));
        assert!(!audio_ok(&vec![0; MAX_FRAME + 2]));
        assert_eq!(level(&[0; 480]), 0.0);
        let loud: Vec<u8> = (0..240)
            .flat_map(|i| if i % 2 == 0 { i16::MAX } else { i16::MIN }.to_le_bytes())
            .collect();
        assert_eq!(level(&loud), 1.0);
        let soft: Vec<u8> = (0..240).flat_map(|_| 1638i16.to_le_bytes()).collect();
        assert!((level(&soft) - 0.1).abs() < 0.01);
        assert_eq!(level(&[1, 2, 3]), 0.0);
    }

    #[test]
    fn a_held_call_names_its_card_and_a_cancel_changes_nothing_shown() {
        let mut call = Call::default();
        assert_eq!(
            call.take_text(r#"{"type":"held","card":"c-1"}"#),
            Then::Show
        );
        assert_eq!(call.held, vec!["c-1".to_string()]);
        assert_eq!(call.take_text(r#"{"type":"cancelled"}"#), Then::Show);
        assert_eq!(
            Call::default().take_text(r#"{"type":"held","id":"c-1"}"#),
            Then::End
        );
    }

    #[test]
    fn every_ended_reason_has_words() {
        let w = en();
        for r in [
            "hangup",
            "quiet",
            "time",
            "day",
            "credits",
            "consent",
            "signed_out",
            "error",
        ] {
            let mut call = Call::default();
            call.take(FromRelay::Ended(r.into()));
            assert!(!call.ended_line(&w).unwrap().is_empty(), "{r}");
        }
    }

    #[test]
    fn a_reason_the_contract_doesnt_name_ends_with_the_plain_line() {
        let w = en();
        let mut call = Call::default();
        let then = call.take_text(r#"{"type":"ended","reason":"meteor"}"#);
        assert_eq!(then, Then::End);
        assert_eq!(call.ended.as_deref(), Some("meteor"));
        assert_eq!(call.ended_line(&w), w.line("voice.call.ended").ok());
        assert_eq!(call.after(), After::Nothing);
    }

    #[test]
    fn consent_asks_again_and_signed_out_signs_out() {
        let after = |r: &str| {
            let mut call = Call::default();
            call.take(FromRelay::Ended(r.into()));
            call.after()
        };
        assert_eq!(after("consent"), After::AskConsent);
        assert_eq!(after("signed_out"), After::SignOut);
        for r in ["hangup", "quiet", "time", "day", "credits", "error"] {
            assert_eq!(after(r), After::Nothing, "{r}");
        }
        assert_eq!(Call::default().after(), After::Nothing);
    }

    /// The `mic` message: whole numbers only, each at most 2^31 − 1, nothing but its own keys;
    /// a buffer that isn't whole PCM is a failure, and the loudest sample is kept.
    #[test]
    fn the_mic_counts_are_whole_numbers_only() {
        let mut c = MicCounts::here();
        assert_eq!((c.channels, c.rate, c.processed), (1, 24_000, 0));
        let mut loud = vec![0u8; 8];
        loud[2..4].copy_from_slice(&i16::MIN.to_le_bytes());
        c.heard(&[0, 0]);
        c.heard(&[1, 2, 3]);
        c.heard(&[]);
        c.heard(&loud);
        assert_eq!(
            (c.buffers, c.converted, c.failed, c.bytes, c.peak),
            (4, 2, 2, 10, 32_768)
        );
        assert_eq!(peak(&[0, 0, 0, 0]), 0);
        assert_eq!(peak(&i16::MAX.to_le_bytes()), 32_767);
        c.bytes = u64::MAX;
        c.sent = 7;
        c.played = 3;
        c.play_dropped = u64::MAX;
        let m: Value = serde_json::from_str(&mic(&c)).unwrap();
        assert_eq!(
            (m["played"].as_u64(), m["play_dropped"].as_u64()),
            (Some(3), Some(0x7fff_ffff))
        );
        assert_eq!(m["type"], "mic");
        assert_eq!(m["bytes"], 0x7fff_ffff);
        assert_eq!(m["sent"], 7);
        let keys: Vec<&str> = m.as_object().unwrap().keys().map(String::as_str).collect();
        let mut want = vec![
            "type",
            "buffers",
            "converted",
            "failed",
            "bytes",
            "channels",
            "rate",
            "sent",
            "send_failed",
            "processed",
            "peak",
            "played",
            "play_dropped",
        ];
        let mut got = keys.clone();
        got.sort_unstable();
        want.sort_unstable();
        assert_eq!(got, want);
    }
}
