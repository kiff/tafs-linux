//! The W3C `traceparent` each request to our own hosts carries, so one request can be followed
//! through tafs cloud, KIFF and the services behind them (work's `design/what-may-be-logged.md`,
//! sections 1 and 3): version `00`, a fresh 32-hex trace id, a fresh 16-hex parent id, flags `01`,
//! all lowercase, neither id all zeros, from the system's secure random for every request. Only
//! to KIFF's API and tafs cloud's two hosts, over https; never to storage, a download's link,
//! GitHub or planque. Never logged, never in a link. `tracestate` and `baggage` are never sent
//! anywhere: either can carry a vendor's data.

use rand_core::RngCore;

/// The header's name.
pub const HEADER: &str = "traceparent";

/// The headers never passed on: only a fresh `traceparent` of ours is ever sent.
pub const NEVER_PASSED_ON: [&str; 3] = [HEADER, "tracestate", "baggage"];

/// A fresh header value, from the system's secure random.
pub fn new() -> String {
    new_from(&mut |b: &mut [u8]| rand_core::OsRng.fill_bytes(b))
}

/// A fresh header value from `fill`: an id that comes out all zeros is drawn again.
pub fn new_from(fill: &mut dyn FnMut(&mut [u8])) -> String {
    let mut trace = [0u8; 16];
    let mut parent = [0u8; 8];
    loop {
        fill(&mut trace);
        if trace.iter().any(|&b| b != 0) {
            break;
        }
    }
    loop {
        fill(&mut parent);
        if parent.iter().any(|&b| b != 0) {
            break;
        }
    }
    format!("00-{}-{}-01", lower_hex(&trace), lower_hex(&parent))
}

fn lower_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Whether a request to `url` carries one: where the session's token may go
/// ([`crate::session::may_send_to`]), or tafs cloud's stream host, under the same rules.
pub fn goes_to(url: &str) -> bool {
    crate::session::may_send_to(url) || goes_to_stream(url, crate::stream::stream_host())
}

fn goes_to_stream(link: &str, stream: Option<&str>) -> bool {
    let (Ok(url), Some(stream)) = (url::Url::parse(link), stream) else {
        return false;
    };
    url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url
            .host_str()
            .is_some_and(|h| h.eq_ignore_ascii_case(stream))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(v: &str) -> bool {
        let p: Vec<&str> = v.split('-').collect();
        let hex = |s: &str, n: usize| {
            s.len() == n
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        p.len() == 4
            && p[0] == "00"
            && hex(p[1], 32)
            && hex(p[2], 16)
            && p[3] == "01"
            && p[1] != "0".repeat(32)
            && p[2] != "0".repeat(16)
    }

    #[test]
    fn a_new_one_is_the_w3c_shape_and_never_the_same_twice() {
        assert_eq!(HEADER, "traceparent");
        let mut made = std::collections::HashSet::new();
        let mut traces = std::collections::HashSet::new();
        for _ in 0..2000 {
            let v = new();
            assert!(shape(&v), "{v}");
            assert!(
                traces.insert(v.split('-').nth(1).unwrap().to_string()),
                "a trace id twice"
            );
            assert!(made.insert(v), "a header twice");
        }
    }

    #[test]
    fn an_id_that_comes_out_all_zeros_is_drawn_again() {
        let mut draws = 0;
        let v = new_from(&mut |b: &mut [u8]| {
            b.fill(if draws % 2 == 0 { 0 } else { 0xab });
            draws += 1;
        });
        assert_eq!(v, format!("00-{}-{}-01", "ab".repeat(16), "ab".repeat(8)));
        assert_eq!(draws, 4);
    }

    #[test]
    fn it_is_lowercase_hex_of_exactly_the_bytes_drawn() {
        let mut next = 0u8;
        let v = new_from(&mut |b: &mut [u8]| {
            for x in b.iter_mut() {
                *x = 0xf0u8.wrapping_add(next);
                next += 1;
            }
        });
        assert_eq!(v, "00-f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff-0001020304050607-01");
    }

    #[test]
    fn only_kiff_and_tafs_cloud_over_https_get_one() {
        for ours in [
            "https://api.kiff.dev/v1/me",
            "https://API.kiff.dev/v1/me",
            "https://cloud.tafs.kiff.dev/v1/tafs",
        ] {
            assert!(goes_to(ours), "{ours}");
        }
        assert!(goes_to_stream(
            "https://abc.lambda-url.eu-west-1.on.aws/v1/tafs/a/messages/stream",
            Some("abc.lambda-url.eu-west-1.on.aws")
        ));
        for other in [
            "https://api.github.com/repos/kiff/tafs-linux/releases/latest",
            "https://github.com/kiff/tafs-linux/releases",
            "https://storage.example/upload",
            "https://planque.kiff.dev/v1/connections",
            "http://cloud.tafs.kiff.dev/v1/tafs",
            "http://api.kiff.dev/v1/me",
            "https://api.kiff.dev:8443/v1/me",
            "https://someone@api.kiff.dev/v1/me",
            "https://notapi.kiff.dev/v1/me",
            "https://x.cloud.tafs.kiff.dev/v1/me",
            "https://cloud.tafs.kiff.dev.example.com/v1/me",
            "https://evil.example/api.kiff.dev",
            "not a link",
        ] {
            assert!(!goes_to(other), "{other}");
        }
        for other in [
            "http://abc.lambda-url.eu-west-1.on.aws/x",
            "https://xabc.lambda-url.eu-west-1.on.aws/x",
            "https://abc.lambda-url.eu-west-1.on.aws:444/x",
            "https://someone@abc.lambda-url.eu-west-1.on.aws/x",
            "https://someone:secret@abc.lambda-url.eu-west-1.on.aws/x",
            "https://:secret@abc.lambda-url.eu-west-1.on.aws/x",
        ] {
            assert!(
                !goes_to_stream(other, Some("abc.lambda-url.eu-west-1.on.aws")),
                "{other}"
            );
        }
        assert!(!goes_to_stream(
            "https://abc.lambda-url.eu-west-1.on.aws/x",
            None
        ));
    }
}
