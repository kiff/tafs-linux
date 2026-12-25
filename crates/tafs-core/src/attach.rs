//! Files a person attaches to a message (`Services/Attachments.swift`, `AttachViews.swift`,
//! `AppModel`'s attachments): what may be attached and how much each kind may weigh, checked here
//! first so a file over its limit is refused before upload (`FilePrep`); each file declared to
//! tafs cloud (`POST /v1/tafs/{id}/attachments`, with its SHA-256), which answers where its bytes
//! go, straight to storage (`Upload`); and the files waiting for the chat's next message
//! (`PendingFile`, `chatFiles`). Nothing here is signed: the declaration is the session's.

use std::sync::Arc;

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::coach::{field, int, object, text, Attachment, Read};
use crate::words::{WordBook, WordsError};

/// The most files one message carries (`FilePrep.perMessage`).
pub const PER_MESSAGE: usize = 5;

/// A photo's long edge, at most, in pixels (`FilePrep.longEdge`).
pub const LONG_EDGE: i32 = 2576;

/// The tray's thumbnail's long edge.
pub const THUMBNAIL_EDGE: i32 = 160;

const MB: u64 = 1 << 20;

/// A file that isn't an image is refused over this before it's read (`AttachButton.read`).
pub const READ_AT_MOST: u64 = 25 * MB;

/// Reads `from` to its end, holding at most `most` bytes: `None` once it turns out longer, so a
/// body past its cap is never kept whole. A read that fails is the reader's error.
pub fn read_at_most(from: impl std::io::Read, most: u64) -> std::io::Result<Option<Vec<u8>>> {
    use std::io::Read as _;
    let mut body = Vec::new();
    from.take(most.saturating_add(1)).read_to_end(&mut body)?;
    Ok((body.len() as u64 <= most).then_some(body))
}

/// `FilePrep.limits`: the media types tafs takes, with the most each may weigh.
pub fn limit(media_type: &str) -> Option<u64> {
    Some(match media_type {
        "image/jpeg" | "image/png" | "image/gif" | "image/webp" => 10 * MB,
        "application/pdf" => 25 * MB,
        "text/plain"
        | "text/csv"
        | "text/markdown"
        | "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => 2 * MB,
        _ => return None,
    })
}

/// The kinds the file chooser offers (`FilePrep.pickable`), as MIME types.
pub const PICKABLE: [&str; 9] = [
    "application/pdf",
    "text/plain",
    "text/csv",
    "text/markdown",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "image/*",
    "image/heic",
    "image/heif",
];

/// `FilePrep.mediaType`: the media type tafs sends a file of this kind as (`content_type`, as this
/// computer reads it), or none when it can't be attached. Images are sent as photos (a JPEG).
pub fn media_type(content_type: &str) -> Option<&'static str> {
    let t = content_type.to_ascii_lowercase();
    Some(match t.as_str() {
        "application/pdf" => "application/pdf",
        "text/csv" | "text/comma-separated-values" => "text/csv",
        "text/markdown" | "text/x-markdown" => "text/markdown",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => {
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        }
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => {
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
        }
        "image/jpeg" => "image/jpeg",
        "image/png" => "image/png",
        "image/gif" => "image/gif",
        "image/webp" => "image/webp",
        // Plain text, and any other text that conforms to it.
        _ if t.starts_with("text/") => "text/plain",
        _ => return None,
    })
}

/// Whether a file of this kind is an image: made a JPEG as a photo is.
pub fn is_image(content_type: &str) -> bool {
    content_type.to_ascii_lowercase().starts_with("image/")
}

/// `FilePrep.megabytes`: "2.4 MB".
pub fn megabytes(n: u64) -> String {
    format!("{:.1} MB", n as f64 / MB as f64)
}

/// Why a file can't be attached, in words the person reads (`FileProblem`).
pub type Problem = String;

/// `FilePrep.check`: refused when its kind isn't one tafs takes, or it's over that kind's limit.
pub fn check(
    w: &WordBook,
    name: &str,
    size: u64,
    media_type: &str,
) -> Result<Option<Problem>, WordsError> {
    let Some(most) = limit(media_type) else {
        return Ok(Some(w.get("attachment.cant_attach", &[("name", name)])?));
    };
    if size > most {
        return Ok(Some(w.get(
            "attachment.too_large",
            &[
                ("name", name),
                ("size", &megabytes(size)),
                ("limit", &megabytes(most)),
            ],
        )?));
    }
    Ok(None)
}

/// A file from the chooser, before it's read: refused when it isn't a kind tafs takes, or, not
/// an image, over every limit (`AttachButton.read`, `FilePrep.file`).
pub fn before_reading(
    w: &WordBook,
    name: &str,
    size: u64,
    content_type: &str,
) -> Result<Option<Problem>, WordsError> {
    if is_image(content_type) {
        return Ok(None);
    }
    if size > READ_AT_MOST {
        return Ok(Some(w.get(
            "attachment.too_large",
            &[
                ("name", name),
                ("size", &megabytes(size)),
                ("limit", &megabytes(READ_AT_MOST)),
            ],
        )?));
    }
    match media_type(content_type) {
        Some(mt) => check(w, name, size, mt),
        None => Ok(Some(w.get("attachment.wrong_kind", &[("name", name)])?)),
    }
}

/// A photo's name once it's a JPEG: its own name without its extension, or "Photo", then `.jpg`.
pub fn photo_name(w: &WordBook, name: &str) -> Result<String, WordsError> {
    let base = match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        Some(_) => "",
        None => name,
    };
    let base = if base.is_empty() {
        w.line("attachment.photo")?
    } else {
        base.to_string()
    };
    Ok(format!("{base}.jpg"))
}

/// A photo's size, its long edge at most `edge` (`FilePrep.scaled`): never larger, never nothing.
pub fn scaled(width: i32, height: i32, edge: i32) -> (i32, i32) {
    let long = width.max(height);
    if long <= 0 {
        return (width.max(1), height.max(1));
    }
    let ratio = (f64::from(edge) / f64::from(long)).min(1.0);
    (
        ((f64::from(width) * ratio).round() as i32).max(1),
        ((f64::from(height) * ratio).round() as i32).max(1),
    )
}

/// A file made ready to attach (`PreparedFile`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub name: String,
    pub media_type: String,
    pub data: Vec<u8>,
    /// A photo's small JPEG for the tray.
    pub thumbnail: Option<Vec<u8>>,
}

/// `FilePrep.sha256`: lowercase hex.
pub fn sha256(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `attach(_:)`'s path.
pub fn attach_path(taf: &str) -> String {
    format!("/v1/tafs/{}/attachments", crate::work::segment(taf))
}

/// `attach(_:)`'s body: the file declared, never its bytes.
pub fn attach_body(file: &Prepared) -> Vec<u8> {
    json!({
        "media_type": file.media_type,
        "name": file.name,
        "size": file.data.len(),
        "sha256": sha256(&file.data),
    })
    .to_string()
    .into_bytes()
}

/// Where a file's bytes go (`Upload`): a request to `url` with `headers`, sent as given, straight
/// to storage with no session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub url: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
}

/// Where a sent file is asked for (`TafsCloud.attachment`): only the person's own; another's is
/// a 404.
pub fn file_path(taf: &str, file: &str) -> String {
    format!(
        "/v1/tafs/{}/attachments/{}",
        crate::access::escaped(taf),
        crate::access::escaped(file)
    )
}

/// An address storage may be reached at: HTTPS, with a host and no credentials in it.
pub fn storage_address(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| {
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.host_str().is_some()
    })
}

/// The address tafs cloud answers for a sent file's bytes (`url`), when it's one storage may be
/// reached at; anything else is none.
pub fn file_url(body: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let url = url::Url::parse(v.get("url")?.as_str()?).ok()?;
    storage_address(url.as_str()).then(|| url.to_string())
}

/// The name a sent file is saved under to be opened (`openFile`): its own name's last part, its
/// extension the one its kind takes, so the desktop opens it as what tafs took it as, never as
/// a program; a name with nothing left is "file".
pub fn opened_name(name: &str, media_type: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = match last.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => last,
    };
    let stem: String = stem
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim_start_matches('.')
        .trim()
        .to_string();
    let stem = if stem.is_empty() {
        "file".to_string()
    } else {
        stem
    };
    let ext = match media_type {
        "image/jpeg" => "jpg",
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "application/pdf" => "pdf",
        "text/csv" => "csv",
        "text/markdown" => "md",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        _ => "txt",
    };
    format!("{stem}.{ext}")
}

impl Upload {
    /// Only an HTTPS URL, and a method that carries bytes: nothing else is sent.
    pub fn sendable(&self) -> bool {
        storage_address(&self.url) && matches!(self.method.as_str(), "PUT" | "POST")
    }
}

fn attachment(v: &Value) -> Read<Attachment> {
    let a = object(v)?;
    Ok(Attachment {
        id: text(a, "id")?,
        kind: text(a, "kind")?,
        media_type: text(a, "media_type")?,
        name: text(a, "name")?,
        size: int(field(a, "size").ok_or(())?)?,
    })
}

/// `attach(_:)`'s answer: the file as the thread will name it, and where its bytes go. None for
/// any other shape, as the iPad's decoder throws.
pub fn attached(body: &[u8]) -> Option<(Attachment, Upload)> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let r: &Map<String, Value> = v.as_object()?;
    let a = attachment(field(r, "attachment")?).ok()?;
    let u = object(field(r, "upload")?).ok()?;
    let headers = object(field(u, "headers")?)
        .ok()?
        .iter()
        .map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
        .collect::<Option<Vec<_>>>()?;
    Some((
        a,
        Upload {
            url: text(u, "url").ok()?,
            method: text(u, "method").ok()?,
            headers,
        },
    ))
}

/// Where a file stands in the tray (`PendingFile.State`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    Uploading,
    Ready(Attachment),
    Failed(String),
}

/// A file picked for the next message (`PendingFile`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pending {
    pub id: u64,
    pub name: String,
    pub media_type: String,
    pub thumbnail: Option<Vec<u8>>,
    pub state: State,
    /// The file itself, until it's up: one that didn't go up can go again.
    pub kept: Option<Arc<Prepared>>,
    /// The network came back while it was going up: if it fails, it goes once more.
    pub once_more: bool,
}

impl Pending {
    /// A file that's up already, as a message that didn't go carried it.
    pub fn up(a: &Attachment) -> Pending {
        Pending {
            id: next_id(),
            name: a.name.clone(),
            media_type: a.media_type.clone(),
            thumbnail: None,
            state: State::Ready(a.clone()),
            kept: None,
            once_more: false,
        }
    }

    pub fn attachment(&self) -> Option<&Attachment> {
        match &self.state {
            State::Ready(a) => Some(a),
            _ => None,
        }
    }
}

/// The files picked for one chat's next message, as they go up (`chatFiles`, `fileNotices`).
#[derive(Debug, Clone, Default)]
pub struct Files {
    pub files: Vec<Pending>,
    /// Why a file wasn't added, or a message with files didn't go.
    pub notice: Option<String>,
}

/// A file's number, one count for the app: a file moved to another tray never shares one.
fn next_id() -> u64 {
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    LAST.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

impl Files {
    /// `attach`'s start: the file in the tray, going up; none when the message is full, and the
    /// notice says so.
    pub fn add(&mut self, w: &WordBook, file: &Prepared) -> Result<Option<u64>, WordsError> {
        self.notice = None;
        if self.files.len() >= PER_MESSAGE {
            self.notice = Some(w.get(
                "chat.message_carries_most_files",
                &[("per_message", &PER_MESSAGE.to_string())],
            )?);
            return Ok(None);
        }
        let id = next_id();
        self.files.push(Pending {
            id,
            name: file.name.clone(),
            media_type: file.media_type.clone(),
            thumbnail: file.thumbnail.clone(),
            state: State::Uploading,
            kept: Some(Arc::new(file.clone())),
            once_more: false,
        });
        Ok(Some(id))
    }

    /// The upload's end: ready, or why not. A file removed meanwhile stays removed. The file to send again, when it failed
    /// and the network came back on its way: once, since the mark goes with it.
    pub fn settle(&mut self, id: u64, state: State) -> Option<Arc<Prepared>> {
        let f = self.files.iter_mut().find(|f| f.id == id)?;
        let once_more = std::mem::take(&mut f.once_more);
        match state {
            State::Ready(_) => f.kept = None,
            State::Failed(_) if once_more && f.kept.is_some() => return f.kept.clone(),
            _ => {}
        }
        f.state = state;
        None
    }

    /// The network is back: every file that didn't go up and may yet, going up again, to send. One still going up may have
    /// started without a network, and nothing else will say so: it goes once more if it fails (`settle`).
    pub fn network_back(&mut self) -> Vec<(u64, Arc<Prepared>)> {
        let mut going = vec![];
        for f in &mut self.files {
            match (&f.state, &f.kept) {
                (State::Uploading, Some(_)) => f.once_more = true,
                (State::Failed(_), Some(file)) => {
                    going.push((f.id, file.clone()));
                    f.state = State::Uploading;
                }
                _ => {}
            }
        }
        going
    }

    /// Try again on one that didn't go up: going up once more, and the file to send. None for any other.
    pub fn again(&mut self, id: u64) -> Option<Arc<Prepared>> {
        let f = self.files.iter_mut().find(|f| f.id == id)?;
        let State::Failed(_) = f.state else {
            return None;
        };
        let file = f.kept.clone()?;
        f.state = State::Uploading;
        Some(file)
    }

    /// Why Send waits for a file that didn't go up, in its own words.
    pub fn failed(&self) -> Option<&str> {
        self.files.iter().find_map(|f| match &f.state {
            State::Failed(why) => Some(why.as_str()),
            _ => None,
        })
    }

    /// `refuseFile`: said in the tray, never uploaded.
    pub fn refuse(&mut self, why: String) {
        self.notice = Some(why);
    }

    pub fn remove(&mut self, id: u64) {
        self.files.retain(|f| f.id != id);
    }

    /// Room left in this message.
    pub fn room(&self) -> usize {
        PER_MESSAGE.saturating_sub(self.files.len())
    }

    /// No file in the tray.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// `filesUploading`.
    pub fn uploading(&self) -> bool {
        self.files.iter().any(|f| f.state == State::Uploading)
    }

    /// Some file is ready to go with the message.
    pub fn ready(&self) -> bool {
        self.files.iter().any(|f| f.attachment().is_some())
    }

    /// `holdsSend`: Send waits while a file is still going up or didn't go up, so a message never
    /// goes without a file the person sees in its tray; and while files are ready but the chat's
    /// agent is at work: files go with a message of their own.
    pub fn holds_send(&self, thinking: bool) -> bool {
        self.uploading() || self.failed().is_some() || (thinking && self.ready())
    }

    /// `takeFiles`: the ready files, taken for the message, as many as one carries; ones that failed,
    /// and any over that (two trays joined), stay for the next.
    pub fn take(&mut self) -> Vec<Pending> {
        let mut room = PER_MESSAGE;
        let (ready, rest): (Vec<Pending>, Vec<Pending>) =
            std::mem::take(&mut self.files).into_iter().partition(|f| {
                let goes = room > 0 && f.attachment().is_some();
                room -= usize::from(goes);
                goes
            });
        self.files = rest;
        ready
    }

    /// `putBackFiles`: what a message didn't take, ahead of any picked since.
    pub fn put_back(&mut self, taken: Vec<Pending>) {
        if taken.is_empty() {
            return;
        }
        let since = std::mem::take(&mut self.files);
        self.files = taken.into_iter().chain(since).collect();
    }

    /// Another tray's files, picked for the same conversation, after these.
    pub fn take_in(&mut self, since: Files) {
        self.files.extend(since.files);
        self.notice = since.notice.or(self.notice.take());
    }
}

/// A file's tray line under its name: Uploading, Ready, or why it failed.
pub fn state_words(w: &WordBook, s: &State) -> Result<String, WordsError> {
    match s {
        State::Uploading => w.line("chat.file.uploading"),
        State::Ready(_) => w.line("chat.file.ready"),
        State::Failed(why) => Ok(why.clone()),
    }
}

/// `FileIcon.symbol`: a photo, a PDF, a sheet, or text, as this computer's icon names.
pub fn icon(media_type: &str) -> &'static str {
    match media_type {
        t if t.starts_with("image/") => "image-x-generic-symbolic",
        "application/pdf" => "x-office-document-symbolic",
        "text/csv" | "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => {
            "x-office-spreadsheet-symbolic"
        }
        _ => "text-x-generic-symbolic",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> WordBook {
        WordBook::load(&WordBook::default_root(), "en").unwrap()
    }

    fn prepared(name: &str, mt: &str, n: usize) -> Prepared {
        Prepared {
            name: name.into(),
            media_type: mt.into(),
            data: vec![b'a'; n],
            thumbnail: None,
        }
    }

    #[test]
    fn a_sent_file_opens_as_its_kind() {
        assert_eq!(
            file_path("taf 1", "att/1"),
            "/v1/tafs/taf%201/attachments/att%2F1"
        );
        assert_eq!(
            file_url(br#"{"url":"https://store.example/f?sig=1"}"#).as_deref(),
            Some("https://store.example/f?sig=1")
        );
        assert_eq!(file_url(br#"{"url":"http://store.example/f"}"#), None);
        assert_eq!(file_url(br#"{"url":"https://u:p@store.example/f"}"#), None);
        assert_eq!(file_url(b"{}"), None);
        assert_eq!(opened_name("receipt.jpeg", "image/jpeg"), "receipt.jpg");
        assert_eq!(opened_name("../../.bashrc", "text/plain"), "bashrc.txt");
        assert_eq!(opened_name("run.sh", "text/plain"), "run.txt");
        assert_eq!(
            opened_name("C:\\x\\Form.PDF", "application/pdf"),
            "Form.pdf"
        );
        assert_eq!(opened_name("", "image/png"), "file.png");
        assert_eq!(opened_name("evil.desktop", "image/png"), "evil.png");
    }

    #[test]
    fn the_kinds_and_limits_kiff_agents_keeps() {
        assert_eq!(media_type("application/pdf"), Some("application/pdf"));
        assert_eq!(media_type("text/x-markdown"), Some("text/markdown"));
        assert_eq!(media_type("text/x-python"), Some("text/plain"));
        assert_eq!(media_type("text/csv"), Some("text/csv"));
        assert_eq!(media_type("application/zip"), None);
        assert_eq!(limit("application/pdf"), Some(25 << 20));
        assert_eq!(limit("image/png"), Some(10 << 20));
        assert_eq!(limit("text/csv"), Some(2 << 20));
        assert_eq!(limit("image/heic"), None);
        assert_eq!(megabytes(2_621_440), "2.5 MB");
    }

    #[test]
    fn a_file_over_its_limit_or_of_another_kind_is_refused_before_upload() {
        let w = book();
        assert_eq!(check(&w, "a.pdf", 1000, "application/pdf").unwrap(), None);
        assert_eq!(
            check(&w, "notes.txt", 3 << 20, "text/plain")
                .unwrap()
                .unwrap(),
            "notes.txt is 3.0 MB; the most is 2.0 MB."
        );
        assert_eq!(
            before_reading(&w, "big.pdf", 30 << 20, "application/pdf")
                .unwrap()
                .unwrap(),
            "big.pdf is 30.0 MB; the most is 25.0 MB."
        );
        assert!(before_reading(&w, "a.zip", 10, "application/zip")
            .unwrap()
            .unwrap()
            .starts_with("a.zip can't be attached. Photos"));
        // An image is read whatever its size: it's made a JPEG first.
        assert_eq!(
            before_reading(&w, "p.heic", 40 << 20, "image/heic").unwrap(),
            None
        );
    }

    #[test]
    fn a_photo_is_a_jpeg_named_as_it_was_and_no_larger_than_its_edge() {
        let w = book();
        assert_eq!(photo_name(&w, "IMG_1.HEIC").unwrap(), "IMG_1.jpg");
        assert_eq!(photo_name(&w, ".png").unwrap(), "Photo.jpg");
        assert_eq!(photo_name(&w, "scan").unwrap(), "scan.jpg");
        assert_eq!(scaled(5152, 3864, LONG_EDGE), (2576, 1932));
        assert_eq!(scaled(800, 600, LONG_EDGE), (800, 600));
        assert_eq!(scaled(10000, 1, THUMBNAIL_EDGE), (160, 1));
    }

    #[test]
    fn the_declaration_names_the_file_and_its_hash_never_its_bytes() {
        let f = prepared("a.txt", "text/plain", 3);
        let v: Value = serde_json::from_slice(&attach_body(&f)).unwrap();
        assert_eq!(
            v,
            json!({"media_type": "text/plain", "name": "a.txt", "size": 3,
                   "sha256": "9834876dcfb05cb167a5c24953eba58c4ac89b1adf57f28f2f9d09af107ee8f0"})
        );
        assert_eq!(attach_path("taf-1/x"), "/v1/tafs/taf-1%2Fx/attachments");
        // The session's declaration, never a signed call.
        assert!(crate::signed::Unsigned::new("POST", attach_path("taf-1"), vec![]).is_some());
    }

    #[test]
    fn tafs_clouds_answer_says_where_the_bytes_go() {
        let body = br#"{"attachment":{"id":"att_1","kind":"text","media_type":"text/plain","name":"a.txt","size":3},
            "upload":{"url":"https://storage.example/put?sig=x","method":"PUT","headers":{"Content-Type":"text/plain"}}}"#;
        let (a, u) = attached(body).unwrap();
        assert_eq!(a.id, "att_1");
        assert_eq!(
            u.headers,
            [("Content-Type".to_string(), "text/plain".to_string())]
        );
        assert!(u.sendable());
        // Of another shape: none.
        assert_eq!(attached(br#"{"attachment":{"id":"a"},"upload":{}}"#), None);
        assert_eq!(
            attached(br#"{"attachment":{"id":"a","kind":"k","media_type":"m","name":"n","size":1},"upload":{"url":"u","method":"PUT","headers":{"x":1}}}"#),
            None
        );
        // Only HTTPS, with a method that carries bytes.
        for (url, method) in [
            ("http://x/y", "PUT"),
            ("https://x/y", "GET"),
            ("file:///etc", "PUT"),
        ] {
            let u = Upload {
                url: url.into(),
                method: method.into(),
                headers: vec![],
            };
            assert!(!u.sendable(), "{url} {method}");
        }
    }

    #[test]
    fn the_tray_holds_five_and_send_waits_for_them() {
        let w = book();
        let mut f = Files::default();
        let ids: Vec<u64> = (0..5)
            .map(|i| {
                f.add(&w, &prepared(&format!("{i}.txt"), "text/plain", 1))
                    .unwrap()
                    .unwrap()
            })
            .collect();
        assert_eq!(f.room(), 0);
        assert_eq!(
            f.add(&w, &prepared("6.txt", "text/plain", 1)).unwrap(),
            None
        );
        assert_eq!(
            f.notice.as_deref(),
            Some("A message carries at most 5 files.")
        );
        assert!(f.uploading() && f.holds_send(false));
        let a = |id: &str| Attachment {
            id: id.into(),
            kind: "text".into(),
            media_type: "text/plain".into(),
            name: "x".into(),
            size: 1,
        };
        for (i, id) in ids.iter().enumerate() {
            f.settle(
                *id,
                if i == 4 {
                    State::Failed("no".into())
                } else {
                    State::Ready(a(&i.to_string()))
                },
            );
        }
        // One that didn't go up holds the message, and says why; tried again, it's going up, and once.
        assert!(f.holds_send(false));
        assert_eq!(f.failed(), Some("no"));
        assert_eq!(f.again(ids[4]).unwrap().name, f.files[4].name);
        assert!(f.uploading() && f.failed().is_none());
        assert!(f.again(ids[4]).is_none() && f.again(ids[0]).is_none());
        f.settle(ids[4], State::Failed("no".into()));
        // Up, its bytes aren't kept.
        assert!(f.files[0].kept.is_none() && f.files[4].kept.is_some());
        // Taken out, the message goes without it: the person's choice.
        let mut without = f.clone();
        without.remove(ids[4]);
        assert!(!without.holds_send(false));
        // While the agent works, ready files wait for a message of their own.
        assert!(f.holds_send(true));
        f.remove(ids[0]);
        let taken = f.take();
        assert_eq!(taken.len(), 3);
        assert_eq!(f.files.len(), 1, "the failed one stays");
        f.add(&w, &prepared("new.txt", "text/plain", 1)).unwrap();
        f.put_back(taken);
        assert_eq!(f.files[0].name, "1.txt");
        assert_eq!(f.files.last().unwrap().name, "new.txt");
        // Two trays joined can hold more than a message carries: the rest waits for the next one.
        let mut since = Files::default();
        for i in 0..PER_MESSAGE {
            let id = since
                .add(&w, &prepared(&format!("s{i}.txt"), "text/plain", 1))
                .unwrap()
                .unwrap();
            since.settle(id, State::Ready(a(&format!("s{i}"))));
        }
        f.take_in(since);
        let all = f.files.len();
        assert_eq!(f.take().len(), PER_MESSAGE);
        assert_eq!(f.files.len(), all - PER_MESSAGE);
        assert!(f.ready());
        assert_eq!(state_words(&w, &State::Uploading).unwrap(), "Uploading");
        assert_eq!(state_words(&w, &State::Ready(a("z"))).unwrap(), "Ready");
    }

    /// A photo picked in a tunnel: the network is back before its upload has failed, and no other change of network says so.
    #[test]
    fn a_file_goes_once_more_when_the_network_comes_back() {
        let w = book();
        let file = |n: &str| Prepared {
            name: n.into(),
            media_type: "image/jpeg".into(),
            data: vec![1],
            thumbnail: None,
        };
        let no = || State::Failed("no network".into());
        let mut f = Files::default();
        let ids: Vec<u64> = ["failed", "going", "up"]
            .iter()
            .map(|n| f.add(&w, &file(n)).unwrap().unwrap())
            .collect();
        assert!(f.settle(ids[0], no()).is_none(), "no network yet: it waits");
        let up = Attachment {
            id: "f1".into(),
            kind: "image".into(),
            name: "up".into(),
            media_type: "image/jpeg".into(),
            size: 1,
        };
        assert!(f.settle(ids[2], State::Ready(up)).is_none());
        // Back: the one that failed goes, the one on its way is remembered, the one that's up is left alone.
        let going = f.network_back();
        assert_eq!(going.iter().map(|g| g.0).collect::<Vec<_>>(), [ids[0]]);
        assert_eq!(f.files[0].state, State::Uploading);
        assert_eq!(f.settle(ids[1], no()).unwrap().name, "going");
        assert_eq!(
            f.files[1].state,
            State::Uploading,
            "still going up, and never said to have failed"
        );
        // Once: failing again, it waits and says why. So does the other, which had no change on its way.
        assert!(f.settle(ids[1], no()).is_none());
        assert!(f.settle(ids[0], no()).is_none());
        assert_eq!((&f.files[0].state, &f.files[1].state), (&no(), &no()));
        // Taken away while it goes: nothing is sent again.
        f.network_back();
        f.network_back();
        f.remove(ids[0]);
        assert!(f.settle(ids[0], no()).is_none());
    }
}
