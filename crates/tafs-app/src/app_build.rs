//! Every request this app makes goes through one agent builder, [`builder`], whose middleware
//! adds `X-Tafs-App` (tafs_core::app_build) to the ones that go to tafs cloud, and to no other.

use tafs_core::app_build::{sent_to, value, HEADER};

/// Adds this build's `X-Tafs-App` to a request to tafs cloud. Only here: ureq keeps every
/// `X-` header it's given, so one set anywhere else would be sent twice.
struct Carrier;

impl ureq::Middleware for Carrier {
    fn handle(
        &self,
        request: ureq::Request,
        next: ureq::MiddlewareNext,
    ) -> Result<ureq::Response, ureq::Error> {
        let request = if sent_to(request.url()) && request.header(HEADER).is_none() {
            request.set(HEADER, &value())
        } else {
            request
        };
        next.handle(request)
    }
}

/// The app's only way to make an agent: ureq's builder with [`Carrier`].
pub fn builder() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new().middleware(Carrier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    /// A middleware after Carrier that answers itself, so nothing leaves this computer: the
    /// headers the request would have gone with, in order.
    struct Seen(std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>);

    impl ureq::Middleware for Seen {
        fn handle(
            &self,
            request: ureq::Request,
            _: ureq::MiddlewareNext,
        ) -> Result<ureq::Response, ureq::Error> {
            let mut got = self.0.lock().unwrap();
            for name in request.header_names() {
                for v in request.all(&name) {
                    got.push((name.to_ascii_lowercase(), v.to_string()));
                }
            }
            ureq::Response::new(204, "No Content", "")
        }
    }

    fn sent(method: &str, url: &str, set: Option<&str>) -> Vec<String> {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let agent = builder().middleware(Seen(seen.clone())).build();
        let mut r = agent.request(method, url);
        if let Some(v) = set {
            r = r.set(HEADER, v);
        }
        let _ = r.call();
        let got = seen.lock().unwrap();
        got.iter()
            .filter(|(n, _)| n == "x-tafs-app")
            .map(|(_, v)| v.clone())
            .collect()
    }

    #[test]
    fn tafs_cloud_hears_this_build_on_reads_and_sends_and_nobody_else_does() {
        let me = value();
        assert_eq!(
            sent("GET", "https://cloud.tafs.kiff.dev/v1/tafs", None),
            vec![me.clone()]
        );
        assert_eq!(
            sent(
                "POST",
                "https://cloud.tafs.kiff.dev/v1/tafs/a/messages",
                None
            ),
            vec![me.clone()]
        );
        if let Some(h) = tafs_core::stream::stream_host() {
            assert_eq!(
                sent(
                    "POST",
                    &format!("https://{h}/v1/tafs/a/messages/stream"),
                    None
                ),
                vec![me.clone()]
            );
        }
        for url in [
            "https://api.kiff.dev/v1/me",
            "https://api.github.com/repos/x/y/releases/latest",
            "http://cloud.tafs.kiff.dev/v1/tafs",
        ] {
            assert!(sent("GET", url, None).is_empty(), "{url}");
        }
        // Said once, whatever a caller set.
        assert_eq!(
            sent(
                "GET",
                "https://cloud.tafs.kiff.dev/v1/tafs",
                Some("linux/9.9.9")
            )
            .len(),
            1
        );
    }

    #[test]
    fn a_real_request_carries_it_once() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let n = s.read(&mut buf).unwrap();
            s.write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n")
                .unwrap();
            String::from_utf8_lossy(&buf[..n]).to_string()
        });
        // Plain http to a local server isn't tafs cloud: nothing is added.
        let _ = builder()
            .build()
            .get(&format!("http://127.0.0.1:{port}/"))
            .call();
        let head = server.join().unwrap().to_ascii_lowercase();
        assert!(!head.contains("x-tafs-app"), "{head}");
    }

    #[test]
    fn every_agent_in_the_app_is_made_by_builder() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = 0;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let whole = std::fs::read_to_string(&path).unwrap();
            // The app's own code: a test module's agents talk to a local server only.
            let text = whole
                .split("\n#[cfg(test)]\nmod tests")
                .next()
                .unwrap_or_default();
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            for (i, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if name != "app_build.rs" {
                    assert!(
                        !code.contains("AgentBuilder::new"),
                        "{name}:{}: an agent made without app_build::builder",
                        i + 1
                    );
                    assert!(
                        !code.contains("ureq::agent()")
                            && !code.contains("ureq::get(")
                            && !code.contains("ureq::post(")
                            && !code.contains("ureq::request("),
                        "{name}:{}: a request made without app_build::builder",
                        i + 1
                    );
                    assert!(
                        !code.contains("X-Tafs-App")
                            && !code.to_ascii_lowercase().contains("\"x-tafs-app\""),
                        "{name}:{}: the header is set only here",
                        i + 1
                    );
                    if code.contains("app_build::builder()") {
                        found += 1;
                    }
                }
            }
        }
        assert_eq!(found, 7, "every agent of the app");
    }
}
