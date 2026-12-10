//! A delivered picture decoded at the size it's shown (`tafs_core::picture_size`), off the main
//! loop: its width and height are read from its header first, through GTK's own picture loaders,
//! so every format they read still draws. One claiming more than `MAX_PIXELS`, or with no size, is
//! never decoded: the loader is told a size of 0, which stops it there. A large one is decoded at
//! twice its shown size, never larger than itself, so it never takes its full size in memory.

use gtk::prelude::*;
use gtk::{gdk, gdk_pixbuf, glib};
use std::cell::Cell;
use std::rc::Rc;
use tafs_core::picture_size;

/// A picture's decoded pixels, ready to draw: made off the main loop, drawn on it.
pub struct Pixels {
    width: i32,
    height: i32,
    stride: usize,
    alpha: bool,
    bytes: glib::Bytes,
}

/// Why a picture has no pixels.
#[derive(Debug, PartialEq, Eq)]
enum Unread {
    /// Its header claims more than `MAX_PIXELS`, or no size: never decoded.
    Refused,
    /// It doesn't decode.
    Undecoded,
}

/// Decodes `bytes` for a box of `box_w` by `box_h`: `None` when it claims more than
/// `MAX_PIXELS` or no size, or when it doesn't decode.
pub fn decode(bytes: &[u8], box_w: f64, box_h: f64) -> Option<Pixels> {
    read(bytes, box_w, box_h).ok()
}

fn read(bytes: &[u8], box_w: f64, box_h: f64) -> Result<Pixels, Unread> {
    let loader = gdk_pixbuf::PixbufLoader::new();
    let refused = Rc::new(Cell::new(false));
    {
        let refused = refused.clone();
        loader.connect_size_prepared(move |l, w, h| {
            let (w, h) = (u32::try_from(w).unwrap_or(0), u32::try_from(h).unwrap_or(0));
            if !picture_size::fits(w, h) {
                refused.set(true);
                l.set_size(0, 0);
            } else if let Some((dw, dh)) = picture_size::decode_size(w, h, box_w, box_h) {
                l.set_size(dw as i32, dh as i32);
            }
        });
    }
    let wrote = loader.write(bytes);
    let closed = loader.close();
    if refused.get() {
        return Err(Unread::Refused);
    }
    if wrote.is_err() || closed.is_err() {
        return Err(Unread::Undecoded);
    }
    let pixbuf = loader.pixbuf().ok_or(Unread::Undecoded)?;
    if pixbuf.bits_per_sample() != 8
        || pixbuf.n_channels() != if pixbuf.has_alpha() { 4 } else { 3 }
    {
        return Err(Unread::Undecoded);
    }
    Ok(Pixels {
        width: pixbuf.width(),
        height: pixbuf.height(),
        stride: usize::try_from(pixbuf.rowstride()).map_err(|_| Unread::Undecoded)?,
        alpha: pixbuf.has_alpha(),
        bytes: pixbuf.read_pixel_bytes(),
    })
}

impl Pixels {
    /// The picture to draw.
    pub fn texture(&self) -> gdk::Texture {
        let format = if self.alpha {
            gdk::MemoryFormat::R8g8b8a8
        } else {
            gdk::MemoryFormat::R8g8b8
        };
        gdk::MemoryTexture::new(self.width, self.height, format, &self.bytes, self.stride).upcast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tafs_core::picture_size::{PREVIEW_BOX, THUMB_SIDE};

    fn encoded(width: i32, height: i32, kind: &str) -> Vec<u8> {
        let p =
            gdk_pixbuf::Pixbuf::new(gdk_pixbuf::Colorspace::Rgb, false, 8, width, height).unwrap();
        p.fill(0x3366_99ff);
        p.save_to_bufferv(kind, &[]).unwrap()
    }

    /// A PNG whose header claims `width` by `height` and holds almost nothing: a few bytes can
    /// claim any size.
    fn claiming(width: u32, height: u32) -> Vec<u8> {
        fn crc(data: &[u8]) -> u32 {
            let mut c = !0u32;
            for &b in data {
                c ^= u32::from(b);
                for _ in 0..8 {
                    c = if c & 1 != 0 {
                        0xEDB8_8320 ^ (c >> 1)
                    } else {
                        c >> 1
                    };
                }
            }
            !c
        }
        fn chunk(out: &mut Vec<u8>, kind: &[u8], data: &[u8]) {
            out.extend((data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend(data);
            out.extend(&body);
            out.extend(crc(&body).to_be_bytes());
        }
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = width.to_be_bytes().to_vec();
        ihdr.extend(height.to_be_bytes());
        ihdr.extend([8, 2, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        // A zlib stream of a few empty stored blocks: the rows never come.
        chunk(
            &mut out,
            b"IDAT",
            &[0x78, 0x01, 0x00, 0x00, 0x00, 0xff, 0xff],
        );
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn a_large_picture_is_decoded_at_twice_its_shown_size() {
        for kind in ["png", "jpeg"] {
            let px = decode(&encoded(4000, 3000, kind), PREVIEW_BOX.0, PREVIEW_BOX.1).unwrap();
            assert_eq!((px.width, px.height), (587, 440), "{kind}");
            assert!(px.stride >= 587 * 3 && px.bytes.len() >= px.stride * 439 + 587 * 3);
            let px = decode(&encoded(1000, 1000, kind), THUMB_SIDE, THUMB_SIDE).unwrap();
            assert_eq!((px.width, px.height), (128, 128), "{kind}");
        }
    }

    #[test]
    fn a_small_picture_is_decoded_as_it_is_never_larger() {
        for kind in ["png", "jpeg", "bmp"] {
            let px = decode(&encoded(200, 100, kind), PREVIEW_BOX.0, PREVIEW_BOX.1).unwrap();
            assert_eq!((px.width, px.height), (200, 100), "{kind}");
            let px = decode(&encoded(60, 40, kind), THUMB_SIDE, THUMB_SIDE).unwrap();
            assert_eq!((px.width, px.height), (60, 40), "{kind}");
        }
    }

    #[test]
    fn a_picture_claiming_more_than_its_cap_is_never_decoded() {
        let started = std::time::Instant::now();
        for (w, h) in [(8193, 8192), (60000, 60000), (10_000, 900_000)] {
            let r = read(&claiming(w, h), PREVIEW_BOX.0, PREVIEW_BOX.1);
            assert_eq!(r.err(), Some(Unread::Refused), "{w}×{h}");
            assert!(decode(&claiming(w, h), PREVIEW_BOX.0, PREVIEW_BOX.1).is_none());
        }
        // Stopped at the header, not after allocating the rows it claims.
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        // The same few bytes claiming a size under the cap get past the header, and fail only
        // because the rows never come.
        assert_eq!(
            read(&claiming(8192, 8192), PREVIEW_BOX.0, PREVIEW_BOX.1).err(),
            Some(Unread::Undecoded)
        );
        assert_eq!(
            read(&claiming(64, 64), THUMB_SIDE, THUMB_SIDE).err(),
            Some(Unread::Undecoded)
        );
        assert_eq!(
            read(b"not a picture", THUMB_SIDE, THUMB_SIDE).err(),
            Some(Unread::Undecoded)
        );
    }
}
