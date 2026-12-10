//! A delivered picture decoded at the size it's shown (`tafs_core::picture_size`), off the main
//! loop. Only a PNG, JPEG, GIF or WebP is read, each by its first bytes and through its own GTK
//! loader, never one the system picks from the rest it has installed (SVG, TIFF, ICO…): a
//! thumbnail can come from a shop. Its width and height are read from its header first. One
//! claiming more than `MAX_PIXELS`, or with no size, is never decoded: the loader is told a size
//! of 0, which stops it there, and no more of it is fed. A large one is decoded at twice its shown
//! size, never larger than itself, so it never takes its full size in memory.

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

/// The picture loader for `bytes`, by their first bytes: PNG, JPEG, GIF or WebP, or none.
fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// How much of a picture is fed to its loader at a time: a refused one is fed no more.
const FEED: usize = 16 * 1024;

/// Feeds `bytes` to `write` a piece at a time, and stops once `refused` says so or a piece fails:
/// a loader that carries on past the size of 0 gets nothing more.
fn feed<E>(
    bytes: &[u8],
    mut write: impl FnMut(&[u8]) -> Result<(), E>,
    refused: impl Fn() -> bool,
) -> Result<(), E> {
    for piece in bytes.chunks(FEED) {
        write(piece)?;
        if refused() {
            break;
        }
    }
    Ok(())
}

/// What a fed picture comes to: refused when its header claimed too much, and refused too when
/// its loader never said its size, since then the cap was never applied (a loader that isn't
/// GTK's own may not say it); else whether it decoded.
fn outcome(prepared: bool, refused: bool, decoded: bool) -> Result<(), Unread> {
    if refused {
        return Err(Unread::Refused);
    }
    if !decoded {
        return Err(Unread::Undecoded);
    }
    if !prepared {
        return Err(Unread::Refused);
    }
    Ok(())
}

fn read(bytes: &[u8], box_w: f64, box_h: f64) -> Result<Pixels, Unread> {
    let kind = kind_of(bytes).ok_or(Unread::Undecoded)?;
    let loader = gdk_pixbuf::PixbufLoader::with_type(kind).map_err(|_| Unread::Undecoded)?;
    let refused = Rc::new(Cell::new(false));
    let prepared = Rc::new(Cell::new(false));
    {
        let refused = refused.clone();
        let prepared = prepared.clone();
        loader.connect_size_prepared(move |l, w, h| {
            prepared.set(true);
            let (w, h) = (u32::try_from(w).unwrap_or(0), u32::try_from(h).unwrap_or(0));
            if !picture_size::fits(w, h) {
                refused.set(true);
                l.set_size(0, 0);
            } else if let Some((dw, dh)) = picture_size::decode_size(w, h, box_w, box_h) {
                l.set_size(dw as i32, dh as i32);
            }
        });
    }
    let wrote = feed(bytes, |piece| loader.write(piece), || refused.get());
    let closed = loader.close();
    outcome(
        prepared.get(),
        refused.get(),
        wrote.is_ok() && closed.is_ok(),
    )?;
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
        for kind in ["png", "jpeg"] {
            let px = decode(&encoded(200, 100, kind), PREVIEW_BOX.0, PREVIEW_BOX.1).unwrap();
            assert_eq!((px.width, px.height), (200, 100), "{kind}");
            let px = decode(&encoded(60, 40, kind), THUMB_SIDE, THUMB_SIDE).unwrap();
            assert_eq!((px.width, px.height), (60, 40), "{kind}");
        }
    }

    /// A GIF whose screen and only frame claim `width` by `height`, holding one pixel's worth.
    fn gif_claiming(width: u16, height: u16) -> Vec<u8> {
        let mut out = b"GIF89a".to_vec();
        out.extend(width.to_le_bytes());
        out.extend(height.to_le_bytes());
        out.extend([0x80, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff]);
        out.extend([0x2c, 0, 0, 0, 0]);
        out.extend(width.to_le_bytes());
        out.extend(height.to_le_bytes());
        out.extend([0, 2, 2, 0x4c, 0x01, 0, 0x3b]);
        out
    }

    /// A real JPEG whose frame header is made to claim `width` by `height`.
    fn jpeg_claiming(width: u16, height: u16) -> Vec<u8> {
        let mut out = encoded(16, 16, "jpeg");
        let sof = out
            .windows(2)
            .position(|m| m == [0xFF, 0xC0])
            .expect("a baseline frame header");
        out[sof + 5..sof + 7].copy_from_slice(&height.to_be_bytes());
        out[sof + 7..sof + 9].copy_from_slice(&width.to_be_bytes());
        out
    }

    #[test]
    fn only_a_png_jpeg_gif_or_webp_is_read_each_by_its_own_loader() {
        assert_eq!(kind_of(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(kind_of(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpeg"));
        assert_eq!(kind_of(b"GIF87a.."), Some("gif"));
        assert_eq!(kind_of(b"GIF89a.."), Some("gif"));
        assert_eq!(kind_of(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        for other in [
            &b"<svg xmlns='http://www.w3.org/2000/svg' width='9' height='9'/>"[..],
            b"<?xml version='1.0'?><svg/>",
            b"II*\0",
            b"MM\0*",
            b"\0\0\x01\0\x01\0",
            b"BM",
            b"RIFF\0\0\0\0ACON",
            b"P6 1 1 255",
            b"",
        ] {
            assert_eq!(kind_of(other), None, "{other:?}");
            assert_eq!(
                read(other, THUMB_SIDE, THUMB_SIDE).err(),
                Some(Unread::Undecoded)
            );
        }
        // A BMP draws no more, though a loader for it is installed.
        assert!(decode(&encoded(20, 10, "bmp"), THUMB_SIDE, THUMB_SIDE).is_none());
        // A PNG's bytes inside a picture that starts otherwise aren't looked for.
        let mut hidden = b"BM".to_vec();
        hidden.extend(encoded(20, 10, "png"));
        assert!(decode(&hidden, THUMB_SIDE, THUMB_SIDE).is_none());
    }

    #[test]
    fn a_picture_whose_loader_never_said_its_size_is_refused() {
        assert_eq!(outcome(true, false, true), Ok(()));
        assert_eq!(
            outcome(false, false, true),
            Err(Unread::Refused),
            "decoded, but its size never checked"
        );
        assert_eq!(outcome(true, true, true), Err(Unread::Refused));
        assert_eq!(outcome(true, true, false), Err(Unread::Refused));
        assert_eq!(outcome(false, true, false), Err(Unread::Refused));
        assert_eq!(outcome(true, false, false), Err(Unread::Undecoded));
        assert_eq!(outcome(false, false, false), Err(Unread::Undecoded));
    }

    #[test]
    fn a_refused_picture_is_fed_no_more() {
        let bytes = vec![0u8; FEED * 5 + 7];
        let mut fed = Vec::new();
        let count = Cell::new(0);
        let r: Result<(), ()> = feed(
            &bytes,
            |piece| {
                fed.push(piece.len());
                count.set(count.get() + 1);
                Ok(())
            },
            || count.get() >= 2,
        );
        assert_eq!((r, fed), (Ok(()), vec![FEED, FEED]), "stopped once refused");
        let mut all = Vec::new();
        let _: Result<(), ()> = feed(
            &bytes,
            |p| {
                all.push(p.len());
                Ok(())
            },
            || false,
        );
        assert_eq!(
            all,
            vec![FEED, FEED, FEED, FEED, FEED, 7],
            "every piece when it fits"
        );
        let mut failed = 0;
        let r = feed(
            &bytes,
            |_| {
                failed += 1;
                Err("bad")
            },
            || false,
        );
        assert_eq!(
            (r, failed),
            (Err("bad"), 1),
            "stopped at a piece that fails"
        );
    }

    #[test]
    fn a_gif_or_jpeg_claiming_more_than_its_cap_is_never_decoded() {
        let started = std::time::Instant::now();
        for (w, h) in [(8193, 8192), (65000, 65000), (65535, 65535)] {
            assert_eq!(
                read(&gif_claiming(w, h), PREVIEW_BOX.0, PREVIEW_BOX.1).err(),
                Some(Unread::Refused),
                "gif {w}×{h}"
            );
        }
        for (w, h) in [(8193, 8192), (65000, 65000), (20_000, 50_000)] {
            assert_eq!(
                read(&jpeg_claiming(w, h), PREVIEW_BOX.0, PREVIEW_BOX.1).err(),
                Some(Unread::Refused),
                "jpeg {w}×{h}"
            );
        }
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
        // Under the cap, the same JPEG gets past its header and fails only on its missing data.
        assert_ne!(
            read(&jpeg_claiming(4000, 3000), PREVIEW_BOX.0, PREVIEW_BOX.1).err(),
            Some(Unread::Refused)
        );
        // An honest GIF draws.
        assert!(decode(&gif_claiming(1, 1), THUMB_SIDE, THUMB_SIDE).is_some());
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
