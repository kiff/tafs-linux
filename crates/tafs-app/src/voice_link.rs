//! A call's socket with the relay (`contracts/voice-call-socket.json`), on threads of its own: TLS
//! to the start's `wss://` address with the system's roots, the hello first, then the microphone's
//! frames out and the voice's frames in, and the relay's messages handed to the call screen as
//! they come. An `ended`, or a message that isn't one (not JSON, no type, or a named type not as
//! the contract says), closes the socket, the microphone and the speaker; a type the contract
//! doesn't name is left, never a hang-up. The ticket and the session go only in the hello.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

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
    Hangup,
}

/// The open call: End call, Mute from the call bar or the call screen, and the output Audio picks.
/// (The socket's `stop`, the tap, waits for the design to draw it.)
pub struct Link {
    asks: mpsc::Sender<Ask>,
    muted: Arc<AtomicBool>,
    speaker: mpsc::Sender<Play>,
    playing_on: Arc<Mutex<Option<String>>>,
}

impl Link {
    pub fn hangup(&self) {
        let _ = self.asks.send(Ask::Hangup);
    }

    /// Muted, each frame the microphone hears goes as silence of the same length, so the voice
    /// hears nothing and the call keeps its pace; Unmute sends what it hears again.
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
    }

    /// Audio's pick: the voice plays on the output named, or on the default with none. The voice
    /// queued carries on there; an output that can't open leaves the call where it was.
    pub fn use_output(&self, sink: Option<String>) {
        let _ = self.speaker.send(Play::Output(sink));
    }

    /// The output the voice plays on: the one picked once it opened, none for the default.
    pub fn output(&self) -> Option<String> {
        self.playing_on.lock().map(|o| o.clone()).unwrap_or(None)
    }
}

enum Play {
    /// A frame of the voice, with the generation it was queued in.
    Frame(u64, Vec<u8>),
    /// Drop what the audio server holds.
    Flush,
    /// Play on this output from now (the default with none).
    Output(Option<String>),
}

/// Where the voice is played: the call's speaker, or a test's record of what was written.
trait Sink {
    /// Plays a frame; false once it fails.
    fn play(&mut self, frame: &[u8]) -> bool;
    /// Drops what's queued for playing now.
    fn stop_playing(&mut self);
    /// Plays on the output named from now, or on the default with none; false, and where it was,
    /// when it can't open there.
    fn use_output(&mut self, _sink: Option<&str>) -> bool {
        false
    }
}

/// Where the call's voice comes from: the microphone, or a test's.
trait Source {
    /// The next frame heard; none once it fails.
    fn record(&mut self) -> Option<Vec<u8>>;
    /// Drops what was heard and not yet read.
    fn forget_heard(&mut self);
}

impl Source for Audio {
    fn record(&mut self) -> Option<Vec<u8>> {
        Audio::record(self)
    }
    fn forget_heard(&mut self) {
        Audio::forget_heard(self)
    }
}

impl Sink for Audio {
    fn play(&mut self, frame: &[u8]) -> bool {
        Audio::play(self, frame)
    }
    fn stop_playing(&mut self) {
        Audio::stop_playing(self)
    }
    fn use_output(&mut self, sink: Option<&str>) -> bool {
        match Audio::speaker_on(sink) {
            Some(there) => {
                // The old stream is freed as it's replaced.
                *self = there;
                true
            }
            None => false,
        }
    }
}

/// The speaker's queue, as the call sees it. A flush, or the call's end (this dropped), drops
/// every frame already queued at once, out of band: the play thread checks the generation
/// before each write, so nothing queued before either is played after it.
struct Speaker {
    queue: mpsc::Sender<Play>,
    generation: Arc<AtomicU64>,
    /// Frames the speaker wrote, and frames it didn't (a write that failed, or its thread over).
    played: Arc<AtomicU64>,
    dropped: Arc<AtomicU64>,
}

impl Speaker {
    fn frame(&self, frame: Vec<u8>) {
        let now = self.generation.load(Ordering::SeqCst);
        if self.queue.send(Play::Frame(now, frame)).is_err() {
            self.dropped.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// `played` and `play_dropped` so far, as `mic` says them.
    fn counts(&self) -> (u64, u64) {
        (
            self.played.load(Ordering::SeqCst),
            self.dropped.load(Ordering::SeqCst),
        )
    }

    /// The relay's `flush`: the person is talking over the voice, so what it had queued goes.
    fn flush(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        let _ = self.queue.send(Play::Flush);
    }
}

impl Drop for Speaker {
    /// The call's end (End call, leaving the chat, or the relay's): no more of the voice plays.
    fn drop(&mut self) {
        self.flush();
    }
}

/// Opens the call: the socket, then the microphone's and the speaker's threads. The call screen
/// stays on connecting until the relay says otherwise, through a redial too.
pub fn open(
    start: VoiceStart,
    mic: Audio,
    speaker: Option<Audio>,
    heard: async_channel::Sender<Heard>,
) -> Link {
    let (asks, asked) = mpsc::channel();
    let muted = Arc::new(AtomicBool::new(false));
    let (to_speaker, speaker_rx) = mpsc::channel();
    let playing_on = Arc::new(Mutex::new(None));
    let (picks, picked, picked_on) = (to_speaker.clone(), playing_on.clone(), playing_on);
    let (muting, muted_told) = (muted.clone(), muted.clone());
    std::thread::spawn(move || {
        let tell = |h: Heard| heard.send_blocking(h).is_ok();
        let dialled = Instant::now();
        let log = |line: String| eprintln!("{line}");
        // End call, or the screen gone, while the socket is still opening.
        let hung_up = || {
            matches!(
                asked.try_recv(),
                Ok(Ask::Hangup) | Err(mpsc::TryRecvError::Disconnected)
            )
        };
        let opened = if start.url.starts_with("wss://") {
            dial(
                dialled,
                |within| connect(&start.url, within),
                &hung_up,
                &log,
            )
        } else {
            Dialled::Failed
        };
        match opened {
            Dialled::Open(ws) => {
                let (frames, heard_frames) = mpsc::sync_channel(8);
                let listening = Arc::new(AtomicBool::new(true));
                record(mic, frames, listening.clone(), muting);
                let playing = speaker.map(|s| play_on(s, to_speaker, speaker_rx, picked));
                let every = Duration::from_millis(voice_socket::MIC_EVERY_MS);
                let why = run_muted(
                    ws,
                    &start,
                    heard_frames,
                    playing,
                    asked,
                    every,
                    &tell,
                    &muted_told,
                );
                listening.store(false, Ordering::Relaxed);
                if why == Some("error") {
                    log(voice_socket::socket_failed_line(
                        0,
                        true,
                        dialled.elapsed().as_millis(),
                    ));
                }
                tell(Heard::Closed(why));
            }
            Dialled::HungUp => {
                drop(mic);
                tell(Heard::Closed(Some("hangup")));
            }
            Dialled::Failed => {
                drop(mic);
                tell(Heard::Closed(Some("error")));
            }
        }
    });
    Link {
        asks,
        muted,
        speaker: picks,
        playing_on: picked_on,
    }
}

type Tls = rustls::StreamOwned<rustls::ClientConnection, TcpStream>;

/// The longest text message read: anything longer isn't one the contract names, and ends the call.
const MAX_TEXT: usize = 64 * 1024;

/// How the socket's opening ended.
enum Dialled<T> {
    Open(T),
    /// End call, or the screen gone, before it opened: no hello goes, so the ticket isn't used.
    HungUp,
    Failed,
}

/// The socket, within the open's 30 s from `dialled`: a relay waking from zero takes about 24 s.
/// A first dial that fails before it opens is dialled once more, 1 s after, and never a third
/// time; each dial has at most the handshake's 25 s, and never more than the open has left. A
/// socket that opened is never redialled here: its hello would have used the ticket. Each
/// failure leaves its line: the status (0 where none came), and the ms since `dialled`.
fn dial<T>(
    dialled: Instant,
    mut connect: impl FnMut(Duration) -> Result<T, u16>,
    hung_up: &dyn Fn() -> bool,
    log: &dyn Fn(String),
) -> Dialled<T> {
    let open_within = Duration::from_millis(voice_socket::OPEN_WITHIN_MS);
    let handshake = Duration::from_millis(voice_socket::HANDSHAKE_WITHIN_MS);
    for redial in [false, true] {
        if redial {
            std::thread::sleep(Duration::from_millis(voice_socket::REDIAL_AFTER_MS));
        }
        if hung_up() {
            return Dialled::HungUp;
        }
        let left = open_within.saturating_sub(dialled.elapsed());
        if left.is_zero() {
            return Dialled::Failed;
        }
        match connect(left.min(handshake)) {
            // Opened as End call came: dropped before the hello.
            Ok(_) if hung_up() => return Dialled::HungUp,
            Ok(ws) => return Dialled::Open(ws),
            Err(status) => log(voice_socket::socket_failed_line(
                status,
                false,
                dialled.elapsed().as_millis(),
            )),
        }
    }
    Dialled::Failed
}

/// TLS with the system's roots, then the WebSocket handshake, within `within`. Where it fails,
/// the relay's HTTP status, or 0 where none came.
fn connect(url: &str, within: Duration) -> Result<WebSocket<Tls>, u16> {
    use tungstenite::client::IntoClientRequest;
    if !url.starts_with("wss://") {
        return Err(0);
    }
    let request = url.into_client_request().map_err(|_| 0u16)?;
    let host = request.uri().host().ok_or(0u16)?.to_string();
    let port = request.uri().port_u16().unwrap_or(443);
    let addr = (host.as_str(), port)
        .to_socket_addrs()
        .map_err(|_| 0u16)?
        .next()
        .ok_or(0u16)?;
    let tcp = TcpStream::connect_timeout(&addr, within).map_err(|_| 0u16)?;
    tcp.set_read_timeout(Some(within)).map_err(|_| 0u16)?;
    tcp.set_write_timeout(Some(within)).map_err(|_| 0u16)?;
    tcp.set_nodelay(true).map_err(|_| 0u16)?;
    let mut roots = rustls::RootCertStore::empty();
    for cert in rustls_native_certs::load_native_certs().map_err(|_| 0u16)? {
        let _ = roots.add(cert);
    }
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .map_err(|_| 0u16)?
    .with_root_certificates(roots)
    .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from(host).map_err(|_| 0u16)?;
    let conn = rustls::ClientConnection::new(Arc::new(config), name).map_err(|_| 0u16)?;
    let tls = rustls::StreamOwned::new(conn, tcp);
    // Nothing the relay sends is longer than a text of 64 KB: a longer message fails the read.
    let limits = tungstenite::protocol::WebSocketConfig::default()
        .max_message_size(Some(MAX_TEXT))
        .max_frame_size(Some(MAX_TEXT));
    let (ws, _) = tungstenite::client::client_with_config(request, tls, Some(limits)).map_err(
        |e| match e {
            tungstenite::HandshakeError::Failure(tungstenite::Error::Http(r)) => {
                r.status().as_u16()
            }
            _ => 0,
        },
    )?;
    // From here the socket is read in short turns, between the microphone's frames.
    ws.get_ref()
        .sock
        .set_read_timeout(Some(Duration::from_millis(20)))
        .map_err(|_| 0u16)?;
    Ok(ws)
}

/// The microphone, 100 ms at a time, until the call ends or it fails.
fn record(
    mut mic: impl Source + Send + 'static,
    frames: mpsc::SyncSender<Vec<u8>>,
    listening: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
) {
    std::thread::spawn(move || {
        // The microphone was opened before the call was asked for: what it heard until the socket
        // opened isn't the call's, so what goes out starts here.
        mic.forget_heard();
        while listening.load(Ordering::Relaxed) {
            match mic.record() {
                Some(f) => {
                    let f = if muted.load(Ordering::Relaxed) {
                        voice_socket::silence(&f)
                    } else {
                        f
                    };
                    if frames.send(f).is_err() {
                        break;
                    }
                }
                None => break,
            }
        }
    });
}

/// The speaker: the voice's frames as they come; a flush, or the call's end, drops what's
/// queued.
#[cfg(test)]
fn play(speaker: impl Sink + Send + 'static) -> Speaker {
    let (queue, rx) = mpsc::channel();
    play_on(speaker, queue, rx, Arc::new(Mutex::new(None)))
}

/// `play`, on a queue Audio's pick also reaches: a pick reopens the speaker on that output and
/// `playing_on` says it once it's open. A write that fails tries the default once (the output
/// picked unplugged) before the speaker is given up.
fn play_on(
    mut speaker: impl Sink + Send + 'static,
    queue: mpsc::Sender<Play>,
    rx: mpsc::Receiver<Play>,
    playing_on: Arc<Mutex<Option<String>>>,
) -> Speaker {
    let generation = Arc::new(AtomicU64::new(0));
    let (played, dropped) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
    let now = generation.clone();
    let (wrote, lost) = (played.clone(), dropped.clone());
    std::thread::spawn(move || {
        while let Ok(p) = rx.recv() {
            match p {
                Play::Frame(queued, f) => {
                    if queued != now.load(Ordering::SeqCst) {
                        continue;
                    }
                    let played = speaker.play(&f)
                        || (speaker.use_output(None) && {
                            if let Ok(mut on) = playing_on.lock() {
                                *on = None;
                            }
                            speaker.play(&f)
                        });
                    if !played {
                        // The speaker is gone: this frame and every one already queued are dropped.
                        lost.fetch_add(1, Ordering::SeqCst);
                        while let Ok(p) = rx.try_recv() {
                            if matches!(p, Play::Frame(..)) {
                                lost.fetch_add(1, Ordering::SeqCst);
                            }
                        }
                        break;
                    }
                    wrote.fetch_add(1, Ordering::SeqCst);
                }
                Play::Flush => speaker.stop_playing(),
                Play::Output(sink) => {
                    if speaker.use_output(sink.as_deref()) {
                        if let Ok(mut on) = playing_on.lock() {
                            *on = sink;
                        }
                    }
                }
            }
        }
    });
    Speaker {
        queue,
        generation,
        played,
        dropped,
    }
}

/// The call on an open socket: the hello first, then frames and messages both ways, and every
/// `mic_every` the microphone's and the socket's counts (`mic`), whole numbers only. Returns why
/// it closed where the relay didn't say. The app calls `run_muted`; the tests call this for a
/// call that is never muted.
#[cfg(test)]
fn run<S: Read + Write>(
    ws: WebSocket<S>,
    start: &VoiceStart,
    mic: mpsc::Receiver<Vec<u8>>,
    speaker: Option<Speaker>,
    asked: mpsc::Receiver<Ask>,
    mic_every: Duration,
    tell: &dyn Fn(Heard) -> bool,
) -> Option<&'static str> {
    let never = AtomicBool::new(false);
    run_muted(ws, start, mic, speaker, asked, mic_every, tell, &never)
}

/// The call, and Mute: each time `muted` changes, the relay is told (`{type: mute, on}`), so a muted
/// call isn't ended for being quiet; the frames themselves go as silence from the recorder.
#[allow(clippy::too_many_arguments)]
fn run_muted<S: Read + Write>(
    mut ws: WebSocket<S>,
    start: &VoiceStart,
    mic: mpsc::Receiver<Vec<u8>>,
    speaker: Option<Speaker>,
    asked: mpsc::Receiver<Ask>,
    mic_every: Duration,
    tell: &dyn Fn(Heard) -> bool,
    muted: &AtomicBool,
) -> Option<&'static str> {
    if ws.send(Message::text(voice_socket::hello(start))).is_err() {
        return Some("error");
    }
    let mut counts = voice_socket::MicCounts::here();
    // The voice's frames with no speaker to take them.
    let mut unspoken = 0u64;
    let mut counted = Instant::now();
    // What the relay was last told of Mute: nothing until the person mutes.
    let mut told_muted = false;
    // End call, or the screen gone: the hangup, then the close.
    let hung_up = || {
        matches!(
            asked.try_recv(),
            Ok(Ask::Hangup) | Err(mpsc::TryRecvError::Disconnected)
        )
    };
    let hang_up = |ws: &mut WebSocket<S>| {
        let _ = ws.send(Message::text(voice_socket::hangup()));
        let _ = ws.close(None);
        let _ = ws.flush();
        Some("hangup")
    };
    // Mute or Unmute since the last look: the relay is told once, before the next frame. One
    // that doesn't go is no reason to end the call; the socket's next read says whether it's open.
    let tell_mute = |ws: &mut WebSocket<S>, told: &mut bool| {
        let now = muted.load(Ordering::Relaxed);
        if now != *told {
            let _ = ws.send(Message::text(voice_socket::mute(now)));
            *told = now;
        }
    };
    loop {
        if hung_up() {
            return hang_up(&mut ws);
        }
        tell_mute(&mut ws, &mut told_muted);
        // What the microphone heard. Once End call has asked, none of it goes, not even a frame
        // already queued.
        while let Ok(frame) = mic.try_recv() {
            if hung_up() {
                return hang_up(&mut ws);
            }
            tell_mute(&mut ws, &mut told_muted);
            counts.heard(&frame);
            if voice_socket::audio_ok(&frame) {
                let level = voice_socket::level(&frame);
                // A send that fails ends the call here, so `send_failed` stays 0 in any count
                // that reaches the relay; it's sent for the message's shape, as the phones do.
                if ws.send(Message::binary(frame)).is_err() {
                    return Some("error");
                }
                counts.sent += 1;
                tell(Heard::Level(level));
            }
        }
        // The counts so far, every `mic_every`. One that doesn't go is no reason to end the call:
        // the socket's next read says whether it's still open.
        if counted.elapsed() >= mic_every {
            let (played, dropped) = speaker.as_ref().map_or((0, 0), Speaker::counts);
            counts.played = played;
            counts.play_dropped = dropped + unspoken;
            let _ = ws.send(Message::text(voice_socket::mic(&counts)));
            counted = Instant::now();
        }
        match ws.read() {
            Ok(Message::Text(t)) if t.len() > MAX_TEXT => {
                let _ = ws.close(None);
                let _ = ws.flush();
                return Some("error");
            }
            Ok(Message::Text(t)) => {
                let text = t.as_str().to_string();
                let read = FromRelay::read(&text);
                // A type the contract doesn't name is left here: not handed on, and not the end
                // of the call.
                if matches!(read, Some(FromRelay::Other(_))) {
                    continue;
                }
                if read == Some(FromRelay::Flush) {
                    if let Some(s) = &speaker {
                        s.flush();
                    }
                }
                if !tell(Heard::Text(text)) {
                    return None;
                }
                match read {
                    // The relay said why; a message that isn't one ends it here.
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
                    match &speaker {
                        Some(s) => s.frame(frame.to_vec()),
                        None => unspoken += 1,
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
    use std::sync::Mutex;

    /// What a test speaker was given, in order.
    #[derive(Debug, Clone, PartialEq)]
    enum Wrote {
        Frame(Vec<u8>),
        Flush,
    }

    /// A speaker that records what it's given. With a hold, its first write tells `entered` and
    /// waits for `go`, so a test can queue frames behind a frame being played. `done` says the
    /// play thread has ended.
    struct Recorder {
        log: Arc<Mutex<Vec<Wrote>>>,
        hold: Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>,
        done: mpsc::Sender<()>,
    }

    impl Sink for Recorder {
        fn play(&mut self, frame: &[u8]) -> bool {
            if let Some((entered, go)) = self.hold.take() {
                let _ = entered.send(());
                let _ = go.recv();
            }
            self.log.lock().unwrap().push(Wrote::Frame(frame.to_vec()));
            true
        }
        fn stop_playing(&mut self) {
            self.log.lock().unwrap().push(Wrote::Flush);
        }
    }

    impl Drop for Recorder {
        fn drop(&mut self) {
            let _ = self.done.send(());
        }
    }

    struct Held {
        log: Arc<Mutex<Vec<Wrote>>>,
        entered: mpsc::Receiver<()>,
        go: mpsc::Sender<()>,
        done: mpsc::Receiver<()>,
    }

    fn held_speaker() -> (Speaker, Held) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let (entered_tx, entered) = mpsc::channel();
        let (go, go_rx) = mpsc::channel();
        let (done_tx, done) = mpsc::channel();
        let speaker = play(Recorder {
            log: log.clone(),
            hold: Some((entered_tx, go_rx)),
            done: done_tx,
        });
        (
            speaker,
            Held {
                log,
                entered,
                go,
                done,
            },
        )
    }

    const WITHIN: Duration = Duration::from_secs(5);
    /// A `mic` interval no test call reaches: its messages are only the ones it asserts.
    const NEVER: Duration = Duration::from_secs(3600);

    /// The relay's `flush` while the voice has frames queued: the frame being played finishes,
    /// none of the queued ones plays, and the voice after the flush does.
    #[test]
    fn a_flush_drops_the_voice_already_queued() {
        let (speaker, held) = held_speaker();
        speaker.frame(vec![1; 4]);
        held.entered.recv_timeout(WITHIN).unwrap();
        speaker.frame(vec![2; 4]);
        speaker.frame(vec![3; 4]);
        speaker.flush();
        speaker.frame(vec![4; 4]);
        held.go.send(()).unwrap();
        let after = std::time::Instant::now() + WITHIN;
        while !held.log.lock().unwrap().contains(&Wrote::Frame(vec![4; 4])) {
            assert!(
                std::time::Instant::now() < after,
                "the voice after the flush never played"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(speaker);
        held.done.recv_timeout(WITHIN).unwrap();
        let log = held.log.lock().unwrap().clone();
        assert_eq!(
            log,
            [
                Wrote::Frame(vec![1; 4]),
                Wrote::Flush,
                Wrote::Frame(vec![4; 4]),
                Wrote::Flush
            ]
        );
    }

    /// End call, or leaving the chat, while the voice has frames queued: none of them plays.
    #[test]
    fn the_calls_end_drops_the_voice_already_queued() {
        let (speaker, held) = held_speaker();
        speaker.frame(vec![1; 4]);
        held.entered.recv_timeout(WITHIN).unwrap();
        speaker.frame(vec![2; 4]);
        speaker.frame(vec![3; 4]);
        drop(speaker);
        held.go.send(()).unwrap();
        held.done.recv_timeout(WITHIN).unwrap();
        let log = held.log.lock().unwrap().clone();
        assert_eq!(log, [Wrote::Frame(vec![1; 4]), Wrote::Flush]);
    }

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
        let tcp =
            TcpStream::connect(url.trim_start_matches("ws://").split('/').next().unwrap()).unwrap();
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
    ) -> (Option<&'static str>, Vec<Heard>, Vec<Wrote>) {
        let (mic_tx, mic_rx) = mpsc::sync_channel(16);
        for f in mic_frames {
            mic_tx.send(f).unwrap();
        }
        let log = Arc::new(Mutex::new(Vec::new()));
        let (done_tx, done) = mpsc::channel();
        let speaker = play(Recorder {
            log: log.clone(),
            hold: None,
            done: done_tx,
        });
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
        let why = run(
            client(url),
            &start(),
            mic_rx,
            Some(speaker),
            ask_rx,
            NEVER,
            &|h| {
                heard.borrow_mut().push(h);
                true
            },
        );
        drop(mic_tx);
        // The call's end dropped the speaker; its thread ends once it has read the rest.
        done.recv_timeout(WITHIN).unwrap();
        let played = log.lock().unwrap().clone();
        (why, heard.into_inner(), played)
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
        // The broken voice frame never played; the whole one may have, before the relay's flush
        // dropped it, and the flush reached the speaker.
        assert!(played
            .iter()
            .all(|w| matches!(w, Wrote::Flush) || *w == Wrote::Frame(vec![0, 16, 0, 16])));
        assert!(played.contains(&Wrote::Flush));
    }

    #[test]
    fn a_named_message_not_as_the_contract_says_ends_the_call() {
        let (url, relay) = relay(|ws| {
            ws.send(Message::text(r#"{"type":"held","id":"c-1"}"#))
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
            vec![Heard::Text(r#"{"type":"held","id":"c-1"}"#.into())]
        );
    }

    /// A type the contract doesn't name is left: not handed on, and the call goes on until the
    /// relay ends it.
    #[test]
    fn a_type_the_contract_doesnt_name_keeps_the_call() {
        let (url, relay) = relay(|ws| {
            for m in [
                r#"{"type":"state","state":"listening"}"#,
                r#"{"type":"minutes","included_seconds_left":120}"#,
                r#"{"type":"open_url","url":"https://example.test"}"#,
                r#"{"type":"state","state":"speaking"}"#,
                r#"{"type":"ended","reason":"hangup"}"#,
            ] {
                ws.send(Message::text(m)).unwrap();
            }
        });
        let (why, heard, _) = call(&url, vec![], None);
        relay.join().unwrap();
        assert_eq!(why, None);
        assert_eq!(
            heard,
            vec![
                Heard::Text(r#"{"type":"state","state":"listening"}"#.into()),
                Heard::Text(r#"{"type":"state","state":"speaking"}"#.into()),
                Heard::Text(r#"{"type":"ended","reason":"hangup"}"#.into()),
            ]
        );
    }

    /// While the call is open, the microphone's and the socket's counts go to the relay as `mic`,
    /// whole numbers only: the last one says every buffer heard, the ones that converted and their
    /// bytes, the loudest sample, the audio sent, and this computer's capture (mono, 24 kHz, no
    /// voice processing). Nothing else is in it.
    #[test]
    fn the_counts_go_to_the_relay_as_mic_while_the_call_is_open() {
        let (url, relay) = relay(|ws| {
            std::thread::sleep(Duration::from_millis(300));
            ws.send(Message::text(r#"{"type":"ended","reason":"hangup"}"#))
                .unwrap();
        });
        let (mic_tx, mic_rx) = mpsc::sync_channel(16);
        let mut loud = vec![0u8; 4800];
        loud[10..12].copy_from_slice(&(-12_345i16).to_le_bytes());
        loud[20..22].copy_from_slice(&(9_000i16).to_le_bytes());
        // A quieter frame after the loud one: the peak is the loudest so far, not the last.
        let mut quiet = vec![0u8; 4800];
        quiet[10..12].copy_from_slice(&(100i16).to_le_bytes());
        for f in [vec![0u8; 4800], vec![1u8; 3], loud, quiet] {
            mic_tx.send(f).unwrap();
        }
        let (_ask_tx, ask_rx) = mpsc::channel();
        let why = run(
            client(&url),
            &start(),
            mic_rx,
            None,
            ask_rx,
            Duration::ZERO,
            &|_| true,
        );
        drop(mic_tx);
        let sent = relay.join().unwrap();
        assert_eq!(why, None);
        let mics: Vec<serde_json::Value> = sent
            .iter()
            .filter_map(|m| m.to_text().ok())
            .filter_map(|t| serde_json::from_str::<serde_json::Value>(t).ok())
            .filter(|v| v["type"] == "mic")
            .collect();
        let last = mics.last().expect("a mic message");
        assert_eq!(
            *last,
            serde_json::json!({
                "type": "mic", "buffers": 4, "converted": 3, "failed": 1, "bytes": 14400,
                "channels": 1, "rate": 24000, "sent": 3, "send_failed": 0, "processed": 0,
                "peak": 12345, "played": 0, "play_dropped": 0,
            })
        );
        // No audio, no words: only the message's own keys, each a whole number.
        for m in &mics {
            for (k, v) in m.as_object().unwrap() {
                assert!(k == "type" || v.is_u64(), "{k}: {v}");
            }
        }
    }

    /// A speaker that writes its first `takes` frames and then fails, as a closed audio server.
    struct Takes {
        takes: usize,
    }

    impl Sink for Takes {
        fn play(&mut self, _: &[u8]) -> bool {
            if self.takes == 0 {
                return false;
            }
            self.takes -= 1;
            true
        }
        fn stop_playing(&mut self) {}
    }

    /// A speaker that is gone at its first frame, found only once the frames after it are queued.
    struct GoneSlowly;

    impl Sink for GoneSlowly {
        fn play(&mut self, _: &[u8]) -> bool {
            std::thread::sleep(Duration::from_millis(150));
            false
        }
        fn stop_playing(&mut self) {}
    }

    /// The last `mic` a relay was sent, of a call where it sent `frames` of the voice.
    fn last_mic(speaker: Option<Speaker>, frames: Vec<Vec<u8>>) -> serde_json::Value {
        let (url, relay) = relay(move |ws| {
            for f in frames {
                ws.send(Message::binary(f)).unwrap();
            }
            std::thread::sleep(Duration::from_millis(400));
            ws.send(Message::text(r#"{"type":"ended","reason":"hangup"}"#))
                .unwrap();
        });
        let (_mic_tx, mic_rx) = mpsc::sync_channel(1);
        let (_ask_tx, ask_rx) = mpsc::channel();
        let why = run(
            client(&url),
            &start(),
            mic_rx,
            speaker,
            ask_rx,
            Duration::ZERO,
            &|_| true,
        );
        assert_eq!(why, None);
        relay
            .join()
            .unwrap()
            .iter()
            .filter_map(|m| m.to_text().ok())
            .filter_map(|t| serde_json::from_str::<serde_json::Value>(t).ok())
            .filter(|v| v["type"] == "mic")
            .last()
            .expect("a mic message")
    }

    /// The taf's voice in the counts: frames the speaker wrote are `played`; frames it couldn't
    /// write, and every one queued behind them, are `play_dropped`; with no speaker, every frame
    /// is dropped. A frame that isn't audio is neither.
    #[test]
    fn the_voice_the_speaker_wrote_and_dropped_goes_in_mic() {
        let frames = vec![vec![0u8; 480], vec![0u8; 480], vec![0u8; 480], vec![1u8; 3]];
        let m = last_mic(Some(play(Takes { takes: 2 })), frames.clone());
        assert_eq!(
            (m["played"].as_u64(), m["play_dropped"].as_u64()),
            (Some(2), Some(1))
        );
        let m = last_mic(Some(play(Takes { takes: 9 })), frames.clone());
        assert_eq!(
            (m["played"].as_u64(), m["play_dropped"].as_u64()),
            (Some(3), Some(0))
        );
        let m = last_mic(Some(play(GoneSlowly)), frames.clone());
        assert_eq!(
            (m["played"].as_u64(), m["play_dropped"].as_u64()),
            (Some(0), Some(3))
        );
        let m = last_mic(None, frames);
        assert_eq!(
            (m["played"].as_u64(), m["play_dropped"].as_u64()),
            (Some(0), Some(3))
        );
    }

    /// The relay's interval: none goes before it, on a call shorter than it.
    #[test]
    fn no_mic_goes_before_its_interval() {
        let (url, relay) = relay(|ws| {
            std::thread::sleep(Duration::from_millis(200));
            ws.send(Message::text(r#"{"type":"ended","reason":"hangup"}"#))
                .unwrap();
        });
        let (_mic_tx, mic_rx) = mpsc::sync_channel::<Vec<u8>>(1);
        let (_ask_tx, ask_rx) = mpsc::channel();
        let every = Duration::from_millis(voice_socket::MIC_EVERY_MS);
        assert_eq!(every, Duration::from_secs(5));
        run(client(&url), &start(), mic_rx, None, ask_rx, every, &|_| {
            true
        });
        let sent = relay.join().unwrap();
        assert!(!sent
            .iter()
            .any(|m| m.to_text().is_ok_and(|t| t.contains(r#""mic""#))));
    }

    /// Mute and Unmute go to the relay once each, before the frames heard after them; a call
    /// never muted sends no mute message at all.
    #[test]
    fn mute_and_unmute_are_told_to_the_relay_once_each() {
        let (url, relay_end) = relay(|_| {});
        let (mic_tx, mic_rx) = mpsc::sync_channel(16);
        mic_tx.send(vec![0u8; 4800]).unwrap();
        let (ask_tx, ask_rx) = mpsc::channel();
        let muted = AtomicBool::new(true);
        let levels = std::cell::Cell::new(0);
        let why = run_muted(
            client(&url),
            &start(),
            mic_rx,
            None,
            ask_rx,
            NEVER,
            &|h| {
                if matches!(h, Heard::Level(_)) {
                    levels.set(levels.get() + 1);
                    if levels.get() == 1 {
                        // Unmuted after the first frame, then a second frame.
                        muted.store(false, Ordering::Relaxed);
                        let _ = mic_tx.send(vec![1u8; 4800]);
                    } else {
                        let _ = ask_tx.send(Ask::Hangup);
                    }
                }
                true
            },
            &muted,
        );
        let sent = relay_end.join().unwrap();
        assert_eq!(why, Some("hangup"));
        let kinds: Vec<String> = sent
            .iter()
            .filter(|m| m.is_text() || m.is_binary())
            .map(|m| match m.to_text() {
                Ok(t) if !m.is_binary() => serde_json::from_str::<serde_json::Value>(t)
                    .map(|v| match v["type"].as_str() {
                        Some("mute") => format!("mute {}", v["on"]),
                        Some(k) => k.to_string(),
                        None => "?".into(),
                    })
                    .unwrap_or_default(),
                _ => "frame".into(),
            })
            .collect();
        assert_eq!(
            kinds,
            [
                "hello",
                "mute true",
                "frame",
                "mute false",
                "frame",
                "hangup"
            ]
        );
        // Never muted: no mute message.
        let (url, quiet_end) = relay(|ws| {
            ws.send(Message::text(r#"{"type":"state","state":"listening"}"#))
                .unwrap();
        });
        call(&url, vec![], Some(Duration::from_millis(200)));
        let sent = quiet_end.join().unwrap();
        assert!(!sent
            .iter()
            .any(|m| m.to_text().is_ok_and(|t| t.contains(r#""mute""#))));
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

    /// End call asked while the microphone's frames wait: the frame already sent stays sent, and
    /// none after it goes; the hangup follows.
    #[test]
    fn no_audio_goes_out_once_end_call_has_asked() {
        let (url, relay) = relay(|_| {});
        let (mic_tx, mic_rx) = mpsc::sync_channel(16);
        for _ in 0..5 {
            mic_tx.send(vec![1u8; 4800]).unwrap();
        }
        let (ask_tx, ask_rx) = mpsc::channel();
        // The first frame's level is told after it was sent: End call is asked right then.
        let why = run(client(&url), &start(), mic_rx, None, ask_rx, NEVER, &|h| {
            if matches!(h, Heard::Level(_)) {
                let _ = ask_tx.send(Ask::Hangup);
            }
            true
        });
        drop(mic_tx);
        let sent = relay.join().unwrap();
        assert_eq!(why, Some("hangup"));
        let frames = sent.iter().filter(|m| m.is_binary()).count();
        let kinds: Vec<&str> = sent
            .iter()
            .map(|m| if m.is_binary() { "audio" } else { "text" })
            .collect();
        assert_eq!(frames, 1, "{kinds:?}");
        let hangup = sent
            .iter()
            .position(|m| m.to_text().ok() == Some(r#"{"type":"hangup"}"#))
            .expect("the hangup");
        assert!(sent[hangup..].iter().all(|m| !m.is_binary()));
    }

    /// A text longer than 64 KB isn't one the contract names: it ends the call, and isn't handed
    /// on.
    #[test]
    fn a_text_over_64_kb_ends_the_call_and_isnt_handed_on() {
        let (url, relay) = relay(|ws| {
            ws.send(Message::text(r#"{"type":"state","state":"listening"}"#))
                .unwrap();
            let head = r#"{"type":"state","state":"listening","pad":""#;
            let tail = r#""}"#;
            let pad = "a".repeat(MAX_TEXT + 1 - head.len() - tail.len());
            ws.send(Message::text(format!("{head}{pad}{tail}")))
                .unwrap();
        });
        let (why, heard, _) = call(&url, vec![], None);
        relay.join().unwrap();
        assert_eq!(why, Some("error"));
        let texts: Vec<&String> = heard
            .iter()
            .filter_map(|h| match h {
                Heard::Text(t) => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(texts, [r#"{"type":"state","state":"listening"}"#]);
    }

    /// A listener on a local port that really accepts: an address that isn't `wss://` is
    /// refused before anything is dialled, so it never sees a connection.
    #[test]
    fn only_wss_is_ever_opened() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        for scheme in ["ws", "https", "http"] {
            assert!(connect(
                &format!("{scheme}://{addr}/v1/call"),
                Duration::from_secs(1)
            )
            .is_err());
        }
        std::thread::sleep(Duration::from_millis(200));
        match listener.accept() {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            other => panic!("an address that isn't wss:// was dialled: {other:?}"),
        }
    }

    /// Dials a fake relay: each dial's window and when it came, and the log's lines.
    fn dials(
        dialled: Instant,
        answers: Vec<Result<&'static str, u16>>,
        hang_up_at: Option<usize>,
    ) -> (
        Dialled<&'static str>,
        Vec<(Duration, Duration)>,
        Vec<String>,
    ) {
        let answers = std::cell::RefCell::new(std::collections::VecDeque::from(answers));
        let tried = std::cell::RefCell::new(Vec::new());
        let lines = std::cell::RefCell::new(Vec::new());
        let asked = std::cell::Cell::new(0usize);
        let got = dial(
            dialled,
            |within| {
                tried.borrow_mut().push((within, dialled.elapsed()));
                answers
                    .borrow_mut()
                    .pop_front()
                    .expect("dialled more than it was answered")
            },
            &|| {
                asked.set(asked.get() + 1);
                hang_up_at.is_some_and(|n| asked.get() >= n)
            },
            &|line| lines.borrow_mut().push(line),
        );
        (got, tried.into_inner(), lines.into_inner())
    }

    /// A relay waking from zero refuses the first socket: the second, 1 s later, opens, and the
    /// failure's line is numbers only.
    #[test]
    fn a_socket_that_fails_before_it_opens_is_dialled_once_more() {
        let (got, tried, lines) = dials(Instant::now(), vec![Err(503), Ok("socket")], None);
        assert!(matches!(got, Dialled::Open("socket")));
        assert_eq!(tried.len(), 2);
        let handshake = Duration::from_millis(voice_socket::HANDSHAKE_WITHIN_MS);
        assert_eq!(tried[0].0, handshake);
        assert!(tried[1].1 >= Duration::from_millis(voice_socket::REDIAL_AFTER_MS));
        assert!(tried[1].0 <= handshake);
        assert_eq!(lines.len(), 1);
        let line = &lines[0];
        assert!(
            line.starts_with("voice_socket_failed status=503 opened=false after_ms="),
            "{line}"
        );
        let ms: u64 = line.rsplit('=').next().unwrap().parse().unwrap();
        assert!(ms < 1_000, "{line}");
    }

    /// Two failures end it: never a third dial, and each leaves its line.
    #[test]
    fn only_one_redial() {
        let (got, tried, lines) = dials(Instant::now(), vec![Err(0), Err(502)], None);
        assert!(matches!(got, Dialled::Failed));
        assert_eq!(tried.len(), 2);
        assert_eq!(lines.len(), 2);
        assert!(lines[1].starts_with("voice_socket_failed status=502 opened=false after_ms="));
    }

    /// Both dials together have the open's 30 s: the second gets only what's left, and none
    /// once it's gone.
    #[test]
    fn both_dials_share_the_opens_window() {
        let open = Duration::from_millis(voice_socket::OPEN_WITHIN_MS);
        let dialled = Instant::now()
            .checked_sub(open - Duration::from_millis(1_500))
            .unwrap();
        let (got, tried, _) = dials(dialled, vec![Err(0), Ok("socket")], None);
        assert!(matches!(got, Dialled::Open("socket")));
        assert!(tried[0].0 <= Duration::from_millis(1_500));
        assert!(tried[1].0 <= Duration::from_millis(500));
        let gone = Instant::now().checked_sub(open).unwrap();
        let (got, tried, lines) = dials(gone, vec![], None);
        assert!(matches!(got, Dialled::Failed));
        assert!(tried.is_empty() && lines.is_empty());
    }

    /// End call while the first dial fails: no second dial. End call as a socket opens: it's
    /// dropped before the hello, so the ticket isn't used.
    #[test]
    fn end_call_while_opening_stops_the_dials() {
        let (got, tried, _) = dials(Instant::now(), vec![Err(0)], Some(2));
        assert!(matches!(got, Dialled::HungUp));
        assert_eq!(tried.len(), 1);
        let (got, tried, _) = dials(Instant::now(), vec![Ok("socket")], Some(2));
        assert!(matches!(got, Dialled::HungUp));
        assert_eq!(tried.len(), 1);
    }

    /// A microphone that had heard frames before the call began, and hears new ones after, then
    /// fails.
    struct Mic {
        before: std::collections::VecDeque<Vec<u8>>,
        after: std::collections::VecDeque<Vec<u8>>,
    }

    impl Source for Mic {
        fn record(&mut self) -> Option<Vec<u8>> {
            match self.before.pop_front() {
                Some(f) => Some(f),
                None => self.after.pop_front(),
            }
        }
        fn forget_heard(&mut self) {
            self.before.clear();
        }
    }

    /// What the microphone heard before the socket opened never reaches the relay; what it hears
    /// after does.
    #[test]
    fn what_the_microphone_heard_before_the_call_stays_out() {
        let (url, relay) = relay(|_| {});
        let mic = Mic {
            before: vec![vec![9u8; 4800], vec![9u8; 4800]].into(),
            after: vec![vec![1u8; 4800], vec![2u8; 4800]].into(),
        };
        let (frames, heard_frames) = mpsc::sync_channel(8);
        let listening = Arc::new(AtomicBool::new(true));
        let (ask_tx, ask_rx) = mpsc::channel();
        let ask = Mutex::new(Some(ask_tx));
        record(
            mic,
            frames,
            listening.clone(),
            Arc::new(AtomicBool::new(false)),
        );
        let levels = std::cell::Cell::new(0);
        // End call once both frames heard during the call have gone.
        let why = run(
            client(&url),
            &start(),
            heard_frames,
            None,
            ask_rx,
            NEVER,
            &|h| {
                if matches!(h, Heard::Level(_)) {
                    levels.set(levels.get() + 1);
                    if levels.get() == 2 {
                        if let Some(a) = ask.lock().unwrap().take() {
                            let _ = a.send(Ask::Hangup);
                        }
                    }
                }
                true
            },
        );
        listening.store(false, Ordering::Relaxed);
        let sent = relay.join().unwrap();
        assert_eq!(why, Some("hangup"));
        assert_eq!(levels.get(), 2);
        let audio: Vec<u8> = sent
            .iter()
            .filter(|m| m.is_binary())
            .map(|m| m.clone().into_data()[0])
            .collect();
        assert_eq!(
            audio,
            [1, 2],
            "the frames that reached the relay, by their first byte"
        );
    }

    /// Muted from the call bar, every frame the microphone hears goes as silence of the same
    /// length; unmuted, what it hears goes as heard.
    #[test]
    fn muted_the_relay_gets_silence_of_the_same_length() {
        for muted in [true, false] {
            let mic = Mic {
                before: Default::default(),
                after: vec![vec![1u8; 4800], vec![2u8; 3200]].into(),
            };
            let (frames, heard_frames) = mpsc::sync_channel(8);
            let listening = Arc::new(AtomicBool::new(true));
            record(mic, frames, listening, Arc::new(AtomicBool::new(muted)));
            let got: Vec<Vec<u8>> = heard_frames.iter().collect();
            let expected = if muted {
                vec![vec![0u8; 4800], vec![0u8; 3200]]
            } else {
                vec![vec![1u8; 4800], vec![2u8; 3200]]
            };
            assert_eq!(got, expected, "muted: {muted}");
        }
    }

    /// The relay's `flush` while the call stays open: through the socket, the frames it had
    /// queued before it never play, a `Flush` is written right then, and the voice after it plays.
    #[test]
    fn the_relays_flush_drops_the_queued_voice_while_the_call_goes_on() {
        let (speaker, held) = held_speaker();
        let Held {
            log,
            entered,
            go,
            done,
        } = held;
        let ended = relay_messages()
            .into_iter()
            .find(|m| m.contains(r#""ended""#))
            .expect("the contract's ended");
        let (url, relay) = relay(move |ws| {
            ws.send(Message::binary(vec![1u8; 4])).unwrap();
            // The first frame is being played: what follows queues behind it.
            entered.recv_timeout(WITHIN).unwrap();
            ws.send(Message::binary(vec![2u8; 4])).unwrap();
            ws.send(Message::binary(vec![3u8; 4])).unwrap();
            ws.send(Message::text(r#"{"type":"flush"}"#)).unwrap();
            ws.send(Message::binary(vec![4u8; 4])).unwrap();
            std::thread::sleep(Duration::from_millis(500));
            ws.send(Message::text(ended)).unwrap();
        });
        let (_mic_tx, mic_rx) = mpsc::sync_channel::<Vec<u8>>(1);
        let (_ask_tx, ask_rx) = mpsc::channel();
        let before_end = Mutex::new(None);
        let why = run(
            client(&url),
            &start(),
            mic_rx,
            Some(speaker),
            ask_rx,
            NEVER,
            &|h| {
                match &h {
                    // The flush has been handed on: the frame being played may finish now.
                    Heard::Text(t) if t == r#"{"type":"flush"}"# => {
                        let _ = go.send(());
                    }
                    // The call is about to end: what the speaker was given until now.
                    Heard::Text(t) if t.contains(r#""ended""#) => {
                        *before_end.lock().unwrap() = Some(log.lock().unwrap().clone());
                    }
                    _ => {}
                }
                true
            },
        );
        relay.join().unwrap();
        assert_eq!(why, None);
        done.recv_timeout(WITHIN).unwrap();
        assert_eq!(
            before_end.into_inner().unwrap().expect("the relay's ended"),
            [
                Wrote::Frame(vec![1; 4]),
                Wrote::Flush,
                Wrote::Frame(vec![4; 4])
            ]
        );
        assert_eq!(
            log.lock().unwrap().clone(),
            [
                Wrote::Frame(vec![1; 4]),
                Wrote::Flush,
                Wrote::Frame(vec![4; 4]),
                Wrote::Flush
            ]
        );
    }
}

/// Audio's pick on the speaker's own queue.
#[cfg(test)]
mod output_tests {
    use super::*;

    /// A speaker on one output at a time: it opens only where `there` lists, writes fail on the
    /// one named `gone`, and `log` says each frame with the output it played on.
    struct Outputs {
        on: Option<String>,
        there: Vec<Option<String>>,
        gone: Arc<Mutex<Option<String>>>,
        log: mpsc::Sender<(Option<String>, Vec<u8>)>,
    }

    impl Sink for Outputs {
        fn play(&mut self, frame: &[u8]) -> bool {
            if self.on.is_some() && *self.gone.lock().unwrap() == self.on {
                return false;
            }
            self.log.send((self.on.clone(), frame.to_vec())).is_ok()
        }
        fn stop_playing(&mut self) {}
        fn use_output(&mut self, sink: Option<&str>) -> bool {
            let sink = sink.map(str::to_string);
            if !self.there.contains(&sink) {
                return false;
            }
            self.on = sink;
            true
        }
    }

    /// The speaker, Audio's queue to it, the output it says it plays on, the output to make
    /// go away, and what it played.
    type Opened = (
        Speaker,
        mpsc::Sender<Play>,
        Arc<Mutex<Option<String>>>,
        Arc<Mutex<Option<String>>>,
        mpsc::Receiver<(Option<String>, Vec<u8>)>,
    );

    fn speaker(there: &[Option<&str>]) -> Opened {
        let (log, heard) = mpsc::channel();
        let gone = Arc::new(Mutex::new(None));
        let sink = Outputs {
            on: None,
            there: there.iter().map(|s| s.map(str::to_string)).collect(),
            gone: gone.clone(),
            log,
        };
        let (queue, rx) = mpsc::channel();
        let playing_on = Arc::new(Mutex::new(None));
        let picks = queue.clone();
        let s = play_on(sink, queue, rx, playing_on.clone());
        (s, picks, playing_on, gone, heard)
    }

    fn next(heard: &mpsc::Receiver<(Option<String>, Vec<u8>)>) -> (Option<String>, Vec<u8>) {
        heard.recv_timeout(Duration::from_secs(2)).expect("a frame")
    }

    /// A pick plays what comes next there and says it once it's open; one that can't open
    /// leaves the voice where it was.
    #[test]
    fn a_pick_plays_there_and_one_that_cant_open_stays() {
        let (s, picks, playing_on, _gone, heard) = speaker(&[None, Some("headset")]);
        s.frame(vec![1]);
        assert_eq!(next(&heard), (None, vec![1]));
        picks.send(Play::Output(Some("headset".into()))).unwrap();
        s.frame(vec![2]);
        assert_eq!(next(&heard), (Some("headset".into()), vec![2]));
        assert_eq!(playing_on.lock().unwrap().as_deref(), Some("headset"));
        picks.send(Play::Output(Some("not there".into()))).unwrap();
        s.frame(vec![3]);
        assert_eq!(next(&heard), (Some("headset".into()), vec![3]));
        assert_eq!(playing_on.lock().unwrap().as_deref(), Some("headset"));
        picks.send(Play::Output(None)).unwrap();
        s.frame(vec![4]);
        assert_eq!(next(&heard), (None, vec![4]));
        assert_eq!(*playing_on.lock().unwrap(), None);
    }

    /// The output picked going away mid-call: the frame it couldn't play plays on the default,
    /// and the voice carries on there.
    #[test]
    fn the_output_picked_gone_the_voice_goes_back_to_the_default() {
        let (s, picks, playing_on, gone, heard) = speaker(&[None, Some("headset")]);
        picks.send(Play::Output(Some("headset".into()))).unwrap();
        s.frame(vec![1]);
        assert_eq!(next(&heard), (Some("headset".into()), vec![1]));
        *gone.lock().unwrap() = Some("headset".into());
        s.frame(vec![2]);
        s.frame(vec![3]);
        assert_eq!(next(&heard), (None, vec![2]));
        assert_eq!(next(&heard), (None, vec![3]));
        assert_eq!(*playing_on.lock().unwrap(), None);
        // Each frame counted played, none dropped (the count follows the write).
        let counted = Instant::now();
        while s.counts() != (3, 0) && counted.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(s.counts(), (3, 0));
    }

    /// A speaker that can't open anywhere else is given up as before: nothing more plays.
    #[test]
    fn a_speaker_with_nowhere_to_go_is_given_up() {
        let (s, picks, _playing_on, gone, heard) = speaker(&[Some("headset")]);
        picks.send(Play::Output(Some("headset".into()))).unwrap();
        s.frame(vec![1]);
        assert_eq!(next(&heard), (Some("headset".into()), vec![1]));
        *gone.lock().unwrap() = Some("headset".into());
        s.frame(vec![2]);
        assert!(heard.recv_timeout(Duration::from_millis(300)).is_err());
    }
}
