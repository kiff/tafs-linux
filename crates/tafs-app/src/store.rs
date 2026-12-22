//! The kept session, sealed in the person's keyring (the Secret Service: GNOME Keyring, KWallet,
//! KeePassXC), as the iPad keeps its session in the Keychain. Another user on this computer
//! can't read it, and it's unlocked with the person's own sign-in.

use std::collections::HashMap;

use tafs_core::keys::DeviceKey;
use tafs_core::session::KeptSession;

const LABEL: &str = "tafs: KIFF session";
const DEVICE_LABEL: &str = "tafs: device key";

fn attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([("application", "dev.kiff.tafs"), ("kind", "kiff-session")])
}

/// This computer's device key: its own item, apart from the session, so signing out never takes
/// it (`clear` matches the session's attributes only).
fn device_attributes() -> HashMap<&'static str, &'static str> {
    HashMap::from([
        ("application", "dev.kiff.tafs"),
        ("kind", "kiff-device-key"),
    ])
}

/// Why the keyring refused, without anything that could hold a path or a secret.
#[derive(Debug, Clone)]
pub struct StoreError(pub &'static str);

fn run<T>(f: impl std::future::Future<Output = Result<T, oo7::Error>>) -> Result<T, StoreError> {
    futures_lite::future::block_on(f).map_err(|e| {
        StoreError(match e {
            oo7::Error::File(_) => "keyring file",
            oo7::Error::DBus(_) => "Secret Service",
        })
    })
}

/// The session kept here, if one is there and still good.
pub fn load(now: i64) -> Option<KeptSession> {
    run(async {
        let keyring = oo7::Keyring::new().await?;
        let _ = keyring.unlock().await;
        let items = keyring.search_items(&attributes()).await?;
        for item in items {
            let secret = item.secret().await?;
            if let Ok(text) = std::str::from_utf8(secret.as_bytes()) {
                if let Some(s) = KeptSession::read(text, now) {
                    return Ok(Some(s));
                }
            }
        }
        Ok(None)
    })
    .ok()
    .flatten()
}

/// Keeps a session, then reads it back: a keyring that refuses is an error, never a session
/// that's gone at the next launch.
pub fn save(session: &KeptSession, now: i64) -> Result<(), StoreError> {
    let json = session.to_json();
    run(async {
        let keyring = oo7::Keyring::new().await?;
        let _ = keyring.unlock().await;
        keyring
            .create_item(LABEL, &attributes(), json.as_bytes(), true)
            .await
    })?;
    match load(now) {
        Some(back) if back == *session => Ok(()),
        _ => Err(StoreError("read back")),
    }
}

/// Whether the keyring takes a session, asked before a pairing shows its code
/// (`SecretStore.checkWritable`, tafs-macos #30): the session kept is written over itself, or,
/// with none, an empty item is written, read back and deleted. A keyring that refuses stops the
/// pairing there: no code, no claim, and nothing for the phone to approve.
pub fn check_writable(now: i64) -> Result<(), StoreError> {
    if let Some(kept) = load(now) {
        return save(&kept, now);
    }
    const PROBE: &[u8] = b"{}";
    let back = run(async {
        let keyring = oo7::Keyring::new().await?;
        let _ = keyring.unlock().await;
        keyring
            .create_item(LABEL, &attributes(), PROBE, true)
            .await?;
        let mut found = false;
        for item in keyring.search_items(&attributes()).await? {
            found |= item.secret().await?.as_bytes() == PROBE;
        }
        keyring.delete(&attributes()).await?;
        Ok(found)
    })?;
    if back {
        Ok(())
    } else {
        Err(StoreError("read back"))
    }
}

/// This computer's device key, if one is kept: what a sign-in here signs in with, so KIFF finds
/// the same device again (it looks a key up among the person's live devices). Read off the main
/// thread.
pub fn device_key() -> Option<DeviceKey> {
    let text = run(async {
        let keyring = oo7::Keyring::new().await?;
        let _ = keyring.unlock().await;
        for item in keyring.search_items(&device_attributes()).await? {
            let secret = item.secret().await?;
            if let Ok(text) = std::str::from_utf8(secret.as_bytes()) {
                return Ok(Some(text.to_string()));
            }
        }
        Ok(None)
    })
    .ok()
    .flatten()?;
    DeviceKey::from_kept(&text)
}

/// Keeps `key` as this computer's device key, in place of any kept before.
pub fn keep_device_key(key: &DeviceKey) -> Result<(), StoreError> {
    let text = key.to_kept();
    run(async {
        let keyring = oo7::Keyring::new().await?;
        let _ = keyring.unlock().await;
        keyring
            .create_item(DEVICE_LABEL, &device_attributes(), text.as_bytes(), true)
            .await
    })
}

/// Forgets the session (sign out, or a session KIFF ended): the token and the session's own key
/// leave the keyring. This computer's device key stays (`device_key`), as the phones and the Mac
/// keep theirs: sign-out ends the session, never the device.
pub fn clear() -> Result<(), StoreError> {
    run(async {
        let keyring = oo7::Keyring::new().await?;
        keyring.delete(&attributes()).await
    })
}

/// `kept` was kept a moment, for a sign-in the person had stopped, and is given up: the one it
/// replaced is back, or none. When it's no longer the one here (signed out meanwhile), nothing is
/// put back: a session that ended stays ended.
pub fn give_back(
    kept: &KeptSession,
    replaced: Option<&KeptSession>,
    now: i64,
) -> Result<(), StoreError> {
    if !load(now).is_some_and(|here| here.token == kept.token) {
        return Ok(());
    }
    match replaced {
        Some(old) => save(old, now),
        None => clear(),
    }
}

/// The theme chosen in Account (`ThemePreference`, the iPad's `tafs.theme`): `light`, `dark` or
/// `system`, kept in the user's config folder. Anything else reads as system.
pub fn theme() -> String {
    let kept = std::fs::read_to_string(theme_path()).ok();
    tafs_core::prefs::theme(kept.as_deref()).to_string()
}

pub fn set_theme(choice: &str) {
    let path = theme_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, choice);
}

fn theme_path() -> std::path::PathBuf {
    gtk::glib::user_config_dir().join("tafs").join("theme")
}

/// The language picked in Account › Language (the iPad's `tafs.language`): one the app ships, kept
/// in the user's config folder. None: this computer's language.
pub fn language() -> Option<&'static str> {
    let kept = std::fs::read_to_string(language_path()).ok();
    tafs_core::prefs::language(kept.as_deref())
}

/// Picks a language, or this computer's with `None`.
pub fn set_language(code: Option<&str>) {
    let path = language_path();
    match code {
        Some(code) => {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, code);
        }
        None => {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn language_path() -> std::path::PathBuf {
    gtk::glib::user_config_dir().join("tafs").join("language")
}

/// Alerts on this computer (Account › Alerts): on unless turned off, kept in the user's config
/// folder.
pub fn alerts_on() -> bool {
    flag("alerts", true)
}

pub fn set_alerts_on(on: bool) {
    set_flag("alerts", on);
}

/// Their sound (`alertSound`): on unless turned off.
pub fn alert_sound() -> bool {
    flag("alert-sound", true)
}

pub fn set_alert_sound(on: bool) {
    set_flag("alert-sound", on);
}

/// A taf chat's unread messages taken by Retry, Edit or Delete (the iPad's `tafs.chat.settled`):
/// their hashes, never their text, one a line, the newest last and `SETTLED_KEPT` at most, in the
/// user's config folder.
pub fn settled_chat() -> Vec<String> {
    std::fs::read_to_string(settled_path())
        .map(|s| {
            s.lines()
                .map(str::trim)
                .filter(|l| l.len() == 64 && l.bytes().all(|b| b.is_ascii_hexdigit()))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Keeps `keys` with those already kept.
pub fn keep_settled_chat(keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    let kept = keys.iter().fold(settled_chat(), |kept, k| {
        tafs_core::taf_chat::keep_settled(kept, k)
    });
    let path = settled_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, kept.join("\n"));
}

fn settled_path() -> std::path::PathBuf {
    gtk::glib::user_config_dir()
        .join("tafs")
        .join("chat-settled")
}

/// Coach mode's width (`coach.width`, `coach.full`), as last chosen; a third of the window at first.
pub fn coach_width() -> tafs_core::coach_mode::Width {
    std::fs::read_to_string(
        gtk::glib::user_config_dir()
            .join("tafs")
            .join("coach-width"),
    )
    .map(|s| tafs_core::coach_mode::Width::read(&s))
    .unwrap_or_default()
}

pub fn set_coach_width(w: &tafs_core::coach_mode::Width) {
    let dir = gtk::glib::user_config_dir().join("tafs");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("coach-width"), w.kept());
}

/// Get tafs ready hidden on this computer (`ready-hidden`): Home leaves it out from then on.
pub fn ready_hidden() -> bool {
    flag("ready-hidden", false)
}

pub fn set_ready_hidden(hidden: bool) {
    set_flag("ready-hidden", hidden);
}

fn flag(name: &str, default: bool) -> bool {
    let kept = std::fs::read_to_string(gtk::glib::user_config_dir().join("tafs").join(name)).ok();
    tafs_core::prefs::switch(kept.as_deref(), default)
}

fn set_flag(name: &str, on: bool) {
    let path = gtk::glib::user_config_dir().join("tafs").join(name);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, tafs_core::prefs::switch_text(on));
}
