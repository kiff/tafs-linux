//! A call's microphone and speaker: the audio server's simple API (`libpulse-simple`, which
//! PipeWire serves too), loaded when a call opens, so the app needs no audio library to start.
//! 16-bit PCM, 24 kHz, mono both ways, as the relay speaks it. Nothing is kept: frames go to the
//! socket or the speaker and are dropped.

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
        Self::open(PA_STREAM_RECORD, c"Talking to a taf")
    }

    pub fn speaker() -> Option<Audio> {
        Self::open(PA_STREAM_PLAYBACK, c"Your taf")
    }

    fn open(dir: c_int, stream: &std::ffi::CStr) -> Option<Audio> {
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
                std::ptr::null(),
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

impl Drop for Audio {
    fn drop(&mut self) {
        // SAFETY: `s` came from `pa_simple_new` and is freed once, here.
        unsafe { (self.free)(self.s) }
    }
}
