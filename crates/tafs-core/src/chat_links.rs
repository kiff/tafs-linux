//! A link in a chat's answer, as the iPad's `PageLinks`, `ChatLinks` and `PageLinkGuard` (kiff/tafs
//! docs/chat.md, "Links in an answer"). A link that isn't a clean `https` address, has a user or
//! password in it, hides a code point in its host, or goes to tafs' own scheme or services
//! ([`refusal`]) opens nothing, in any answer: "This link won't open", its whole address and
//! Cancel alone. A clean one always asks in a taf's answer, whose links may come from any page it
//! read; in Coach's it asks from a page turn or while the answer is still being written, and
//! otherwise opens at once. The question names the site the link really goes to on its own line
//! first ([`message`]), then the whole address.

use crate::words::{WordBook, WordsError};
use icu::properties::props::GeneralCategory;
use icu::properties::CodePointMapData;

/// Where a chat link is: in Coach's answer, from a page turn, or still being written; or in a
/// taf's answer, from a page turn or not. A taf's links may come from any page it read, so every
/// one asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkFrom {
    Answer,
    PageTurn,
    StillWriting,
    TafAnswer,
    TafPageTurn,
}

/// What a click on a chat link does: open it, ask first, or say it won't open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkStep {
    Open,
    Ask,
    Blocked,
}

/// Why a link doesn't open (the iPad's `ChatLinks.Refusal`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRefusal {
    /// Not a clean `https` address, one with a user or password in it, or one whose host hides a
    /// code point.
    NotSecure,
    /// tafs' own scheme or one of its services' domains.
    Own,
}

/// tafs' own scheme: a link with it opens tafs itself.
pub const OWN_SCHEMES: &[&str] = &["tafs"];

/// tafs' services' domains, subdomains included: KIFF's (the app's sign-in, approvals and API),
/// tafs cloud's (its stream's too) and planque's, as the iPad's `ChatLinks.ownDomains`. A link to
/// one acts on the owner's account in a browser (a sign-in or approval link), so a page can't
/// hand one over.
pub fn own_domains() -> Vec<String> {
    let planque = url::Url::parse(crate::planque::PLANQUE)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string));
    let mut d: Vec<String> = [
        "kiff.dev".to_string(),
        crate::session::TAFS_CLOUD_HOST.to_string(),
    ]
    .into_iter()
    .chain(crate::stream::stream_host().map(str::to_string))
    .chain(planque)
    .map(|h| h.to_lowercase())
    .collect();
    d.dedup();
    d
}

/// Hosts under which anyone can publish their own site, so the site is the label before them.
const SHARED_SUFFIXES: &[&str] = &[
    "github.io",
    "gitlab.io",
    "netlify.app",
    "vercel.app",
    "pages.dev",
    "workers.dev",
    "web.app",
    "firebaseapp.com",
    "herokuapp.com",
    "appspot.com",
    "blogspot.com",
    "azurewebsites.net",
    "cloudfront.net",
    "amazonaws.com",
    "glitch.me",
    "onrender.com",
    "fly.dev",
    "ngrok.io",
    "ngrok-free.app",
    "wordpress.com",
    "wixsite.com",
    "myshopify.com",
];

const SECOND_LEVELS: &[&str] = &[
    "co", "com", "net", "org", "gov", "edu", "ac", "or", "ne", "go", "gob", "nic", "ltd", "plc",
    "mil",
];

/// What a click does: never open what [`refusal`] refuses; in a taf's answer, always ask; in
/// Coach's, ask from a page turn or while it's still being written.
pub fn step(address: &str, from: LinkFrom) -> LinkStep {
    if refusal(address).is_some() {
        LinkStep::Blocked
    } else if from == LinkFrom::Answer {
        LinkStep::Open
    } else {
        LinkStep::Ask
    }
}

/// Why `address` won't open, or none when it would: tafs' own first, then anything not clean.
pub fn refusal(address: &str) -> Option<LinkRefusal> {
    if is_own(address) {
        return Some(LinkRefusal::Own);
    }
    let user = url::Url::parse(address)
        .map_or(true, |u| !u.username().is_empty() || u.password().is_some());
    (!opens(address) || user || hides_code_points(address)).then_some(LinkRefusal::NotSecure)
}

/// An `https` address with a host, and nothing in it that could make what's read differ from what
/// opens, as the iPad's `PageLinks.opens`: no control, format (a direction mark or override, an
/// isolate) or line-breaking character, as written or percent-decoded; no space as written; no
/// space in the host, decoded too; and no space but the plain one anywhere decoded. A
/// percent-encoded plain space in the path or query is fine: it's how a search address writes its
/// words. An escape that doesn't decode isn't clean: what can't be read never opens. Plain `http`
/// goes unencrypted; another scheme (`tel:`, `javascript:`, an app's) opens something other than a
/// page. An address whose host can't be read as written (no `://`) isn't clean either: what's
/// compared must be what opens.
pub fn opens(address: &str) -> bool {
    let Ok(u) = url::Url::parse(address) else {
        return false;
    };
    if u.scheme() != "https" || u.host_str().is_none_or(str::is_empty) {
        return false;
    }
    let Some(raw) = raw_host(address).filter(|h| !h.is_empty()) else {
        return false;
    };
    let (Some(host), Some(decoded)) = (decoded(raw), decoded(address)) else {
        return false;
    };
    !hides(address, true) && !hides(&host, true) && !hides(&decoded, false)
}

fn hides(text: &str, spaces: bool) -> bool {
    let categories = CodePointMapData::<GeneralCategory>::new();
    text.chars().any(|c| match categories.get(c) {
        GeneralCategory::Control
        | GeneralCategory::Format
        | GeneralCategory::LineSeparator
        | GeneralCategory::ParagraphSeparator => true,
        GeneralCategory::SpaceSeparator => spaces || c != ' ',
        _ => false,
    })
}

/// Whether the host holds a default-ignorable code point, as written or decoded: one a browser's
/// host parsing drops (a combining grapheme joiner, a variation selector, a Hangul filler). A real
/// site never needs one, so the address may read as one site and open another. A host escape that
/// doesn't decode hides what's behind it, so it counts.
pub fn hides_code_points(address: &str) -> bool {
    let Some(mut host) = raw_host(address)
        .filter(|h| !h.is_empty())
        .map(str::to_string)
    else {
        return false;
    };
    loop {
        if host.chars().any(default_ignorable) {
            return true;
        }
        let Some(d) = decoded(&host) else {
            return true;
        };
        if d == host {
            return false;
        }
        host = d;
    }
}

/// tafs' own scheme, or a host that's one of its domains or under one, compared as a browser
/// resolves it ([`comparable`]): the host as written, and the host as parsed, so an address
/// written another way still finds tafs' own.
pub fn is_own(address: &str) -> bool {
    let scheme = address.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    if scheme.is_some_and(|s| OWN_SCHEMES.contains(&s.as_str())) {
        return true;
    }
    let domains = own_domains();
    let own = |raw: Option<&str>| {
        raw.filter(|r| !r.is_empty()).is_some_and(|r| {
            let host = comparable(r);
            domains
                .iter()
                .any(|d| host == *d || host.ends_with(&format!(".{d}")))
        })
    };
    own(raw_host(address))
        || url::Url::parse(address).is_ok_and(|u| {
            own(u.host_str())
                || own(u
                    .host_str()
                    .map(|h| idna::domain_to_unicode(h).0)
                    .as_deref())
        })
}

/// A host as a browser would resolve it, for comparing: percent-escapes decoded until nothing
/// changes, compatibility forms folded (fullwidth letters), default-ignorable code points taken
/// out (a soft hyphen, a zero-width space, a word joiner, a byte-order mark, a grapheme joiner),
/// the other full stops a browser reads as dots made dots, lowercased, with no dot at either end.
pub fn comparable(raw: &str) -> String {
    let mut host = raw.to_string();
    while let Some(d) = decoded(&host).filter(|d| *d != host) {
        host = d;
    }
    let host = icu::normalizer::ComposingNormalizerBorrowed::new_nfkc().normalize(&host);
    let host: String = host
        .chars()
        .filter(|c| !default_ignorable(*c))
        .map(|c| match c {
            '\u{3002}' | '\u{FF0E}' | '\u{FF61}' => '.',
            c => c,
        })
        .collect();
    host.to_lowercase().trim_matches('.').to_string()
}

/// Unicode's Default_Ignorable_Code_Point (DerivedCoreProperties.txt): what a browser's host
/// parsing drops.
fn default_ignorable(c: char) -> bool {
    matches!(c as u32,
        0x00AD | 0x034F | 0x061C | 0x115F..=0x1160 | 0x17B4..=0x17B5 | 0x180B..=0x180F
        | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F
        | 0xFEFF | 0xFFA0 | 0xFFF0..=0xFFF8 | 0x1BCA0..=0x1BCA3 | 0x1D173..=0x1D17A
        | 0xE0000..=0xE0FFF)
}

/// The host as written in the address, escapes and all: after any user and before any port. None
/// without an authority.
fn raw_host(address: &str) -> Option<&str> {
    let rest = &address[address.find("://")? + 3..];
    let authority = rest
        .find(['/', '?', '#', '\\'])
        .map_or(rest, |end| &rest[..end]);
    let host = authority
        .rfind('@')
        .map_or(authority, |at| &authority[at + 1..]);
    if host.starts_with('[') {
        return Some(host.find(']').map_or(host, |close| &host[..=close]));
    }
    Some(match host.rfind(':') {
        Some(colon) if host[colon + 1..].bytes().all(|b| b.is_ascii_digit()) => &host[..colon],
        _ => host,
    })
}

/// One percent-decoding, as Foundation's `removingPercentEncoding`: none for an escape that isn't
/// one or bytes that aren't UTF-8.
fn decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(
                u8::from_str_radix(hex, 16)
                    .ok()
                    .filter(|_| hex.bytes().all(|b| b.is_ascii_hexdigit()))?,
            );
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The address as the question shows it: whole, and isolated left to right (U+2066 … U+2069), so
/// in Arabic, Hebrew or Urdu the sentence around it can't reorder its parts into an address that
/// isn't the one that opens. It's the serialized form, the one that's launched: a space or a
/// control inside it shows as its `%` code. Its host as `vectors/link-hosts.json` says: a host
/// whose every label is in one script ([`single_script`]) as its letters, with its punycode in
/// brackets after the whole address; one with a label that mixes scripts as punycode alone; an
/// ASCII host as it is. As written, isolated, when it doesn't parse.
pub fn shown(address: &str) -> String {
    let Ok(u) = url::Url::parse(address) else {
        return format!("\u{2066}{address}\u{2069}");
    };
    let serialized = u.to_string();
    format!(
        "\u{2066}{}\u{2069}",
        with_letters(&u, &serialized).unwrap_or(serialized)
    )
}

/// The serialized address with its punycode host shown as its letters and the punycode after it,
/// when every label of the host reads in one script; none otherwise (an ASCII host, a mixed label,
/// a label that doesn't decode).
fn with_letters(u: &url::Url, serialized: &str) -> Option<String> {
    let ascii = match u.host()? {
        url::Host::Domain(d) => d,
        _ => return None,
    };
    let (letters, decoded) = idna::domain_to_unicode(ascii);
    if decoded.is_err() || letters == ascii || !letters.split('.').all(single_script) {
        return None;
    }
    // The host's place in the serialized address, as the parser placed it: after the scheme's
    // "//" and any user info, never a copy of the host written into the user info.
    let at = u[..url::Position::BeforeHost].len();
    if serialized.get(at..at + ascii.len()) != Some(ascii) {
        return None;
    }
    Some(format!(
        "{}{letters}{} ({ascii})",
        &serialized[..at],
        &serialized[at + ascii.len()..]
    ))
}

/// A link's whole host in the form every app shows where a link really goes (the host half of
/// `vectors/link-hosts.json`): every label in one script as its letters with its punycode in
/// brackets; a label mixing scripts, in a script not listed, or that doesn't decode, as punycode
/// alone; an ASCII host, or an address by number, as it is. None for an address with no host.
pub fn host_shown(u: &url::Url) -> Option<String> {
    let ascii = match u.host()? {
        url::Host::Domain(d) => d,
        _ => return u.host_str().map(str::to_string),
    };
    let (letters, decoded) = idna::domain_to_unicode(ascii);
    if decoded.is_err() || letters == ascii || !letters.split('.').all(single_script) {
        return Some(ascii.to_string());
    }
    Some(format!("{letters} ({ascii})"))
}

/// The most characters a bare address shows in the chat (the iPad's `ChatLinks.cap`).
pub const CAP: usize = 64;

/// A bare address as the chat shows it, as the iPad's `ChatLinks.shown`: the host first
/// ([`host`]), the path percent-decoded without its last slash, the query as "?…", no direction
/// mark, control, format or line-breaking character, and at most [`CAP`] characters as a reader
/// counts them, cut with "…". Display words only: what opens is the address itself. As written
/// when it doesn't parse.
pub fn readable(address: &str) -> String {
    let Ok(u) = url::Url::parse(address) else {
        return address.to_string();
    };
    let mut path = decoded(u.path()).unwrap_or_else(|| u.path().to_string());
    if path.ends_with('/') {
        path.pop();
    }
    let mut out = host(address).unwrap_or_else(|| u.to_string()) + &path;
    if u.query().is_some() {
        out.push_str("?\u{2026}");
    }
    // Counted and kept as the iPad's Characters (grapheme clusters): one with a hidden code point
    // in it is left out whole, and the cap never cuts one in two.
    let categories = CodePointMapData::<GeneralCategory>::new();
    let text = crate::words::without_direction(&out);
    let breaks: Vec<usize> = icu::segmenter::GraphemeClusterSegmenter::new()
        .segment_str(&text)
        .collect();
    let kept: Vec<&str> = breaks
        .windows(2)
        .map(|w| &text[w[0]..w[1]])
        .filter(|character| {
            !character.chars().any(|c| {
                matches!(
                    categories.get(c),
                    GeneralCategory::Control
                        | GeneralCategory::Format
                        | GeneralCategory::LineSeparator
                        | GeneralCategory::ParagraphSeparator
                )
            })
        })
        .collect();
    if kept.len() > CAP {
        kept[..CAP - 1].concat() + "\u{2026}"
    } else {
        kept.concat()
    }
}

/// What a bare address leaves off its end: the sentence's own punctuation after it.
pub const TRIMMED: &str = ".,;:!?'\"";

/// Each bare `https://` address in `text`, as the iPad's `ChatLinks.bare`: its byte range, up to
/// a space, an angle bracket, a quote, a backtick or a bracket, without the sentence's own
/// punctuation after it. Only one that parses.
pub fn bare(text: &str) -> Vec<(usize, usize)> {
    const SCHEME: &str = "https://";
    let mut found = Vec::new();
    let mut i = 0;
    while let Some(at) = text[i..].char_indices().find_map(|(k, _)| {
        text.get(i + k..i + k + SCHEME.len())
            .filter(|s| s.eq_ignore_ascii_case(SCHEME))
            .map(|_| i + k)
    }) {
        let after = at + SCHEME.len();
        let mut end = text[after..]
            .find(|c: char| c.is_whitespace() || "<>\"'`[]()".contains(c))
            .map_or(text.len(), |k| after + k);
        while end > after && text[..end].ends_with(|c: char| TRIMMED.contains(c)) {
            end -= 1;
        }
        if end > after && url::Url::parse(&text[at..end]).is_ok() {
            found.push((at, end));
            i = end;
        } else {
            i = after;
        }
    }
    found
}

/// The address that opens, serialized as the question shows it: none for one [`refusal`] refuses.
/// The last check before anything opens.
pub fn opening(address: &str) -> Option<String> {
    if refusal(address).is_some() {
        return None;
    }
    url::Url::parse(address).ok().map(|u| u.to_string())
}

/// The host as the question shows it, as the iPad's `ChatLinks.host`: lowercased, a label in one
/// script as it reads, one that mixes scripts in punycode, no "www.". None for an address with no
/// host.
pub fn host(address: &str) -> Option<String> {
    let u = url::Url::parse(address).ok()?;
    let encoded = u.host_str().filter(|h| !h.is_empty())?.to_lowercase();
    let host = encoded
        .split('.')
        .map(|l| match l.strip_prefix("xn--") {
            Some(_) => {
                let (unicode, ok) = idna::domain_to_unicode(l);
                if ok.is_ok() && single_script(&unicode) {
                    unicode
                } else {
                    l.to_string()
                }
            }
            None => l.to_string(),
        })
        .collect::<Vec<_>>()
        .join(".");
    Some(match host.strip_prefix("www.") {
        Some(rest) if !rest.is_empty() => rest.to_string(),
        _ => host,
    })
}

/// A link's words as the chat draws them, as the iPad's `ChatLinks.linked`: words that read as the
/// address or host it opens are shown as the readable address; words that name another site keep
/// the real one after them, in brackets; any other words are as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkWords {
    AsWritten,
    Readable(String),
    Noted(String),
}

/// What a link's words (`words`, its formatting left off) say about the address it opens.
pub fn link_words(words: &str, address: &str) -> LinkWords {
    let (Some(target), Some(named)) = (host(address), named_host(words)) else {
        return LinkWords::AsWritten;
    };
    if registrable(&named) == registrable(&target) {
        LinkWords::Readable(readable(address))
    } else {
        LinkWords::Noted(registrable(&target))
    }
}

/// Words that read as an address or a host (`otto.de`, `https://otto.de/x`), and the host they
/// name, no "www.", as the iPad's `ChatLinks.namedHost`: an optional scheme and user, a host of two
/// labels or more and an optional dot, port and path, nothing else.
pub fn named_host(words: &str) -> Option<String> {
    // A character the reader can't see is left out first, so it can't stop the host being read
    // and the real site's note with it: `paypal<soft hyphen>.com` names paypal.com.
    let categories = CodePointMapData::<GeneralCategory>::new();
    let seen: String = words
        .chars()
        .filter(|&c| {
            !default_ignorable(c)
                && !matches!(categories.get(c), GeneralCategory::Format)
                && !(matches!(categories.get(c), GeneralCategory::Control) && !c.is_whitespace())
        })
        .collect();
    let w = seen.trim().to_lowercase();
    let mut rest = w.as_str();
    // A scheme is left off only where the words start with one; otherwise they're read whole,
    // so a `://` later in a path doesn't hide the host before it.
    if let Some(at) = rest.find("://") {
        let mut chars = rest[..at].chars();
        if chars.next().is_some_and(|c| c.is_ascii_lowercase())
            && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+.-".contains(c))
        {
            rest = &rest[at + 3..];
        }
    }
    if let Some(at) = rest.find('@') {
        let user = &rest[..at];
        if !user.is_empty() && !user.contains(|c: char| c == '/' || c.is_whitespace()) {
            rest = &rest[at + 1..];
        }
    }
    let run = rest
        .find(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(rest.len());
    let (host, mut after) = (
        rest[..run].strip_suffix('.').unwrap_or(&rest[..run]),
        &rest[run..],
    );
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 || labels.iter().any(|l| l.is_empty()) {
        return None;
    }
    if let Some(port) = after.strip_prefix(':') {
        let digits = port
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(port.len());
        if digits == 0 {
            return None;
        }
        after = &port[digits..];
    }
    let path_ok = after.is_empty()
        || (after.starts_with(['/', '?', '#']) && !after.contains(char::is_whitespace));
    if !path_ok {
        return None;
    }
    Some(host.strip_prefix("www.").unwrap_or(host).to_string())
}

/// The part of a host someone registered, which is what the owner should read: its last two
/// labels, or three under a country's second level (`shop.co.uk`) or a host anyone can publish
/// under (`someone.github.io`). An IP address is itself.
pub fn registrable(host: &str) -> String {
    let labels: Vec<&str> = host.split('.').filter(|l| !l.is_empty()).collect();
    let n = labels.len();
    if n <= 2 || labels.iter().all(|l| l.bytes().all(|b| b.is_ascii_digit())) {
        return host.to_string();
    }
    let shared = SHARED_SUFFIXES.contains(&format!("{}.{}", labels[n - 2], labels[n - 1]).as_str());
    let take = if shared || (labels[n - 1].len() == 2 && SECOND_LEVELS.contains(&labels[n - 2])) {
        3
    } else {
        2
    };
    labels[n - take..].join(".")
}

/// Whether a host label's letters are all in one script (digits and hyphens go with any). Han,
/// kana and Hangul count as one, as Japanese and Korean names mix them. A letter in no script
/// listed here counts as mixing.
pub fn single_script(label: &str) -> bool {
    let mut seen = None;
    for c in label.chars() {
        if c.is_ascii() && !c.is_ascii_alphabetic() {
            continue;
        }
        let Some(s) = script(c as u32) else {
            return false;
        };
        if seen.is_some_and(|x| x != s) {
            return false;
        }
        seen = Some(s);
    }
    true
}

fn script(v: u32) -> Option<u8> {
    Some(match v {
        0x41..=0x5A | 0x61..=0x7A | 0xC0..=0x24F | 0x1E00..=0x1EFF => 1, // Latin
        0x370..=0x3FF | 0x1F00..=0x1FFF => 2,                            // Greek
        0x400..=0x52F => 3,                                              // Cyrillic
        0x530..=0x58F => 4,                                              // Armenian
        0x590..=0x5FF => 5,                                              // Hebrew
        0x600..=0x6FF | 0x750..=0x77F => 6,                              // Arabic
        0x900..=0x97F => 7,                                              // Devanagari
        0x980..=0x9FF => 8,                                              // Bengali
        0xE00..=0xE7F => 9,                                              // Thai
        0x10A0..=0x10FF => 10,                                           // Georgian
        0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xAC00..=0xD7AF => 11, // Han, kana, Hangul
        _ => return None,
    })
}

/// "Open this link?" (`chat.link_confirm_title`).
pub fn title(w: &WordBook) -> Result<String, WordsError> {
    w.line("chat.link_confirm_title")
}

/// The question's line, by where the link is, the address [`shown`]: from a page Coach read
/// (`chat.link_confirm_body`), in Coach's answer still being written (`chat.link_confirm_body_live`),
/// from a page a taf read (`chat.link_confirm_body_taf`), or any other link in a taf's answer
/// (`chat.link_confirm_body_plain`).
pub fn body(w: &WordBook, address: &str, from: LinkFrom) -> Result<String, WordsError> {
    let key = match from {
        LinkFrom::StillWriting => "chat.link_confirm_body_live",
        LinkFrom::TafPageTurn => "chat.link_confirm_body_taf",
        LinkFrom::TafAnswer => "chat.link_confirm_body_plain",
        LinkFrom::Answer | LinkFrom::PageTurn => "chat.link_confirm_body",
    };
    w.get(key, &[("address", &shown(address))])
}

/// "This link won't open" (`chat.link_blocked_title`).
pub fn blocked_title(w: &WordBook) -> Result<String, WordsError> {
    w.line("chat.link_blocked_title")
}

/// Why it won't open, the address [`shown`]: a chat never opens tafs itself
/// (`chat.link_blocked_self_body`), else tafs opens only secure web pages from a chat
/// (`chat.link_blocked_body`).
pub fn blocked_body(w: &WordBook, address: &str) -> Result<String, WordsError> {
    let key = if refusal(address) == Some(LinkRefusal::Own) {
        "chat.link_blocked_self_body"
    } else {
        "chat.link_blocked_body"
    };
    w.get(key, &[("address", &shown(address))])
}

/// What the dialog says: the site the link really goes to on its own line first, left to right
/// (the registrable part of the host after any user, so a long path, a subdomain or the link's
/// words can't hide it), then why it won't open or the question's line. Only the line, with no
/// site, for an address with no host.
pub fn message(w: &WordBook, address: &str, from: LinkFrom) -> Result<String, WordsError> {
    let line = if step(address, from) == LinkStep::Blocked {
        blocked_body(w, address)?
    } else {
        body(w, address, from)?
    };
    Ok(match host(address) {
        Some(h) => format!("\u{2066}{}\u{2069}\n\n{line}", registrable(&h)),
        None => line,
    })
}

/// "Open" (`chat.link_confirm_open`), only for an address [`refusal`] lets open; else none, and
/// Cancel alone.
pub fn open(w: &WordBook, address: &str) -> Result<Option<String>, WordsError> {
    match refusal(address) {
        None => w.line("chat.link_confirm_open").map(Some),
        Some(_) => Ok(None),
    }
}

#[cfg(test)]
mod tests;
