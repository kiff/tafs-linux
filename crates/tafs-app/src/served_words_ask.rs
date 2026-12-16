//! tafs cloud's served words (`GET /v1/app/words?lang=`, asked with no session), at the window's
//! first activation and when it comes back, at most once an hour (`served_words::due`), with the
//! kept version as `If-None-Match`. A new pack is kept for the next launch
//! (`served_words::at_open`): nothing on screen changes under the person.

use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use tafs_core::served_words;

static LAST_ASKED: Mutex<Option<SystemTime>> = Mutex::new(None);

/// Where the packs are kept between launches.
pub fn folder() -> PathBuf {
    gtk::glib::user_cache_dir().join("tafs").join("words")
}

/// Asks tafs cloud on its own thread when an ask is due; never more than once an hour.
pub fn ask_if_due(lang: &str) {
    {
        let mut last = LAST_ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let now = SystemTime::now();
        if !served_words::due(*last, now) {
            return;
        }
        *last = Some(now);
    }
    let lang = lang.to_string();
    std::thread::spawn(move || ask(&lang));
}

/// Its own agent: no session goes with it, no redirect is followed, and no answer past the pack's
/// cap is read.
fn ask(lang: &str) {
    let folder = folder();
    let agent = crate::app_build::builder_to_our_hosts()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(20))
        .redirects(0)
        .user_agent("tafs-linux")
        .try_proxy_from_env(true)
        .build();
    let url = format!(
        "{}{}",
        tafs_core::home::TAFS_CLOUD,
        served_words::request_path(lang)
    );
    let mut request = agent.get(&url);
    if let Some(tag) = served_words::if_none_match(served_words::load(&folder, lang).as_ref()) {
        request = request.set("If-None-Match", &tag);
    }
    let (status, body) = match request.call() {
        Ok(answer) => {
            let status = answer.status();
            let mut body = Vec::new();
            if status != 304
                && answer
                    .into_reader()
                    .take(served_words::MOST_BYTES as u64 + 1)
                    .read_to_end(&mut body)
                    .is_err()
            {
                return;
            }
            (status, body)
        }
        Err(ureq::Error::Status(status, _)) => (status, Vec::new()),
        Err(_) => return,
    };
    served_words::answered(&folder, lang, status, &body);
}

#[cfg(test)]
mod tests {
    /// The ask goes to tafs cloud alone, with no session, follows no redirect, reads no answer
    /// past the cap, and asks at most once an hour.
    #[test]
    fn the_ask_carries_no_session_and_reads_at_most_the_cap() {
        let this = include_str!("served_words_ask.rs");
        let this = &this[..this.find("#[cfg(test)]").unwrap()];
        assert!(this.contains(".redirects(0)"));
        assert!(this.contains("tafs_core::home::TAFS_CLOUD,"));
        assert!(this.contains(".take(served_words::MOST_BYTES as u64 + 1)"));
        assert!(this.contains("if !served_words::due(*last, now) {"));
        assert!(!this.contains("Authorization"));
        assert!(!this.contains("Bearer"));
    }

    /// The app opens with the kept pack laid over its words before the window is made, and a
    /// screenshot draws the build's own; it asks again on each activation, never for a screenshot.
    #[test]
    fn the_app_lays_the_kept_pack_at_launch_and_asks_on_each_return() {
        let main = include_str!("main.rs");
        let opened = main
            .find("Ok(w) if o.screenshot.is_none() => Rc::new(tafs_core::served_words::at_open(")
            .unwrap();
        assert!(main[opened..].starts_with(
            "Ok(w) if o.screenshot.is_none() => Rc::new(tafs_core::served_words::at_open(\n            w,\n            &served_words_ask::folder(),\n            &root,"
        ));
        let window = main.find("adw::ApplicationWindow::builder()").unwrap();
        assert!(opened < window);
        let asks = main
            .find("served_words_ask::ask_if_due(&asked_in);")
            .unwrap();
        assert!(main[window..asks].contains("if !screenshot {"));
        assert!(main[window..asks].contains("window.connect_is_active_notify("));
    }
}
