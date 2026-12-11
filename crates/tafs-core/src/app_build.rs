//! This build, as it says itself to tafs cloud: `X-Tafs-App: linux/<x.y.z>` on every request to
//! tafs cloud, reads included, and on its stream, never to KIFF or anyone else. tafs cloud reads
//! it to serve only what this build can show (a call's turns in a chat, Talk itself), and fails
//! closed on a build it doesn't know.

/// The header's name.
pub const HEADER: &str = "X-Tafs-App";

/// This build's value: `linux/` and Cargo's version, three numbers.
pub fn value() -> String {
    value_of(crate::update::VERSION).unwrap_or_else(|| "linux/0".to_string())
}

/// `linux/<version>` for a version of one to four whole numbers, as tafs cloud compares them part
/// by part; None for anything else (a pre-release, a letter, a fifth part), so nothing that can't
/// be compared is sent.
pub fn value_of(version: &str) -> Option<String> {
    let parts: Vec<&str> = version.split('.').collect();
    let whole = |p: &&str| !p.is_empty() && p.len() <= 9 && p.bytes().all(|b| b.is_ascii_digit());
    (parts.len() <= 4 && parts.iter().all(whole)).then(|| format!("linux/{version}"))
}

/// Whether a request to `url` carries the header: HTTPS to exactly tafs cloud's host or its
/// stream host, nothing else (KIFF, GitHub, storage, a look-alike host).
pub fn sent_to(url: &str) -> bool {
    sent_to_hosts(
        url,
        crate::session::TAFS_CLOUD_HOST,
        crate::stream::stream_host(),
    )
}

fn sent_to_hosts(url: &str, cloud: &str, stream: Option<&str>) -> bool {
    let Ok(u) = url::Url::parse(url) else {
        return false;
    };
    let Some(host) = u.host_str() else {
        return false;
    };
    u.scheme() == "https"
        && (host.eq_ignore_ascii_case(cloud)
            || stream.is_some_and(|s| host.eq_ignore_ascii_case(s)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_build_says_linux_and_its_three_numbers() {
        assert_eq!(value(), format!("linux/{}", crate::update::VERSION));
        assert_eq!(crate::update::VERSION.split('.').count(), 3);
        assert_eq!(value_of("1.2.7").as_deref(), Some("linux/1.2.7"));
        assert_eq!(value_of("1.2.7.4").as_deref(), Some("linux/1.2.7.4"));
        for bad in [
            "1.2.7.4.5",
            "1.2.7-beta",
            "1..2",
            "",
            "v1.2",
            "1.2.x",
            "1234567890",
        ] {
            assert_eq!(value_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_tafs_cloud_and_its_stream_over_https_get_it() {
        let s = Some("stream.example.tafs");
        for yes in [
            "https://cloud.tafs.kiff.dev/v1/tafs",
            "https://CLOUD.tafs.kiff.dev/v1/app/words?lang=fr",
            "https://stream.example.tafs/v1/tafs/a/messages/stream",
        ] {
            assert!(sent_to_hosts(yes, "cloud.tafs.kiff.dev", s), "{yes}");
        }
        for no in [
            "http://cloud.tafs.kiff.dev/v1/tafs",
            "https://api.kiff.dev/v1/me",
            "https://notcloud.tafs.kiff.dev/v1/tafs",
            "https://x.cloud.tafs.kiff.dev/v1/tafs",
            "https://cloud.tafs.kiff.dev.example.com/v1/tafs",
            "https://xstream.example.tafs/v1",
            "https://api.github.com/repos/kiff/tafs-linux/releases/latest",
            "not a link",
        ] {
            assert!(!sent_to_hosts(no, "cloud.tafs.kiff.dev", s), "{no}");
        }
        assert!(!sent_to_hosts(
            "https://stream.example.tafs/v1",
            "cloud.tafs.kiff.dev",
            None
        ));
        assert!(sent_to("https://cloud.tafs.kiff.dev/v1/tafs"));
        if let Some(h) = crate::stream::stream_host() {
            assert!(sent_to(&format!("https://{h}/v1/tafs/a/messages/stream")));
        }
    }
}
