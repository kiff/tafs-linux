//! The size a delivered picture is decoded at on this computer: no larger than the box it's
//! shown in, at twice that for a sharp picture on a high-density screen, and never larger than the
//! picture itself. Its size is read from its header first, before any pixels, so a large picture
//! shown small never takes its full size in memory, and one claiming more than [`MAX_PIXELS`] is
//! never decoded. As the Windows app's `PictureSize`.

/// A taf card's product thumbnail: 64 by 64.
pub const THUMB_SIDE: f64 = 64.0;
/// A taf card's picture preview: at most 560 wide, as a card is, and 220 tall.
pub const PREVIEW_BOX: (f64, f64) = (560.0, 220.0);
/// Pixels per shown point a picture keeps.
pub const DENSITY: f64 = 2.0;
/// The most pixels a delivered picture may have, as its header says: 64 Mi, 256 MB at four bytes
/// each, past any phone's camera (50 MP is about 8160 × 6120). Its bytes are capped, but a few
/// MB can still claim any size.
pub const MAX_PIXELS: u64 = 64 * 1024 * 1024;

/// Whether a picture of this size, read from its header before anything is decoded, is one to
/// draw: it has a size, and no more than [`MAX_PIXELS`].
pub fn fits(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && u64::from(width) * u64::from(height) <= MAX_PIXELS
}

/// The size to decode a picture of `width` by `height` pixels at, shown whole (uniformly scaled)
/// in a box of `box_w` by `box_h`: the size it's shown at, times [`DENSITY`], rounded up, at least
/// 1 each way, and no taller than the box at that density. `None` when that is the picture's own width or more, or when a size is 0 or the box
/// isn't a size: then it's decoded as it is, never larger.
pub fn decode_size(width: u32, height: u32, box_w: f64, box_h: f64) -> Option<(u32, u32)> {
    if width == 0
        || height == 0
        || !(box_w > 0.0 && box_w.is_finite() && box_h > 0.0 && box_h.is_finite())
    {
        return None;
    }
    let shown = (box_w / f64::from(width))
        .min(box_h / f64::from(height))
        .min(1.0);
    let w = (f64::from(width) * shown * DENSITY).ceil().max(1.0);
    if w >= f64::from(width) {
        return None;
    }
    // Its own shape, but never taller than its box: a sliver kept at least 1 wide isn't decoded
    // taller than it's shown.
    let h = (f64::from(height) * w / f64::from(width))
        .round()
        .min((box_h * DENSITY).ceil())
        .max(1.0);
    Some((w as u32, h as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_decoded_at_twice_its_shown_width_and_never_larger() {
        let (bw, bh) = PREVIEW_BOX;
        let t = THUMB_SIDE;
        type Case = (u32, u32, f64, f64, Option<(u32, u32)>);
        let cases: &[Case] = &[
            // A camera picture in a card's preview: shown 220 tall, so about 293 wide, at twice that.
            (4000, 3000, bw, bh, Some((587, 440))),
            // Three times larger, shown the same: decoded the same.
            (12000, 9000, bw, bh, Some((587, 440))),
            // A wide one is held by the box's width: 560, decoded at 1120.
            (8000, 1000, bw, bh, Some((1120, 140))),
            (1000, 1000, t, t, Some((128, 128))),
            (100_000, 1, t, t, Some((128, 1))),
            // Smaller than twice its box, or than itself: as it is.
            (200, 100, bw, bh, None),
            (600, 300, bw, bh, None),
            (100, 100, t, t, None),
            (1, 100_000, t, t, None),
            // No size, or no box: as it is.
            (0, 3000, bw, bh, None),
            (4000, 0, bw, bh, None),
            (4000, 3000, 0.0, bh, None),
            (4000, 3000, f64::NAN, bh, None),
            (4000, 3000, bw, f64::INFINITY, None),
        ];
        for &(w, h, box_w, box_h, want) in cases {
            assert_eq!(
                decode_size(w, h, box_w, box_h),
                want,
                "{w}×{h} in {box_w}×{box_h}"
            );
        }
    }

    #[test]
    fn the_decoded_size_never_passes_the_pictures_own() {
        for w in [
            1u32, 2, 63, 64, 127, 128, 129, 559, 560, 1119, 1120, 1121, 4000, 65535,
        ] {
            for h in [1u32, 2, 64, 220, 440, 441, 3000, 65535] {
                if let Some((dw, dh)) = decode_size(w, h, PREVIEW_BOX.0, PREVIEW_BOX.1) {
                    assert!(
                        dw < w && dh <= h && dw <= 1120 && dh <= 440,
                        "{w}×{h} → {dw}×{dh}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_picture_claiming_more_than_64_mi_pixels_or_no_size_is_never_decoded() {
        for (w, h, want) in [
            (4000, 3000, true),
            (8160, 6120, true),
            (8192, 8192, true),
            (8192, 8193, false),
            (65536, 65536, false),
            (65537, 65536, false),
            (u32::MAX, 2, false),
            (0, 100, false),
            (100, 0, false),
        ] {
            assert_eq!(fits(w, h), want, "{w}×{h}");
        }
    }
}
