//! The picture a paired Chrome kept just before a taf's step acted, or planque's hosted browser after a step that acted (kiff/tafs `docs/chrome.md`, "Screenshots of a run's
//! acts"; the iPhone's `ChromeShotView`, tafs#1725, and Android's tafs#1734). A Record line's receipt lists the pictures
//! kept for its operation (KIFF's `proposal_id`), and each opens its step's. Both reads are planque's safe routes, signed
//! by this computer's device key (`planque::Safe::{Shots, Shot}`); planque keeps none while its switch is off.
//!
//! A picture is shown only if it checks out: WebP, or, marked `hosted: true` with `type: "image/jpeg"`, a JPEG (never one
//! taken for the other); at most 120 KB; its SHA-256 the one planque kept; the step asked for; and a time it was taken.
//! Anything else is no picture, never shown.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// The most a picture may weigh: planque keeps none over 120 KB.
pub const LARGEST: usize = 120 * 1024;

/// One picture kept for an operation's Chrome step, as planque lists it: no bytes.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ShotRef {
    pub step: String,
    #[serde(default)]
    pub taken_at: Option<String>,
    #[serde(default)]
    pub sha256: Option<String>,
}

/// planque's list for an operation, oldest first: none when there are none, when its switch is off (404), or when the
/// answer can't be read. A step without its id is left out.
pub fn read_list(status: u16, body: &[u8]) -> Vec<ShotRef> {
    #[derive(Deserialize)]
    struct List {
        #[serde(default)]
        shots: Vec<ShotRef>,
    }
    if !(200..300).contains(&status) {
        return vec![];
    }
    serde_json::from_slice::<List>(body)
        .map(|l| {
            l.shots
                .into_iter()
                .filter(|s| !s.step.trim().is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// A step's picture, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shot {
    pub step: String,
    pub taken_at: DateTime<Utc>,
    /// The bytes, as kept: a paired Chrome's WebP, or the hosted browser's JPEG.
    pub image: Vec<u8>,
    /// The hosted browser's picture (its JPEG), not a paired Chrome's.
    pub hosted: bool,
}

/// What planque says the hosted browser's picture is: the worker's covered picture, a JPEG.
pub const HOSTED_TYPE: &str = "image/jpeg";

/// What reading a step's picture came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    Shown(Shot),
    /// planque keeps none for this step (404): past its 30 days, or never kept.
    None,
    /// Any other answer, or a picture that didn't check out.
    Failed,
}

/// planque's answer to `GET …/chromes/screenshots/{step}`, for the step asked.
pub fn read(status: u16, body: &[u8], step: &str) -> Read {
    match status {
        404 => Read::None,
        200..=299 => checked(body)
            .filter(|s| s.step == step)
            .map(Read::Shown)
            .unwrap_or(Read::Failed),
        _ => Read::Failed,
    }
}

/// The picture, or none when it isn't one to show: not the shape, not base64url, too big, not what it's said to be (a
/// WebP, or a hosted JPEG), bytes whose SHA-256 isn't planque's, or no time it was taken.
fn checked(body: &[u8]) -> Option<Shot> {
    let v: serde_json::Value = serde_json::from_slice(body).ok()?;
    let text = |k: &str| v.get(k).and_then(|x| x.as_str());
    let step = text("step")?.to_string();
    let sha = text("sha256")?.to_ascii_lowercase();
    let image = URL_SAFE_NO_PAD.decode(text("image")?).ok()?;
    if image.len() < 12 || image.len() > LARGEST {
        return None;
    }
    // The hosted browser's picture says so, and what it is; a paired Chrome's is a WebP. Each is only what it says.
    let hosted = v.get("hosted").and_then(|x| x.as_bool()).unwrap_or(false);
    let is_webp = &image[0..4] == b"RIFF" && &image[8..12] == b"WEBP";
    let is_jpeg = image[0..3] == [0xFF, 0xD8, 0xFF];
    if hosted && !(text("type") == Some(HOSTED_TYPE) && is_jpeg) || !hosted && !is_webp {
        return None;
    }
    let hash: String = Sha256::digest(&image)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if hash != sha {
        return None;
    }
    let taken_at = DateTime::parse_from_rfc3339(text("taken_at")?)
        .ok()?
        .with_timezone(&Utc);
    Some(Shot {
        step,
        taken_at,
        image,
        hosted,
    })
}

/// The picture as RGBA pixels, width and height: none when it can't be decoded as what it was checked to be (a WebP, or
/// a hosted JPEG), so the sheet says the picture couldn't be loaded rather than showing nothing.
pub fn pixels(shot: &Shot) -> Option<(u32, u32, Vec<u8>)> {
    // At most 120 KB, but a picture can still claim any size: a page's picture is never wider or
    // taller than this, and decoding stops before it takes more memory (`image::Limits`).
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_WIDTH);
    limits.max_image_height = Some(MAX_HEIGHT);
    limits.max_alloc = Some(MAX_ALLOC);
    let mut reader = image::ImageReader::with_format(
        std::io::Cursor::new(&shot.image[..]),
        if shot.hosted {
            image::ImageFormat::Jpeg
        } else {
            image::ImageFormat::WebP
        },
    );
    reader.limits(limits);
    let rgba = reader.decode().ok()?.to_rgba8();
    Some((rgba.width(), rgba.height(), rgba.into_raw()))
}

/// The widest picture shown, in pixels: well over the 1280 the extension keeps (`chrome/src/shot.js`).
pub const MAX_WIDTH: u32 = 4096;
/// The tallest, as the extension and planque keep them: up to 8000 (`MAX_HEIGHT`, a whole tall page).
pub const MAX_HEIGHT: u32 = 8000;
/// The most memory one picture's decoding may take: 1280 × 8000 RGBA is about 41 MB.
pub const MAX_ALLOC: u64 = 64 * 1024 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_wider_than_any_page_has_no_pixels() {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(MAX_WIDTH + 1, 1, image::Rgba([0, 0, 0, 255]))
            .write_to(&mut out, image::ImageFormat::WebP)
            .unwrap();
        let shot = |image| Shot {
            step: "s".into(),
            taken_at: Utc::now(),
            image,
            hosted: false,
        };
        assert_eq!(pixels(&shot(out.into_inner())), None);
        assert!(pixels(&shot(webp())).is_some());
    }

    #[test]
    fn a_whole_tall_page_as_the_extension_keeps_it_has_pixels() {
        // The extension keeps a page up to 8000 tall (`MAX_HEIGHT` in chrome/src/shot.js).
        let shot = |w: u32, h: u32| {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbaImage::from_pixel(w, h, image::Rgba([0, 0, 0, 255]))
                .write_to(&mut out, image::ImageFormat::WebP)
                .unwrap();
            Shot {
                step: "s".into(),
                taken_at: Utc::now(),
                image: out.into_inner(),
                hosted: false,
            }
        };
        assert_eq!(
            pixels(&shot(1, MAX_HEIGHT)).map(|(w, h, _)| (w, h)),
            Some((1, MAX_HEIGHT))
        );
        assert_eq!(pixels(&shot(1, MAX_HEIGHT + 1)), None);
    }

    /// A 1×1 lossless WebP.
    fn webp() -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(1, 1, image::Rgba([10, 20, 30, 255]))
            .write_to(&mut out, image::ImageFormat::WebP)
            .unwrap();
        out.into_inner()
    }

    fn answer(step: &str, bytes: &[u8], sha: Option<String>, taken_at: Option<&str>) -> Vec<u8> {
        let sha = sha.unwrap_or_else(|| {
            Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        });
        let mut v = serde_json::json!({"step": step, "sha256": sha, "image": URL_SAFE_NO_PAD.encode(bytes)});
        if let Some(t) = taken_at {
            v["taken_at"] = t.into();
        }
        serde_json::to_vec(&v).unwrap()
    }

    #[test]
    fn the_list_reads_and_none_is_no_link() {
        let l = read_list(
            200,
            br#"{"shots":[{"step":"s1","taken_at":"2026-11-22T20:00:00Z","sha256":"ab"},{"step":" "},{"step":"s2"}]}"#,
        );
        assert_eq!(
            l.iter().map(|s| s.step.as_str()).collect::<Vec<_>>(),
            ["s1", "s2"]
        );
        assert!(read_list(200, br#"{"shots":[]}"#).is_empty());
        assert!(read_list(404, b"").is_empty());
        assert!(read_list(500, b"").is_empty());
        assert!(read_list(200, b"not json").is_empty());
    }

    #[test]
    fn a_picture_is_shown_only_when_it_checks_out() {
        let img = webp();
        let at = Some("2026-11-22T20:00:00Z");
        let Read::Shown(s) = read(200, &answer("s1", &img, None, at), "s1") else {
            panic!("a checked picture");
        };
        assert_eq!(s.image, img);
        assert_eq!(pixels(&s).map(|(w, h, p)| (w, h, p.len())), Some((1, 1, 4)));
        // Another step's picture is never shown under this one.
        assert_eq!(read(200, &answer("s2", &img, None, at), "s1"), Read::Failed);
        // Another hash, not WebP, too big, no time, a bad time: no picture.
        assert_eq!(
            read(200, &answer("s1", &img, Some("00".repeat(32)), at), "s1"),
            Read::Failed
        );
        let png = b"\x89PNG\r\n\x1a\n0000000000".to_vec();
        assert_eq!(read(200, &answer("s1", &png, None, at), "s1"), Read::Failed);
        let mut big = img.clone();
        big.resize(LARGEST + 1, 0);
        assert_eq!(read(200, &answer("s1", &big, None, at), "s1"), Read::Failed);
        assert_eq!(
            read(200, &answer("s1", &img, None, None), "s1"),
            Read::Failed
        );
        assert_eq!(
            read(200, &answer("s1", &img, None, Some("yesterday")), "s1"),
            Read::Failed
        );
        // Padded base64 isn't base64url as planque writes it.
        let padded = serde_json::to_vec(&serde_json::json!({
            "step": "s1", "taken_at": "2026-11-22T20:00:00Z",
            "sha256": Sha256::digest(&img).iter().map(|b| format!("{b:02x}")).collect::<String>(),
            "image": base64::engine::general_purpose::STANDARD.encode(&img) + "=",
        }))
        .unwrap();
        assert_eq!(read(200, &padded, "s1"), Read::Failed);
        assert_eq!(read(200, b"not json", "s1"), Read::Failed);
        // None kept is said as such; any other refusal is a failed read.
        assert_eq!(read(404, b"", "s1"), Read::None);
        assert_eq!(read(503, b"", "s1"), Read::Failed);
        assert_eq!(read(403, b"", "s1"), Read::Failed);
    }

    /// A 1×1 JPEG, as the hosted browser's covered picture.
    fn jpeg() -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(1, 1, image::Rgb([10, 20, 30]))
            .write_to(&mut out, image::ImageFormat::Jpeg)
            .unwrap();
        out.into_inner()
    }

    /// The answer with planque's `hosted` and `type` set as given.
    fn marked(bytes: &[u8], hosted: serde_json::Value, kind: Option<&str>) -> Vec<u8> {
        let mut v: serde_json::Value =
            serde_json::from_slice(&answer("s1", bytes, None, Some("2026-12-10T14:00:00Z")))
                .unwrap();
        v["hosted"] = hosted;
        if let Some(k) = kind {
            v["type"] = k.into();
        }
        serde_json::to_vec(&v).unwrap()
    }

    #[test]
    fn a_hosted_browsers_jpeg_is_shown_only_as_what_it_says_it_is() {
        let (jpg, img) = (jpeg(), webp());
        let yes = serde_json::Value::Bool(true);
        let Read::Shown(s) = read(200, &marked(&jpg, yes.clone(), Some(HOSTED_TYPE)), "s1") else {
            panic!("a hosted JPEG");
        };
        assert!(s.hosted);
        assert_eq!(s.image, jpg);
        assert_eq!(pixels(&s).map(|(w, h, p)| (w, h, p.len())), Some((1, 1, 4)));
        let Read::Shown(w) = read(200, &marked(&img, false.into(), None), "s1") else {
            panic!("a paired Chrome's WebP");
        };
        assert!(!w.hosted);
        // A JPEG not marked hosted, marked only by its type, or marked with text: no picture.
        for body in [
            answer("s1", &jpg, None, Some("2026-12-10T14:00:00Z")),
            marked(&jpg, serde_json::Value::Null, Some(HOSTED_TYPE)),
            marked(&jpg, "true".into(), Some(HOSTED_TYPE)),
        ] {
            assert_eq!(read(200, &body, "s1"), Read::Failed);
        }
        // Hosted with WebP bytes, or with any type but a JPEG's: no picture.
        assert_eq!(
            read(200, &marked(&img, yes.clone(), Some(HOSTED_TYPE)), "s1"),
            Read::Failed
        );
        // The type is the contract's word for word, as tafs cloud and planque write it: no other spelling, case, or parameter.
        assert_eq!(HOSTED_TYPE, "image/jpeg");
        let Read::Shown(_) = read(200, &marked(&jpg, yes.clone(), Some("image/jpeg")), "s1") else {
            panic!("the literal type");
        };
        for kind in [
            Some("image/webp"),
            Some("image/png"),
            None,
            Some("image/jpg"),
            Some("IMAGE/JPEG"),
            Some("image/JPEG"),
            Some(" image/jpeg"),
            Some("image/jpeg "),
            Some("image/jpeg; charset=binary"),
            Some("image/pjpeg"),
            Some(""),
        ] {
            assert_eq!(
                read(200, &marked(&jpg, yes.clone(), kind), "s1"),
                Read::Failed
            );
        }
        // The same checks as a WebP: another step, another hash, too big, no time.
        assert_eq!(
            read(200, &marked(&jpg, yes.clone(), Some(HOSTED_TYPE)), "s2"),
            Read::Failed
        );
        let mut bad = serde_json::from_slice::<serde_json::Value>(&marked(
            &jpg,
            yes.clone(),
            Some(HOSTED_TYPE),
        ))
        .unwrap();
        bad["sha256"] = "00".repeat(32).into();
        assert_eq!(
            read(200, &serde_json::to_vec(&bad).unwrap(), "s1"),
            Read::Failed
        );
        let mut big = jpg.clone();
        big.resize(LARGEST + 1, 0);
        assert_eq!(
            read(200, &marked(&big, yes.clone(), Some(HOSTED_TYPE)), "s1"),
            Read::Failed
        );
        let mut untimed = serde_json::from_slice::<serde_json::Value>(&marked(
            &jpg,
            yes.clone(),
            Some(HOSTED_TYPE),
        ))
        .unwrap();
        untimed.as_object_mut().unwrap().remove("taken_at");
        assert_eq!(
            read(200, &serde_json::to_vec(&untimed).unwrap(), "s1"),
            Read::Failed
        );
        // Only a whole JPEG start: FF D8 then a marker, never FF D8 alone.
        let mut cut = jpg.clone();
        cut[2] = 0x00;
        assert_eq!(
            read(200, &marked(&cut, yes.clone(), Some(HOSTED_TYPE)), "s1"),
            Read::Failed
        );
        // A WebP's bytes under a hosted mark are never decoded as a JPEG, nor a JPEG's as a WebP.
        let as_hosted = Shot {
            hosted: true,
            ..w.clone()
        };
        assert_eq!(pixels(&as_hosted), None);
        assert_eq!(pixels(&Shot { hosted: false, ..s }), None);
    }

    /// A hosted JPEG is held to the same size as a WebP: one wider or taller than any page has no pixels.
    #[test]
    fn a_hosted_jpeg_bigger_than_any_page_has_no_pixels() {
        let shot = |w: u32, h: u32| {
            let mut out = std::io::Cursor::new(Vec::new());
            image::RgbImage::from_pixel(w, h, image::Rgb([0, 0, 0]))
                .write_to(&mut out, image::ImageFormat::Jpeg)
                .unwrap();
            Shot {
                step: "s".into(),
                taken_at: Utc::now(),
                image: out.into_inner(),
                hosted: true,
            }
        };
        assert_eq!(pixels(&shot(MAX_WIDTH + 1, 1)), None);
        assert_eq!(pixels(&shot(1, MAX_HEIGHT + 1)), None);
        assert_eq!(
            pixels(&shot(MAX_WIDTH, 1)).map(|(w, h, _)| (w, h)),
            Some((MAX_WIDTH, 1))
        );
        assert_eq!(
            pixels(&shot(1, MAX_HEIGHT)).map(|(w, h, _)| (w, h)),
            Some((1, MAX_HEIGHT))
        );
    }

    #[test]
    fn a_picture_that_wont_decode_has_no_pixels() {
        let mut fake = b"RIFF\0\0\0\0WEBP".to_vec();
        fake.extend_from_slice(&[0; 20]);
        let s = Shot {
            step: "s".into(),
            taken_at: Utc::now(),
            image: fake,
            hosted: false,
        };
        assert_eq!(pixels(&s), None);
    }
}
