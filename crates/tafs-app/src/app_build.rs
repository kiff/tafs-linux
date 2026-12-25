//! Every request this app makes goes through one agent builder, [`builder`] or
//! [`builder_to_our_hosts`], whose middleware adds `X-Tafs-App` (tafs_core::app_build) to the
//! ones that go to tafs cloud, and to no other. An agent made by [`builder_to_our_hosts`] follows
//! no redirect, and puts a fresh `traceparent` (tafs_core::trace) on each request to KIFF or tafs
//! cloud: ureq keeps a request's headers on a redirect, so only an agent that follows none may
//! carry a trace.

use tafs_core::app_build::{sent_to, value, HEADER};

/// Adds this build's `X-Tafs-App` to a request to tafs cloud. Only here: ureq keeps every
/// `X-` header it's given, so one set anywhere else would be sent twice. With `traces`, adds a
/// fresh `traceparent` to a request to KIFF or tafs cloud, replacing any set before.
struct Carrier {
    traces: bool,
}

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
        let request = if self.traces && tafs_core::trace::goes_to(request.url()) {
            request.set(tafs_core::trace::HEADER, &tafs_core::trace::new())
        } else {
            request
        };
        next.handle(request)
    }
}

/// An agent for anywhere (GitHub's releases): ureq's builder with [`Carrier`], and no trace.
pub fn builder() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new().middleware(Carrier { traces: false })
}

/// An agent for KIFF and tafs cloud (and the links they give): no redirect followed, and a fresh
/// trace on each request to KIFF or tafs cloud.
pub fn builder_to_our_hosts() -> ureq::AgentBuilder {
    ureq::AgentBuilder::new()
        .redirects(0)
        .middleware(Carrier { traces: true })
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

    fn traces(agent: ureq::AgentBuilder, url: &str, set: Option<&str>) -> Vec<String> {
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let agent = agent.middleware(Seen(seen.clone())).build();
        let mut r = agent.get(url);
        if let Some(v) = set {
            r = r.set("traceparent", v);
        }
        let _ = r.call();
        let got = seen.lock().unwrap();
        got.iter()
            .filter(|(n, _)| n == "traceparent")
            .map(|(_, v)| v.clone())
            .collect()
    }

    fn w3c(v: &str) -> bool {
        let p: Vec<&str> = v.split('-').collect();
        let hex = |s: &str, n: usize| {
            s.len() == n
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        };
        p.len() == 4 && p[0] == "00" && hex(p[1], 32) && hex(p[2], 16) && p[3] == "01"
    }

    const OURS: [&str; 3] = [
        "https://api.kiff.dev/v1/me",
        "https://cloud.tafs.kiff.dev/v1/tafs",
        "https://cloud.tafs.kiff.dev/v1/tafs/a/messages",
    ];

    #[test]
    fn each_request_to_kiff_or_tafs_cloud_carries_a_fresh_trace_once() {
        let mut made = std::collections::HashSet::new();
        let mut ours: Vec<String> = OURS.iter().map(|u| u.to_string()).collect();
        if let Some(h) = tafs_core::stream::stream_host() {
            ours.push(format!("https://{h}/v1/tafs/a/messages/stream"));
        }
        for url in &ours {
            for _ in 0..3 {
                let got = traces(builder_to_our_hosts(), url, None);
                assert_eq!(got.len(), 1, "{url}: {got:?}");
                assert!(w3c(&got[0]), "{url}: {}", got[0]);
                assert!(made.insert(got[0].clone()), "{url}: the same trace twice");
            }
        }
        // One set before is replaced, never sent beside ours.
        let before = "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01";
        let got = traces(builder_to_our_hosts(), OURS[0], Some(before));
        assert_eq!(got.len(), 1, "{got:?}");
        assert_ne!(got[0], before);
    }

    #[test]
    fn no_other_host_and_no_agent_that_follows_redirects_gets_one() {
        for url in [
            "https://api.github.com/repos/kiff/tafs-linux/releases/latest",
            "https://storage.example/upload",
            "https://planque.kiff.dev/v1/connections",
            "http://cloud.tafs.kiff.dev/v1/tafs",
            "https://api.kiff.dev:8443/v1/me",
            "https://x.cloud.tafs.kiff.dev/v1/me",
        ] {
            assert!(
                traces(builder_to_our_hosts(), url, None).is_empty(),
                "{url}"
            );
        }
        // builder() is for anywhere, follows redirects, and sends no trace even to our hosts.
        for url in OURS {
            assert!(traces(builder(), url, None).is_empty(), "{url}");
        }
    }

    #[test]
    fn a_real_request_to_our_hosts_agent_follows_no_redirect() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf).unwrap();
            s.write_all(
                b"HTTP/1.1 302 Found\r\nLocation: https://storage.example/x\r\nContent-Length: 0\r\n\r\n",
            )
            .unwrap();
            // Only one request ever comes: a followed redirect would go elsewhere, or come back.
            listener.set_nonblocking(true).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
            1 + usize::from(listener.accept().is_ok())
        });
        let answer = builder_to_our_hosts()
            .build()
            .get(&format!("http://127.0.0.1:{port}/"))
            .call();
        assert_eq!(server.join().unwrap(), 1);
        match answer {
            Ok(r) => assert_eq!(r.status(), 302),
            Err(ureq::Error::Status(code, _)) => assert_eq!(code, 302),
            Err(e) => panic!("followed or failed: {e}"),
        }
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
                    assert!(
                        !code.to_ascii_lowercase().contains("\"traceparent\"")
                            && !code.to_ascii_lowercase().contains("\"tracestate\"")
                            && !code.to_ascii_lowercase().contains("\"baggage\"")
                            && !code.contains("trace::new()")
                            && !code.contains("trace::HEADER"),
                        "{name}:{}: the trace is made and set only here",
                        i + 1
                    );
                    if let Some(at) = code.find(".redirects(") {
                        assert!(
                            code[at..].starts_with(".redirects(0)"),
                            "{name}:{}: an agent that follows redirects",
                            i + 1
                        );
                    }
                    if code.contains("app_build::builder()")
                        || code.contains("app_build::builder_to_our_hosts()")
                    {
                        found += 1;
                    }
                    if code.contains("app_build::builder()") {
                        assert_eq!(
                            name, "update.rs",
                            "only the update check goes beyond our hosts"
                        );
                    }
                }
            }
        }
        assert_eq!(found, 8, "every agent of the app");
    }
}
