//! A call's socket with the relay (`contracts/voice-call-socket.json`), on threads of its own: TLS
//! to the start's `wss://` address with the system's roots, the hello first, then the microphone's
//! frames out and the voice's frames in, and the relay's messages handed to the call screen as
//! they come. An `ended`, or a message the contract doesn't name, closes the socket, the
//! microphone and the speaker. The ticket and the session go only in the hello.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use tafs_core::voice::VoiceStart;
use tafs_core::voice_socket::{self, FromRelay};
use tungstenite::{Message, WebSocket};

use crate::voice_audio::Audio;

/// What the call screen hears.
#[derive(Debug, Clone, PartialEq)]
pub enum Heard {
    /// A message of the relay's, as sent.
    Text(String),
    /// How loud the voice or the person is, 0 to 1.
    Level(f64),
    /// The socket closed. `why`, where the relay didn't say: `error`.
    Closed(Option<&'static str>),
}

enum Ask {
    Stop,
    Hangup,
}

/// The open call: Stop (the tap) and End call.
pub struct Link {
    asks: mpsc::Sender<Ask>,
}

impl Link {
    pub fn stop(&self) {
        let _ = self.asks.send(Ask::Stop);
    }

    pub fn hangup(&self) {
        let _ = self.asks.send(Ask::Hangup);
    }
}

enum Play {
    Frame(Vec<u8>),
    Flush,
}

/// Opens the call: the socket, then the microphone's and the speaker's threads.
pub fn open(
    start: VoiceStart,
    mic: Audio,
    speaker: Option<Audio>,
    heard: async_channel::Sender<Heard>,
) -> Link {
    let (asks, asked) = mpsc::channel();
    std::thread::spawn(move || {
        let tell = |h: Heard| heard.send_blocking(h).is_ok();
        match connect(&start.url) {
            Ok(ws) => {
                let (frames, heard_frames) = mpsc::sync_channel(8);
                let listening = Arc::new(AtomicBool::new(true));
                record(mic, frames, listening.clone());
                let playing = speaker.map(play);
                let why = run(ws, &start, heard_frames, playing, asked, &tell);
                listening.store(false, Ordering::Relaxed);
                tell(Heard::Closed(why));
            }
            Err(()) => {
                drop(mic);
                tell(Heard::Closed(Some("error")));
            }
        }
    });
    Link { asks }
}

type Tls = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

/// TLS with the system's roots, then the WebSocket handshake, within the hello's 5 s.
fn connect(url: &str) -> Result<WebSocket<Tls>, ()> {
    use tungstenite::client::IntoClientRequest;
    if !url.starts_with("wss://") {
        return Err(());
    }
    let request = url.into_client_request().map_err(|_| ())?;
    let host = request.uri().host().ok_or(())?.to_string();
    let port = request.uri().port_u16().unwrap_or(443);
    let within = Duration::from_millis(voice_socket::HELLO_WITHIN_MS);
    let addr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| ())?
        .next()
        .ok_or(())?;
    let tcp = TcpStream::connect_timeout(&addr, within).map_err(|_| ())?;
    tcp.set_read_timeout(Some(within)).map_err(|_| ())?;
    tcp.set_write_timeout(Some(within)).map_err(|_| ())?;
    tcp.set_nodelay(true).map_err(|_| ())?;
    let mut roots = rustls::RootCertStore::empty();
    for cert in rustls_native_certs::load_native_certs().map_err(|_| ())? {
        let _ = roots.add(cert);
    }
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| ())?
    .with_root_certificates(roots)
    .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(host).map_err(|_| ())?;
    let conn = rustls::ClientConnection::new(Arc::new(config), name).map_err(|_| ())?;
    let tls = rustls::StreamOwned::new(conn, tcp);
    let (ws, _) = tungstenite::client(request, tls).map_err(|_| ())?;
    // From here the socket is read in short turns, between the microphone's frames.
    ws.get_ref()
        .sock
        .set_read_timeout(Some(Duration::from_millis(20)))
        .map_err(|_| ())?;
    Ok(ws)
}

/// The microphone, 100 ms at a time, until the call ends or it fails.
fn record(mut mic: Audio, frames: mpsc::SyncSender<Vec<u8>>, listening: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        while listening.load(Ordering::Relaxed) {
            match mic.record() {
                Some(f) => {
                    if frames.send(f).is_err() {
                        break;
                    }
                }
                None => break,
            }
        }
    });
}

/// The speaker: the voice's frames as they come; a flush drops what's queued.
fn play(mut speaker: Audio) -> mpsc::Sender<Play> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        while let Ok(p) = rx.recv() {
            match p {
                Play::Frame(f) => {
                    if !speaker.play(&f) {
                        break;
                    }
                }
                Play::Flush => speaker.stop_playing(),
            }
        }
    });
    tx
}

/// The call on an open socket: the hello first, then frames and messages both ways. Returns why
/// it closed where the relay didn't say.
fn run<S: Read + Write>(
    mut ws: WebSocket<S>,
    start: &VoiceStart,
    mic: mpsc::Receiver<Vec<u8>>,
    speaker: Option<mpsc::Sender<Play>>,
    asked: mpsc::Receiver<Ask>,
    tell: &dyn Fn(Heard) -> bool,
) -> Option<&'static str> {
    if ws.send(Message::text(voice_socket::hello(start))).is_err() {
        return Some("error");
    }
    loop {
        // End call, or the tap.
        loop {
            match asked.try_recv() {
                Ok(Ask::Stop) => {
                    if ws.send(Message::text(voice_socket::stop())).is_err() {
                        return Some("error");
                    }
                }
                Ok(Ask::Hangup) | Err(mpsc::TryRecvError::Disconnected) => {
                    let _ = ws.send(Message::text(voice_socket::hangup()));
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return Some("hangup");
                }
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        // What the microphone heard.
        while let Ok(frame) = mic.try_recv() {
            if voice_socket::audio_ok(&frame) {
                let level = voice_socket::level(&frame);
                if ws.send(Message::binary(frame)).is_err() {
                    return Some("error");
                }
                tell(Heard::Level(level));
            }
        }
        match ws.read() {
            Ok(Message::Text(t)) => {
                let text = t.as_str().to_string();
                let read = FromRelay::read(&text);
                if read == Some(FromRelay::Flush) {
                    if let Some(s) = &speaker {
                        let _ = s.send(Play::Flush);
                    }
                }
                if !tell(Heard::Text(text)) {
                    return None;
                }
                match read {
                    // The relay said why; a message the contract doesn't name ends it here.
                    Some(FromRelay::Ended(_)) => {
                        let _ = ws.close(None);
                        let _ = ws.flush();
                        return None;
                    }
                    None => {
                        let _ = ws.close(None);
                        let _ = ws.flush();
                        return Some("error");
                    }
                    Some(_) => {}
                }
            }
            Ok(Message::Binary(frame)) => {
                // Anything that isn't whole 16-bit PCM of at most 16 KB is dropped.
                if voice_socket::audio_ok(&frame) {
                    tell(Heard::Level(voice_socket::level(&frame)));
                    if let Some(s) = &speaker {
                        let _ = s.send(Play::Frame(frame.to_vec()));
                    }
                }
            }
            Ok(Message::Close(_)) => return Some("error"),
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) => {}
            Err(_) => return Some("error"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    fn start() -> VoiceStart {
        let path = format!(
            "{}/../../shared/contracts/voice-call.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        VoiceStart::read(&serde_json::to_vec(&v["answer"]["start"]["answer"]).unwrap()).unwrap()
    }

    fn relay_messages() -> Vec<String> {
        let path = format!(
            "{}/../../shared/contracts/voice-call-socket.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        v["answer"]["from_relay"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.to_string())
            .collect()
    }

    /// A relay on a local socket (no TLS): what it was sent, in order, as it ends.
    fn relay(
        script: impl FnOnce(&mut WebSocket<TcpStream>) + Send + 'static,
    ) -> (String, std::thread::JoinHandle<Vec<Message>>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let h = std::thread::spawn(move || {
            let (tcp, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(tcp).unwrap();
            let mut got = vec![ws.read().unwrap()];
            script(&mut ws);
            ws.get_ref()
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            while let Ok(m) = ws.read() {
                got.push(m);
            }
            got
        });
        (format!("ws://{addr}/v1/call"), h)
    }

    fn client(url: &str) -> WebSocket<TcpStream> {
        let tcp = TcpStream::connect(url.trim_start_matches("ws://").split('/').next().unwrap()).unwrap();
        let (ws, _) = tungstenite::client(url, tcp).unwrap();
        ws.get_ref()
            .set_read_timeout(Some(Duration::from_millis(20)))
            .unwrap();
        ws
    }

    fn call(
        url: &str,
        mic_frames: Vec<Vec<u8>>,
        hang_up_after: Option<Duration>,
    ) -> (Option<&'static str>, Vec<Heard>, Vec<Play>) {
        let (mic_tx, mic_rx) = mpsc::sync_channel(16);
        for f in mic_frames {
            mic_tx.send(f).unwrap();
        }
        let (play_tx, play_rx) = mpsc::channel();
        let (ask_tx, ask_rx) = mpsc::channel();
        if let Some(after) = hang_up_after {
            std::thread::spawn(move || {
                std::thread::sleep(after);
                let _ = ask_tx.send(Ask::Hangup);
            });
        } else {
            std::mem::forget(ask_tx);
        }
        let heard = std::cell::RefCell::new(Vec::new());
        let why = run(client(url), &start(), mic_rx, Some(play_tx), ask_rx, &|h| {
            heard.borrow_mut().push(h);
            true
        });
        drop(mic_tx);
        (why, heard.into_inner(), play_rx.try_iter().collect())
    }

    #[test]
    fn the_hello_goes_first_then_the_contracts_call_plays_and_ends_it() {
        let (url, relay) = relay(|ws| {
            ws.send(Message::binary(vec![0u8, 16, 0, 16])).unwrap();
            ws.send(Message::binary(vec![1u8, 2, 3])).unwrap();
            ws.send(Message::text(r#"{"type":"flush"}"#)).unwrap();
            for m in relay_messages() {
                ws.send(Message::text(m)).unwrap();
            }
        });
        let (why, heard, played) = call(&url, vec![vec![0u8; 4800], vec![1u8; 3]], None);
        let sent = relay.join().unwrap();
        // The hello, first, with the start's ticket and session.
        let hello: serde_json::Value = serde_json::from_str(sent[0].to_text().unwrap()).unwrap();
        assert_eq!(hello["type"], "hello");
        assert_eq!(hello["ticket"], start().ticket.as_str());
        assert_eq!(hello["voice_session"], start().voice_session.as_str());
        // The microphone's whole frame went; the broken one didn't.
        let binary: Vec<_> = sent.iter().filter(|m| m.is_binary()).collect();
        assert_eq!(binary.len(), 1);
        assert_eq!(binary[0].len(), 4800);
        // The relay said why it ended, so the link adds nothing.
        assert_eq!(why, None);
        let texts: Vec<_> = heard
            .iter()
            .filter_map(|h| match h {
                Heard::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        let mut expected = vec![r#"{"type":"flush"}"#.to_string()];
        expected.extend(relay_messages());
        assert_eq!(texts, expected);
        // The whole voice frame played, the broken one didn't, and the flush came after it.
        assert!(matches!(played.as_slice(), [Play::Frame(f), Play::Flush] if f.len() == 4));
    }

    #[test]
    fn a_message_the_contract_doesnt_name_ends_the_call() {
        let (url, relay) = relay(|ws| {
            ws.send(Message::text(r#"{"type":"open_url","url":"https://example.test"}"#))
                .unwrap();
            ws.send(Message::text(r#"{"type":"state","state":"listening"}"#))
                .unwrap();
        });
        let (why, heard, _) = call(&url, vec![], None);
        relay.join().unwrap();
        assert_eq!(why, Some("error"));
        // Nothing after it is taken.
        assert_eq!(
            heard,
            vec![Heard::Text(
                r#"{"type":"open_url","url":"https://example.test"}"#.into()
            )]
        );
    }

    #[test]
    fn end_call_sends_the_hangup_and_closes() {
        let (url, relay) = relay(|ws| {
            ws.send(Message::text(r#"{"type":"state","state":"listening"}"#))
                .unwrap();
        });
        let (why, _, _) = call(&url, vec![], Some(Duration::from_millis(200)));
        let sent = relay.join().unwrap();
        assert_eq!(why, Some("hangup"));
        assert!(sent
            .iter()
            .any(|m| m.to_text().ok() == Some(r#"{"type":"hangup"}"#)));
    }

    #[test]
    fn only_wss_is_ever_opened() {
        assert!(connect("ws://127.0.0.1:9/v1/call").is_err());
        assert!(connect("https://127.0.0.1:9/v1/call").is_err());
    }
}
