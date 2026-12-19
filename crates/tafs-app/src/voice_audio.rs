//! A call's microphone and speaker: the audio server's simple API (`libpulse-simple`, which
//! PipeWire serves too), loaded when a call opens, so the app needs no audio library to start.
//! 16-bit PCM, 24 kHz, mono both ways, as the relay speaks it. Nothing is kept: frames go to the
//! socket or the speaker and are dropped. The speaker opens on the audio server's default output,
//! or on the one picked on the call screen's Audio (`speaker_on`); the outputs and the default are
//! read with `pactl` (`outputs`).

use std::ffi::{c_char, c_int, c_void};

use tafs_core::voice_socket::SAMPLE_RATE;

const PA_STREAM_PLAYBACK: c_int = 1;
const PA_STREAM_RECORD: c_int = 2;
const PA_SAMPLE_S16LE: c_int = 3;

#[repr(C)]
struct SampleSpec {
    format: c_int,
    rate: u32,
    channels: u8,
}

#[repr(C)]
struct BufferAttr {
    maxlength: u32,
    tlength: u32,
    prebuf: u32,
    minreq: u32,
    fragsize: u32,
}

type Simple = *mut c_void;

/// 100 ms of audio: the frames the microphone sends.
pub const FRAME_BYTES: usize = (SAMPLE_RATE as usize / 10) * 2;

/// One direction of the call's audio.
pub struct Audio {
    _lib: libloading::Library,
    s: Simple,
    read: unsafe extern "C" fn(Simple, *mut c_void, usize, *mut c_int) -> c_int,
    write: unsafe extern "C" fn(Simple, *const c_void, usize, *mut c_int) -> c_int,
    flush: unsafe extern "C" fn(Simple, *mut c_int) -> c_int,
    free: unsafe extern "C" fn(Simple),
}

// SAFETY: a pa_simple is used by one thread at a time: each `Audio` moves to the thread that
// reads or writes it, and is dropped there.
unsafe impl Send for Audio {}

impl Audio {
    /// The microphone, or none where the audio server has no input (or there's no server).
    pub fn microphone() -> Option<Audio> {
        Self::open(PA_STREAM_RECORD, None, c"Talking to a taf")
    }

    /// The speaker on the audio server's default output.
    pub fn speaker() -> Option<Audio> {
        Self::speaker_on(None)
    }

    /// The speaker on the output named (a sink's name, as `pactl` lists it), or on the default
    /// with none; none where it can't open there.
    pub fn speaker_on(sink: Option<&str>) -> Option<Audio> {
        let sink = match sink {
            Some(s) => Some(std::ffi::CString::new(s).ok()?),
            None => None,
        };
        Self::open(PA_STREAM_PLAYBACK, sink.as_deref(), c"Your taf")
    }

    fn open(dir: c_int, dev: Option<&std::ffi::CStr>, stream: &std::ffi::CStr) -> Option<Audio> {
        // SAFETY: the library is the audio server's simple client, and each symbol is taken with
        // the signature its header (`pulse/simple.h`) declares.
        unsafe {
            let lib = libloading::Library::new("libpulse-simple.so.0").ok()?;
            #[allow(clippy::type_complexity)]
            let new: unsafe extern "C" fn(
                *const c_char,
                *const c_char,
                c_int,
                *const c_char,
                *const c_char,
                *const SampleSpec,
                *const c_void,
                *const BufferAttr,
                *mut c_int,
            ) -> Simple = *lib.get(b"pa_simple_new\0").ok()?;
            let read = *lib.get(b"pa_simple_read\0").ok()?;
            let write = *lib.get(b"pa_simple_write\0").ok()?;
            let flush = *lib.get(b"pa_simple_flush\0").ok()?;
            let free = *lib.get(b"pa_simple_free\0").ok()?;
            let spec = SampleSpec {
                format: PA_SAMPLE_S16LE,
                rate: SAMPLE_RATE,
                channels: 1,
            };
            // Small buffers: what's said reaches the relay, and the voice plays, without a lag.
            let attr = BufferAttr {
                maxlength: u32::MAX,
                tlength: (FRAME_BYTES * 2) as u32,
                prebuf: u32::MAX,
                minreq: u32::MAX,
                fragsize: FRAME_BYTES as u32,
            };
            let mut error = 0;
            let s = new(
                std::ptr::null(),
                c"tafs".as_ptr(),
                dir,
                dev.map_or(std::ptr::null(), |d| d.as_ptr()),
                stream.as_ptr(),
                &spec,
                std::ptr::null(),
                &attr,
                &mut error,
            );
            if s.is_null() {
                return None;
            }
            Some(Audio {
                _lib: lib,
                s,
                read,
                write,
                flush,
                free,
            })
        }
    }

    /// The next 100 ms from the microphone; none once it fails.
    pub fn record(&mut self) -> Option<Vec<u8>> {
        let mut frame = vec![0u8; FRAME_BYTES];
        let mut error = 0;
        // SAFETY: `frame` is FRAME_BYTES long, and `s` is this stream's, open until dropped.
        let r = unsafe { (self.read)(self.s, frame.as_mut_ptr().cast(), frame.len(), &mut error) };
        (r == 0).then_some(frame)
    }

    /// Plays a frame of the voice; false once it fails.
    pub fn play(&mut self, frame: &[u8]) -> bool {
        let mut error = 0;
        // SAFETY: as `record`, for a frame the relay sent, checked whole 16-bit PCM.
        unsafe { (self.write)(self.s, frame.as_ptr().cast(), frame.len(), &mut error) == 0 }
    }

    /// Drops what the microphone heard and hasn't been read yet: the call's audio starts after it.
    pub fn forget_heard(&mut self) {
        let mut error = 0;
        // SAFETY: as `record`; flushing a record stream drops its buffered audio.
        unsafe { (self.flush)(self.s, &mut error) };
    }

    /// Stops playing now (the relay's `flush`): what was queued is dropped.
    pub fn stop_playing(&mut self) {
        let mut error = 0;
        // SAFETY: as `record`.
        unsafe { (self.flush)(self.s, &mut error) };
    }
}

/// This computer's outputs and the default one, as the audio server says them, in the C locale so
/// the keys read are the same in every language. None where `pactl` isn't there, fails, takes
/// longer than `READ_WAIT` or lists no output: that's no read, and nothing changes on it (a
/// headset picked stays picked).
pub fn outputs() -> Option<(Vec<tafs_core::call_outputs::AudioOutput>, Option<String>)> {
    use tafs_core::call_outputs::{read, LIST_SINKS, READ_WAIT, SERVER_INFO};
    let listed = said(&LIST_SINKS, READ_WAIT);
    let info = listed.as_ref().and_then(|_| said(&SERVER_INFO, READ_WAIT));
    read(listed.as_deref(), info.as_deref())
}

/// What a command printed, none where it couldn't start, failed or ran past `wait` (then it's
/// stopped, which ends the read of its output too).
fn said(args: &[&str], wait: std::time::Duration) -> Option<String> {
    use std::io::Read;
    let mut child = std::process::Command::new(args[0])
        .args(&args[1..])
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    // Read as it prints, so a long answer never fills the pipe and blocks it.
    let reading = std::thread::spawn(move || {
        let mut text = Vec::new();
        stdout.read_to_end(&mut text).ok().map(|_| text)
    });
    let until = std::time::Instant::now() + wait;
    let done = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.success(),
            Ok(None) if std::time::Instant::now() < until => {
                std::thread::sleep(std::time::Duration::from_millis(20))
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let text = reading.join().ok().flatten()?;
    done.then(|| String::from_utf8_lossy(&text).into_owned())
}

impl Drop for Audio {
    fn drop(&mut self) {
        // SAFETY: `s` came from `pa_simple_new` and is freed once, here.
        unsafe { (self.free)(self.s) }
    }
}

#[cfg(test)]
mod tests {
    use super::said;
    use std::time::{Duration, Instant};

    /// A run that hangs is stopped at the wait and counts as no read, so a headset picked stays.
    #[test]
    fn a_read_that_hangs_is_stopped_and_is_no_read() {
        let start = Instant::now();
        assert_eq!(said(&["sleep", "5"], Duration::from_millis(200)), None);
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "{:?}",
            start.elapsed()
        );
    }

    /// A failed run, or one that can't start, is no read; one that ends well is what it printed.
    #[test]
    fn a_failed_read_is_no_read() {
        let wait = Duration::from_secs(5);
        assert_eq!(said(&["false"], wait), None);
        assert_eq!(said(&["tafs-no-such-command"], wait), None);
        assert_eq!(
            said(&["printf", "Sink #1"], wait).as_deref(),
            Some("Sink #1")
        );
    }

    /// A long answer is read as it's printed, so it never fills the pipe and blocks the run.
    #[test]
    fn a_long_answer_is_read_whole() {
        let long = said(
            &["head", "-c", "300000", "/dev/zero"],
            Duration::from_secs(5),
        );
        assert_eq!(long.map(|t| t.len()), Some(300000));
    }
}
