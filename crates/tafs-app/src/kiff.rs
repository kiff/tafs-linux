//! KIFF over HTTPS (`KIFFClient.send`, the parts sign-in uses): JSON, the app's language as
//! `Accept-Language`, and a refusal read by its status and KIFF's code only.

use std::io::Read;
use std::time::Duration;

use tafs_core::language::accept_language;
use tafs_core::session::may_send_to;
use tafs_core::signin::{Answer, KiffError, Transport, KIFF_API};

pub struct Kiff {
    agent: ureq::Agent,
    base: String,
    languages: Vec<&'static str>,
}

/// The app's HTTP: 15 s to connect, 30 s for an answer, and a redirect never carries a request
/// on (KIFF's answers are read where they're sent). It goes through the proxy the desktop names
/// (`HTTPS_PROXY`, as GNOME's own apps do) and trusts this computer's certificate authorities, so
/// a network that requires a proxy reaches KIFF too.
fn agent() -> ureq::Agent {
    crate::app_build::builder_to_our_hosts()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(30))
        .redirects(0)
        .user_agent("tafs-linux")
        .try_proxy_from_env(true)
        .build()
}

/// The most an answer may weigh. An account's connections alone pass 1 MB once it has many apps.
const ANSWER: u64 = 64 << 20;

/// An answer's body, whole or not at all: one past `most` is an answer that can't be read, and never half of one, which would
/// read as "nothing there" to whoever asked.
fn whole(from: impl std::io::Read, most: u64) -> Result<Vec<u8>, KiffError> {
    tafs_core::attach::read_at_most(from, most)
        .map_err(|_| KiffError::Offline)?
        .ok_or(KiffError::Unreadable)
}

impl Kiff {
    pub fn new(languages: Vec<&'static str>) -> Kiff {
        let agent = agent();
        Kiff {
            agent,
            base: KIFF_API.to_string(),
            languages,
        }
    }

    fn read(result: Result<ureq::Response, ureq::Error>) -> Result<Answer, KiffError> {
        let response = match result {
            Ok(r) => r,
            Err(ureq::Error::Status(_, r)) => r,
            Err(ureq::Error::Transport(_)) => return Err(KiffError::Offline),
        };
        let status = response.status();
        let body = whole(response.into_reader(), ANSWER)?;
        Ok(Answer { status, body })
    }

    /// `POST /v1/auth/device/logout` with the session alone (`signOut`), as a replaced or
    /// signed-out session ends at KIFF.
    pub fn sign_out(&self, token: &str) -> Result<(), KiffError> {
        let url = format!("{}/v1/auth/device/logout", self.base);
        if !may_send_to(&url) {
            return Err(KiffError::Unreadable);
        }
        let answer = Self::read(
            self.agent
                .post(&url)
                .set("Accept", "application/json")
                .set("Content-Type", "application/json")
                .set("Authorization", &format!("Bearer {token}"))
                .send_bytes(b"{}"),
        )?;
        if (200..300).contains(&answer.status) {
            Ok(())
        } else {
            Err(tafs_core::signin::refusal(&answer, None))
        }
    }
}

/// This computer's own name, as its person or its system has it (`tafs_core::signin::this_computer`).
pub fn this_computer() -> String {
    let given = std::fs::read_to_string("/etc/machine-info").unwrap_or_default();
    tafs_core::signin::this_computer(&given, &gtk::glib::host_name())
}

/// `GET /v1/home/changed` on tafs cloud as the session: its mark that something changed, and nothing else.
pub fn home_changed(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    cloud(token, languages, tafs_core::home::CHANGED)
}

/// `GET /v1/home` on tafs cloud as the session, in the app's language (`TafsCloud.home`). The
/// token goes only to tafs cloud's exact host.
pub fn home(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    let url = format!(
        "{}/v1/home{}",
        tafs_core::home::TAFS_CLOUD,
        tafs_core::ran_out::HOME_CAN
    );
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    let agent = agent();
    Kiff::read(
        agent
            .get(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .call(),
    )
}

/// A taf's halt, or with none the account's, at tafs cloud as the session: `GET` reads where it
/// stands (`halted`); `POST` halts it (`halt`), one tap and no signature, since it only takes
/// authority away. The taf is tafs cloud's id, escaped as one path segment.
pub fn halt(
    token: &str,
    languages: &[&str],
    taf: Option<&str>,
    halt_it: bool,
) -> Result<Answer, KiffError> {
    let url = format!(
        "{}{}",
        tafs_core::home::TAFS_CLOUD,
        tafs_core::halt::path(taf)
    );
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    let agent = agent();
    let request = if halt_it {
        agent.post(&url)
    } else {
        agent.get(&url)
    }
    .set("Accept", "application/json")
    .set("Accept-Language", &accept_language(languages))
    .set("Authorization", &format!("Bearer {token}"));
    Kiff::read(if halt_it {
        request
            .set("Content-Type", "application/json")
            .send_bytes(b"{}")
    } else {
        request.call()
    })
}

/// "Report this payment" (`TafsCloud.reportPayment`): `POST /v1/record/{trace_id}/report` at
/// tafs cloud as the session, with an empty body. KIFF marks the receipt and tafs cloud halts the
/// taf; it only takes authority away, so it signs nothing.
pub fn report_payment(
    token: &str,
    languages: &[&str],
    trace_id: &str,
) -> Result<Answer, KiffError> {
    let path = tafs_core::payment_report::path(trace_id);
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) || tafs_core::signed::signed_at_cloud("POST", &path) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .post(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_bytes(b"{}"),
    )
}

/// Run now (`TafsCloud.runNow`): `POST /v1/tafs/{id}/run` at tafs cloud as the session, with an
/// empty body. It fires the taf's schedule; no signature, as the iPad's.
pub fn run_now(token: &str, languages: &[&str], taf: &str) -> Result<Answer, KiffError> {
    let url = format!(
        "{}{}",
        tafs_core::home::TAFS_CLOUD,
        tafs_core::runs::run_path(taf)
    );
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .post(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_bytes(b"{}"),
    )
}

/// Send again (`TafsCloud.sendAgain`): a delivery given up on, sent once more, at tafs cloud as
/// the session. It does no work and signs nothing.
pub fn send_again(token: &str, languages: &[&str], path: &str) -> Result<Answer, KiffError> {
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) || tafs_core::signed::signed_at_cloud("POST", path) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .post(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_bytes(b"{}"),
    )
}

/// A change at tafs cloud as the session, by its method and path, with a JSON body or none: the
/// AI-data consent (`POST`, `DELETE`) and Coach's suggestions (`PUT`). It signs nothing.
pub fn cloud_send(
    token: &str,
    languages: &[&str],
    method: &str,
    path: &str,
    body: Option<&[u8]>,
) -> Result<Answer, KiffError> {
    cloud_send_within(token, languages, method, path, body, None)
}

/// A POST to tafs cloud as the session with this device's signed read of its connections
/// (`proof`), when it has one, as `Planque-Device-Signature`: an Agree over a notice's KIFF rows,
/// which tafs cloud builds again from it. It signs nothing itself, and never sends what the device
/// signs at tafs cloud. Neither the token nor the proof is ever logged.
pub fn cloud_send_proof(
    token: &str,
    languages: &[&str],
    path: &str,
    body: &[u8],
    proof: Option<&str>,
) -> Result<Answer, KiffError> {
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) || tafs_core::signed::signed_at_cloud("POST", path) {
        return Err(KiffError::Unreadable);
    }
    let mut request = agent()
        .post(&url)
        .set("Accept", "application/json")
        .set("Accept-Language", &accept_language(languages))
        .set("X-Time-Zone", &tafs_core::account_time::local_identifier())
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json");
    if let Some(proof) = proof {
        request = request.set(tafs_core::planque::HEADER, proof);
    }
    Kiff::read(request.send_bytes(body))
}

/// [`cloud_send`], waiting at most `within` for the whole answer where given (a call's start,
/// `voice::START_WITHIN`); past it, the send reads as offline.
pub fn cloud_send_within(
    token: &str,
    languages: &[&str],
    method: &str,
    path: &str,
    body: Option<&[u8]>,
    within: Option<Duration>,
) -> Result<Answer, KiffError> {
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    // What the device signs at tafs cloud is never sent from here, whatever builds its path.
    if !may_send_to(&url)
        || !matches!(method, "POST" | "PUT" | "PATCH" | "DELETE")
        || tafs_core::signed::signed_at_cloud(method, path)
    {
        return Err(KiffError::Unreadable);
    }
    // This computer's zone, as the phones send it: a call's start and a taf's message say their
    // dates and times in it (tafs cloud checks it, else the account's).
    let request = agent()
        .request(method, &url)
        .set("Accept", "application/json")
        .set("Accept-Language", &accept_language(languages))
        .set("X-Time-Zone", &tafs_core::account_time::local_identifier())
        .set("Authorization", &format!("Bearer {token}"));
    let request = match within {
        Some(w) => request.timeout(w),
        None => request,
    };
    Kiff::read(match body {
        Some(b) => request
            .set("Content-Type", "application/json")
            .send_bytes(b),
        None => request.call(),
    })
}

/// `prepareSwitch`: the switch to version `n` begun at tafs cloud as the session, with its one
/// body (`{"redraft": false, "stop_blocking": false}`). tafs cloud takes it unsigned; it changes
/// nothing until the version is made live, which this computer's security key signs. Only the
/// versions screen calls it, and only where that key can finish the install.
pub fn begin_switch(
    token: &str,
    languages: &[&str],
    taf: &str,
    n: i64,
) -> Result<Answer, KiffError> {
    let path = tafs_core::versions::switch_path(taf, n);
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .post(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_bytes(&tafs_core::versions::switch_body()),
    )
}

/// Coach's waiting chats set aside (`TafsCloud.setAsideCoach`): one, or every one, at tafs cloud
/// as the session. It signs nothing; this device's signed read of its connections (`proof`), when
/// it has one, goes as `Planque-Device-Signature` so tafs cloud can withdraw a connection the chat
/// asked for. Neither the token nor the proof is ever logged.
pub fn set_aside(
    token: &str,
    languages: &[&str],
    path: &str,
    proof: Option<&str>,
) -> Result<Answer, KiffError> {
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url)
        || tafs_core::signed::signed("POST", path)
        || tafs_core::signed::signed_at_cloud("POST", path)
    {
        return Err(KiffError::Unreadable);
    }
    let mut request = agent()
        .post(&url)
        .set("Accept", "application/json")
        .set("Accept-Language", &accept_language(languages))
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json");
    if let Some(proof) = proof {
        request = request.set(tafs_core::planque::HEADER, proof);
    }
    Kiff::read(request.send_bytes(b"{}"))
}

/// Approve on an approval card's Card step (`setup_approval`): tafs cloud asked, as the session,
/// with this device's signed read of its connections (`proof`) so it reads planque's grant as this
/// device. It signs nothing; tafs cloud says what needs signing.
pub fn setup_approval_ask(
    token: &str,
    languages: &[&str],
    taf: &str,
    component: &str,
    body: &[u8],
    proof: Option<&str>,
) -> Result<Answer, KiffError> {
    let path = tafs_core::setup_approval::ask_path(taf, component);
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    let mut request = agent()
        .post(&url)
        .set("Accept", "application/json")
        .set("Accept-Language", &accept_language(languages))
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json");
    if let Some(proof) = proof {
        request = request.set(tafs_core::planque::HEADER, proof);
    }
    Kiff::read(request.send_bytes(body))
}

/// What came of a Card step's confirm (`setup_approval::report_body`), to tafs cloud as the
/// session, with the device key's signature over exactly these bytes (`report_signature`) and a
/// fresh read proof. It reports; it grants nothing.
#[allow(clippy::too_many_arguments)]
pub fn setup_approval_report(
    token: &str,
    languages: &[&str],
    taf: &str,
    component: &str,
    ask: &str,
    body: &[u8],
    signature: Option<&str>,
    proof: Option<&str>,
) -> Result<Answer, KiffError> {
    let path = tafs_core::setup_approval::report_path(taf, component, ask);
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    let mut request = agent()
        .post(&url)
        .set("Accept", "application/json")
        .set("Accept-Language", &accept_language(languages))
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json");
    // None for a sign-in that a tap opened: nothing was signed, and tafs cloud takes that one's report so.
    if let Some(signature) = signature {
        request = request.set(tafs_core::device_signed::HEADER, signature);
    }
    if let Some(proof) = proof {
        request = request.set(tafs_core::planque::HEADER, proof);
    }
    Kiff::read(request.send_bytes(body))
}

/// A knock answered (`TafsCloud.answerKnock`): "do", "pair" or "ignore", at tafs cloud as the
/// session. It signs nothing.
pub fn answer_knock(
    token: &str,
    languages: &[&str],
    path: &str,
    body: &[u8],
) -> Result<Answer, KiffError> {
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) || tafs_core::signed::signed_at_cloud("POST", path) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .post(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_bytes(body),
    )
}

/// `GET /v1/recipes/gallery` at tafs cloud as the session (`TafsCloud.gallery`): every
/// ready-made job, at any time.
pub fn gallery(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    let url = format!("{}/v1/recipes/gallery", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    let agent = agent();
    Kiff::read(
        agent
            .get(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .call(),
    )
}

/// `GET /v1/recipes` at tafs cloud as the session (`TafsCloud.recipes`): the jobs Home lists with
/// no taf yet.
pub fn recipes(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    let url = format!("{}/v1/recipes", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    let agent = agent();
    Kiff::read(
        agent
            .get(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .call(),
    )
}

/// An app's logo from tafs cloud (`AsyncImage(url: logoURL(…))`): no token, as the iPad's image
/// load sends none; only a URL `recipes::logo_url` made; at most 1 MB. None for anything else.
pub fn logo(url: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    if !url.starts_with(&format!("{}/v1/logos/", tafs_core::home::TAFS_CLOUD)) {
        return None;
    }
    let answer = agent().get(url).call().ok()?;
    if answer.status() != 200 {
        return None;
    }
    let mut bytes = Vec::new();
    answer
        .into_reader()
        .take(1 << 20)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// A read at KIFF as the session, by its path (People & groups).
pub fn kiff_get(token: &str, languages: &[&str], path: &str) -> Result<Answer, KiffError> {
    get(&format!("{KIFF_API}{path}"), token, languages)
}

/// A change at KIFF as the session, unsigned: asking an admin, or withdrawing the request. Only an
/// `Unsigned` is sent, which can't be one of the calls KIFF takes only signed.
pub fn kiff_send(
    token: &str,
    languages: &[&str],
    call: &tafs_core::signed::Unsigned,
) -> Result<Answer, KiffError> {
    let url = format!("{KIFF_API}{}", call.path());
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .request(call.method(), &url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_bytes(call.body()),
    )
}

/// KIFF's words for a connection's profile (`POST /v1/profiles/words`), as the session: the
/// profile's canonical form is the body, and `lang` the words' language asked for (none for
/// English, `profile_words::path`). It reads nothing of the account and changes nothing.
pub fn profile_words(
    token: &str,
    languages: &[&str],
    lang: Option<&str>,
    body: Vec<u8>,
) -> Result<Answer, KiffError> {
    let call = tafs_core::signed::Unsigned::new("POST", tafs_core::profile_words::path(lang), body)
        .ok_or(KiffError::Unreadable)?;
    kiff_send(token, languages, &call)
}

/// A call KIFF or tafs cloud takes only signed, approved by this computer's security key: the
/// act's whole request (`Act::request`) with its `KIFF-Passkey-Assertion` header, which covers
/// exactly these bytes. tafs cloud's own signed routes (`signed_at_cloud`) go there; the rest to
/// KIFF. Switched off with `passkey::ENABLED`: nothing calls it until KIFF takes the key.
/// A held call's answer signed by this computer's security key, the assertion in its body
/// (`answerSignature.passkey`): POSTed to the act's own route at KIFF, and only for an act that is
/// such an answer (`Act::answer`).
pub fn send_answer(
    token: &str,
    languages: &[&str],
    act: &tafs_core::signed::Act,
    body: &[u8],
) -> Result<Answer, KiffError> {
    let (method, path) = act.route();
    if act.answer().is_none() || method != "POST" || !tafs_core::signed::signed(method, &path) {
        return Err(KiffError::Unreadable);
    }
    let url = format!("{KIFF_API}{path}");
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .request(method, &url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_bytes(body),
    )
}

pub fn send_with_key(
    token: &str,
    languages: &[&str],
    act: &tafs_core::signed::Act,
    method: &str,
    path: &str,
    body: &[u8],
    assertion: &str,
) -> Result<Answer, KiffError> {
    // Only the act's own request, to where it's taken: tafs cloud for what the device signs there
    // and an `api` door's changes, else KIFF, and only a call KIFF takes signed; never one KIFF
    // takes from the device key alone (`send_device_signed`).
    if act.device_signed() || !act.still_requests(method, path, body) {
        return Err(KiffError::Unreadable);
    }
    let base = if act.at_cloud() {
        tafs_core::home::TAFS_CLOUD
    } else if tafs_core::signed::signed(method, path) {
        KIFF_API
    } else {
        return Err(KiffError::Unreadable);
    };
    let url = format!("{base}{path}");
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .request(method, &url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .set(tafs_core::passkey::HEADER, assertion)
            .send_bytes(body),
    )
}

/// A device-signed act's request (`device_signed`), to KIFF as the session with the device key's
/// header: only the act's own request, only an act KIFF takes that way, only after the security
/// key checked the person (a `Signed` is made by nothing else).
pub fn send_device_signed(
    token: &str,
    languages: &[&str],
    act: &tafs_core::signed::Act,
    signed: &tafs_core::device_signed::Signed,
) -> Result<Answer, KiffError> {
    if !act.device_signed()
        || act
            .request()
            .as_ref()
            .map(|(m, p, b)| (*m, p.as_str(), b.as_slice()))
            != Some((signed.method, signed.path.as_str(), signed.body.as_slice()))
        || !tafs_core::signed::signed(signed.method, &signed.path)
    {
        return Err(KiffError::Unreadable);
    }
    let url = format!("{KIFF_API}{}", signed.path);
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .request(signed.method, &url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .set(tafs_core::device_signed::HEADER, &signed.header)
            .send_bytes(&signed.body),
    )
}

/// An ask of the phone (`asks::SignedAsk`), to KIFF's `POST /v1/me/asks` as the session with the
/// device key's header: only an ask's own bytes, which only `Ask::sign` makes.
pub fn send_ask(
    token: &str,
    languages: &[&str],
    signed: &tafs_core::asks::SignedAsk,
) -> Result<Answer, KiffError> {
    post_signed(
        token,
        languages,
        tafs_core::asks::ASKS_PATH,
        signed.body(),
        signed.header(),
    )
}

/// An act's own request, signed by this computer's device key where KIFF said that it may be (`asks::press` alone makes one).
pub fn send_signed_here(
    token: &str,
    languages: &[&str],
    signed: &tafs_core::asks::SignedHere,
) -> Result<Answer, KiffError> {
    let url = format!("{KIFF_API}{}", signed.path());
    if !tafs_core::signed::signed(signed.method(), signed.path()) || !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .request(signed.method(), &url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .set(tafs_core::device_signed::HEADER, signed.header())
            .send_bytes(signed.body()),
    )
}

/// This computer's Cancel of its ask (`POST /v1/me/asks/{id}/cancel`), with no body and the device
/// key's header: only that route, for an id that names no other.
pub fn cancel_ask(
    token: &str,
    languages: &[&str],
    path: &str,
    header: &str,
) -> Result<Answer, KiffError> {
    let id = path
        .strip_prefix(tafs_core::asks::ASKS_PATH)
        .and_then(|p| p.strip_prefix('/'))
        .and_then(|p| p.strip_suffix("/cancel"));
    if !id.is_some_and(|id| !id.is_empty() && id != "." && id != ".." && tafs_core::asks::is_id(id))
    {
        return Err(KiffError::Unreadable);
    }
    post_signed(token, languages, path, &[], header)
}

fn post_signed(
    token: &str,
    languages: &[&str],
    path: &str,
    body: &[u8],
    header: &str,
) -> Result<Answer, KiffError> {
    let url = format!("{KIFF_API}{path}");
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .post(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .set(tafs_core::device_signed::HEADER, header)
            .send_bytes(body),
    )
}

/// Coach's talks-first draft (`talks_first::Signed`), to KIFF as the session with the device key's
/// header: only to `POST /v1/me/agent-drafts`, and only the body a talks-first start served, which
/// is all a `Signed` can hold.
pub fn send_talks_first(
    token: &str,
    languages: &[&str],
    signed: &tafs_core::talks_first::Signed,
) -> Result<Answer, KiffError> {
    let url = format!("{KIFF_API}{}", tafs_core::talks_first::DRAFT_PATH);
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .request("POST", &url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .set(tafs_core::device_signed::HEADER, signed.header())
            .send_bytes(signed.body()),
    )
}

/// A file's bytes, straight to storage where tafs cloud said (`TafsCloud.upload`): no session
/// goes with them, only the headers tafs cloud gave, and only to an HTTPS address. Two minutes.
pub fn upload(to: &tafs_core::attach::Upload, data: &[u8]) -> Result<u16, KiffError> {
    if !to.sendable() {
        return Err(KiffError::Unreadable);
    }
    let agent = crate::app_build::builder_to_our_hosts()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .redirects(0)
        .user_agent("tafs-linux")
        .try_proxy_from_env(true)
        .build();
    let mut request = agent.request(&to.method, &to.url);
    for (name, value) in &to.headers {
        request = request.set(name, value);
    }
    match request.send_bytes(data) {
        Ok(r) => Ok(r.status()),
        Err(ureq::Error::Status(status, _)) => Ok(status),
        Err(ureq::Error::Transport(_)) => Err(KiffError::Offline),
    }
}

/// A sent file's bytes from the storage address tafs cloud gave (`TafsCloud.attachment`): no
/// session goes with it, only to HTTPS, no redirect followed, and at most what a file may weigh.
pub fn download(url: &str) -> Result<Answer, KiffError> {
    download_at_most(url, tafs_core::attach::READ_AT_MOST)
}

/// [`download`] with its own cap: `most` bytes at most. An answer whose length says it's longer
/// isn't read, and one that turns out longer stops there; either way it's unreadable.
pub fn download_at_most(url: &str, most: u64) -> Result<Answer, KiffError> {
    if !tafs_core::attach::storage_address(url) {
        return Err(KiffError::Unreadable);
    }
    let response = match crate::app_build::builder_to_our_hosts()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .redirects(0)
        .user_agent("tafs-linux")
        .try_proxy_from_env(true)
        .build()
        .get(url)
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::Status(status, _)) => {
            return Ok(Answer {
                status,
                body: vec![],
            })
        }
        Err(ureq::Error::Transport(_)) => return Err(KiffError::Offline),
    };
    let status = response.status();
    let said = response
        .header("Content-Length")
        .and_then(|v| v.trim().parse::<u64>().ok());
    if said.is_some_and(|n| n > most) {
        return Err(KiffError::Unreadable);
    }
    let body = tafs_core::attach::read_at_most(response.into_reader(), most)
        .map_err(|_| KiffError::Offline)?
        .ok_or(KiffError::Unreadable)?;
    Ok(Answer { status, body })
}

/// Download my data's Save: the .zip at tafs cloud's minute's link, streamed straight into `file`
/// as it comes, never held whole. The link is read bare: https with a host and no user or
/// password, no session or other header, no redirect followed. `keep_going` is asked before each
/// part, so a session that ends stops it. Ok only when every byte of a 200 is in the file;
/// otherwise whether the download stopped (no answer, not a 200, a read that failed, a session
/// that ended) or this computer couldn't write what came, so Save says which.
pub fn download_to(
    url: &str,
    file: &mut impl std::io::Write,
    keep_going: &dyn Fn() -> bool,
) -> Result<(), crate::data_export::SaveFailure> {
    use crate::data_export::SaveFailure::{NotWritten, Stopped};
    if !tafs_core::data_export::safe_link(url) || !keep_going() {
        return Err(Stopped);
    }
    let Ok(response) = crate::app_build::builder_to_our_hosts()
        .timeout_connect(Duration::from_secs(15))
        // A big download takes as long as it takes; a stall doesn't.
        .timeout_read(Duration::from_secs(60))
        .redirects(0)
        .user_agent("tafs-linux")
        .try_proxy_from_env(true)
        .build()
        .get(url)
        .call()
    else {
        return Err(Stopped);
    };
    if response.status() != 200 {
        return Err(Stopped);
    }
    let mut from = response.into_reader();
    let mut part = vec![0u8; 64 * 1024];
    loop {
        if !keep_going() {
            return Err(Stopped);
        }
        match from.read(&mut part) {
            Ok(0) => return file.flush().map_err(|_| NotWritten),
            Ok(n) => file.write_all(&part[..n]).map_err(|_| NotWritten)?,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return Err(Stopped),
        }
    }
}

/// `GET /v1/me/devices` at KIFF as the session (`devices()`).
pub fn devices(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    get(
        &format!("{KIFF_API}{}", tafs_core::devices::PATH),
        token,
        languages,
    )
}

/// `GET /v1/me/usage` at KIFF as the session (`usage()`): the plan, who bills it, the store and
/// members' requests.
pub fn usage(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    get(
        &format!("{KIFF_API}{}", tafs_core::usage::KIFF_USAGE_PATH),
        token,
        languages,
    )
}

/// `GET /v1/offering?channel=web` at KIFF as the session: what kiff.dev sells the account now,
/// with the session and languages of KIFF's usage read.
pub fn offering(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    get(
        &format!("{KIFF_API}{}", tafs_core::offering::PATH),
        token,
        languages,
    )
}

/// `GET /v1/ready` on tafs cloud as the session, as Home is read: Get tafs ready's steps.
pub fn ready(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    cloud(token, languages, tafs_core::ready::PATH)
}

/// `GET /v1/me` at KIFF as the session (`me`): the account, and how this session approves.
pub fn me(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    get(&format!("{KIFF_API}/v1/me"), token, languages)
}

/// `GET /v1/me/activity?limit=100` at KIFF as the session (`activity`): the Record.
pub fn activity(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    get(
        &format!("{KIFF_API}/v1/me/activity?limit=100"),
        token,
        languages,
    )
}

/// A taf's Activity page on tafs cloud as the session (`activityPage`), by its path.
pub fn taf_activity(token: &str, languages: &[&str], path: &str) -> Result<Answer, KiffError> {
    get(
        &format!("{}{path}", tafs_core::home::TAFS_CLOUD),
        token,
        languages,
    )
}

/// A read on tafs cloud as the session, by its path (Plan & usage's balance and credits).
/// A GET at tafs cloud as the session whose answer is saved as files (`exportReceipts`,
/// `exportChats`): up to 32 MB is read, and an answer longer than that is refused whole rather
/// than saved cut short.
pub fn cloud_file(token: &str, languages: &[&str], path: &str) -> Result<Answer, KiffError> {
    const MOST: u64 = 32 << 20;
    let url = format!("{}{path}", tafs_core::home::TAFS_CLOUD);
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    let response = match agent()
        .get(&url)
        .set("Accept", "application/json")
        .set("Accept-Language", &accept_language(languages))
        .set("Authorization", &format!("Bearer {token}"))
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::Status(_, r)) => r,
        Err(ureq::Error::Transport(_)) => return Err(KiffError::Offline),
    };
    let status = response.status();
    let mut body = Vec::new();
    response
        .into_reader()
        .take(MOST + 1)
        .read_to_end(&mut body)
        .map_err(|_| KiffError::Offline)?;
    if body.len() as u64 > MOST {
        return Err(KiffError::Unreadable);
    }
    Ok(Answer { status, body })
}

pub fn cloud(token: &str, languages: &[&str], path: &str) -> Result<Answer, KiffError> {
    cloud_with(token, languages, path, &[])
}

/// The first-run welcome as tafs cloud keeps it, once per person (`GET /v1/me/welcome`).
pub fn welcome(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    cloud(token, languages, tafs_core::first_welcome::PATH)
}

/// Let's go (`POST /v1/me/welcome` with `{}`): no later sign-in, here or on another device, shows
/// the welcome again. One that fails only means it may show once more.
pub fn welcome_seen(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    cloud_send(
        token,
        languages,
        "POST",
        tafs_core::first_welcome::PATH,
        Some(tafs_core::first_welcome::SEEN_BODY),
    )
}

/// The page on the yes was read (`POST /v1/me/welcome` with `{"seen":"yes"}`), once per person.
pub fn yes_read(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    cloud_send(
        token,
        languages,
        "POST",
        tafs_core::first_welcome::PATH,
        Some(tafs_core::first_welcome::YES_READ_BODY),
    )
}

/// A read on tafs cloud as the session with headers of its own: Coach's conversation with this
/// device's proof (`Planque-Device-Signature`), which tafs cloud only forwards. Neither the token
/// nor a header's value is ever logged.
pub fn cloud_with(
    token: &str,
    languages: &[&str],
    path: &str,
    headers: &[(&str, &str)],
) -> Result<Answer, KiffError> {
    get_with(
        &format!("{}{path}", tafs_core::home::TAFS_CLOUD),
        token,
        languages,
        headers,
    )
}

/// A GET as the session, to KIFF's API or tafs cloud only, with no redirect followed.
fn get(url: &str, token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    get_with(url, token, languages, &[])
}

fn get_with(
    url: &str,
    token: &str,
    languages: &[&str],
    headers: &[(&str, &str)],
) -> Result<Answer, KiffError> {
    if !may_send_to(url) {
        return Err(KiffError::Unreadable);
    }
    let mut request = agent()
        .get(url)
        .set("Accept", "application/json")
        .set("Accept-Language", &accept_language(languages))
        .set("Authorization", &format!("Bearer {token}"));
    for (name, value) in headers {
        request = request.set(name, value);
    }
    Kiff::read(request.call())
}

/// One of planque's safe routes (`planque::Safe`) at planque itself, signed by this computer's
/// device key with no prompt: the Chromes paired to the account, one unpaired, or a hand-over
/// declined. Only to
/// planque's exact host, over HTTPS; **no session token goes**, only the device's signature and
/// its id in KIFF, which planque asks KIFF about.
pub fn planque_safe(
    kept: &tafs_core::session::KeptSession,
    device: &str,
    languages: &[&str],
    route: tafs_core::planque::Safe,
) -> Result<Answer, KiffError> {
    // Download my data's reads are signed for tafs cloud to make, never fetched from here.
    if matches!(
        route,
        tafs_core::planque::Safe::ExportMine | tafs_core::planque::Safe::ExportAccount
    ) {
        return Err(KiffError::Unreadable);
    }
    let tenant = kept
        .tenant
        .as_deref()
        .filter(|t| !t.is_empty())
        .ok_or(KiffError::Unreadable)?;
    let key = kept.key().ok_or(KiffError::Unreadable)?;
    let base = tafs_core::planque::PLANQUE;
    let path = route.path(tenant);
    let url = format!("{base}{path}");
    if !tafs_core::planque::is_planque(&url) {
        return Err(KiffError::Unreadable);
    }
    let proof = tafs_core::planque::safe_proof(&key, device, tenant, base, route);
    let zone = tafs_core::account_time::local_identifier();
    let request = agent()
        .request(route.method(), &url)
        .set("Accept", "application/json")
        .set("Accept-Language", &accept_language(languages))
        .set("X-Time-Zone", &zone)
        .set(tafs_core::planque::HEADER, &proof);
    // A decline's POST goes with the empty body it was signed over, said as such; a pictures off's
    // PUT with the fixed body it was signed over (`Safe::body`).
    Kiff::read(match route.method() {
        "POST" => request.send_bytes(b""),
        "PUT" => request
            .set("Content-Type", "application/json")
            .send_bytes(route.body()),
        _ => request.call(),
    })
}

/// One of the two steps of a sign-in that gives nothing by itself (`sign_in_tap::Tap::open`, `Tap::confirm`), at planque's own
/// address as the person's session: the only calls there that carry it.
pub fn planque_sign_in(
    token: &str,
    languages: &[&str],
    path: &str,
    body: &[u8],
) -> Result<Answer, KiffError> {
    let url = format!("{}{path}", tafs_core::planque::PLANQUE);
    if !tafs_core::planque::is_planque(&url)
        || !(path.ends_with("/sign-in/open") || path.ends_with("/sign-in/confirm"))
    {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .post(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .send_bytes(body),
    )
}

/// `GET /v1/me/did-this-happen` at KIFF as the session (`didThisHappen`): the money calls KIFF
/// can't prove, newest first.
pub fn did_this_happen(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    let url = format!("{KIFF_API}/v1/me/did-this-happen");
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    let agent = agent();
    Kiff::read(
        agent
            .get(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .call(),
    )
}

/// `GET /v1/me/card-exceptions?status=held` at KIFF as the session (`heldCalls`).
pub fn held(token: &str, languages: &[&str]) -> Result<Answer, KiffError> {
    let url = format!("{KIFF_API}/v1/me/card-exceptions?status=held");
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    let agent = agent();
    Kiff::read(
        agent
            .get(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .set("Authorization", &format!("Bearer {token}"))
            .call(),
    )
}

/// `GET /v1/auth/app/terms` at KIFF with no session: the terms version in force, read as the
/// welcome's tick shows, so the version sent with the sign-in is the one the person saw.
pub fn app_terms(languages: &[&str]) -> Result<Answer, KiffError> {
    let url = format!("{KIFF_API}/v1/auth/app/terms");
    if !may_send_to(&url) {
        return Err(KiffError::Unreadable);
    }
    Kiff::read(
        agent()
            .get(&url)
            .set("Accept", "application/json")
            .set("Accept-Language", &accept_language(languages))
            .call(),
    )
}

impl Transport for Kiff {
    fn post(&self, path: &str, body: &[u8]) -> Result<Answer, KiffError> {
        let url = format!("{}{}", self.base, path);
        Self::read(
            self.agent
                .post(&url)
                .set("Accept", "application/json")
                .set("Content-Type", "application/json")
                .set("Accept-Language", &accept_language(&self.languages))
                .send_bytes(body),
        )
    }
}

/// A stream tafs cloud opened (`TafsCloud.events`): its events as they come, read on a thread of
/// their own; or its refusal, read as any other answer.
pub enum Opened {
    Events(async_channel::Receiver<tafs_core::stream::Event>),
    Refused(Answer),
}

/// The longest line of a stream read: an event's JSON is far smaller.
const STREAM_LINE: u64 = 1 << 20;

/// A run streamed from tafs cloud's stream host as the session (`streamMessage`, `resumeRun`):
/// `POST` with the message, or `GET` to pick a run back up. Only the two stream routes go there
/// (`may_stream_to`). A run can think for minutes between two words: each read waits up to
/// fifteen. The events stop when the stream ends, breaks, or nothing takes them any more.
pub fn cloud_stream(
    token: &str,
    languages: &[&str],
    method: &str,
    path: &str,
    body: Option<&[u8]>,
) -> Result<Opened, KiffError> {
    let Some(url) = tafs_core::stream::stream_url(path) else {
        return Err(KiffError::Unreadable);
    };
    if !tafs_core::stream::may_stream_to(method, &url) {
        return Err(KiffError::Unreadable);
    }
    let agent = crate::app_build::builder_to_our_hosts()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(900))
        .timeout_write(Duration::from_secs(30))
        .redirects(0)
        .user_agent("tafs-linux")
        .try_proxy_from_env(true)
        .build();
    // A message streamed, and its resume, carry the zone too, as `cloud_send` does.
    let request = agent
        .request(method, &url)
        .set("Accept", "text/event-stream")
        .set("Accept-Language", &accept_language(languages))
        .set("X-Time-Zone", &tafs_core::account_time::local_identifier())
        .set("Authorization", &format!("Bearer {token}"));
    let result = match body {
        Some(b) => request
            .set("Content-Type", "application/json")
            .send_bytes(b),
        None => request.call(),
    };
    let response = match result {
        Ok(r) if r.status() == 200 => r,
        other => return Kiff::read(other).map(Opened::Refused),
    };
    let (events, taken) = async_channel::unbounded();
    std::thread::spawn(move || read_stream(response.into_reader(), &events));
    Ok(Opened::Events(taken))
}

/// A stream's lines read into its events, each handed on as it completes, until the stream ends
/// or breaks, a line is longer than any event, or nothing takes them any more.
fn read_stream(from: impl Read, events: &async_channel::Sender<tafs_core::stream::Event>) {
    use std::io::BufRead;
    let mut from = std::io::BufReader::new(from);
    let mut reader = tafs_core::stream::Reader::default();
    let mut line = Vec::new();
    loop {
        line.clear();
        match (&mut from).take(STREAM_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.last() != Some(&b'\n') && line.len() as u64 >= STREAM_LINE {
            return;
        }
        let text = String::from_utf8_lossy(&line);
        if let Some(e) = reader.line(text.trim_end_matches(['\n', '\r'])) {
            if events.send_blocking(e).is_err() {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tafs_core::stream::Event;

    /// A call's start waits at most `within`: a server that takes the request and never answers
    /// reads as offline then, not after the agent's 30 s; `cloud_send` itself keeps no such cut.
    /// Attack: an account with many apps has a list of connections over a megabyte. It's cut there, what's left is no list, and
    /// no card can be approved from this computer.
    #[test]
    fn an_answer_is_read_whole_or_not_at_all() {
        let long = vec![b'a'; (3 << 20) + 7];
        assert_eq!(
            super::whole(&long[..], super::ANSWER).unwrap().len(),
            long.len()
        );
        assert_eq!(
            super::whole(&long[..], long.len() as u64).unwrap().len(),
            long.len()
        );
        assert!(matches!(
            super::whole(&long[..], long.len() as u64 - 1),
            Err(super::KiffError::Unreadable)
        ));
        // Every answer goes through it, and nothing else in this file cuts one.
        let src = include_str!("kiff.rs");
        let src = &src[..src.find("#[cfg(test)]").unwrap()];
        assert!(src.contains("let body = whole(response.into_reader(), ANSWER)?;"));
        assert_eq!(src.matches(".take(1 << 20)").count(), 1, "a logo's alone");
    }

    #[test]
    fn a_send_with_a_wait_gives_up_at_it_as_offline() {
        use std::io::Read;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let silent = std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            std::thread::sleep(Duration::from_secs(3));
        });
        let asked = std::time::Instant::now();
        // Straight to the local server, not through a proxy the environment names.
        let local = crate::app_build::builder()
            .timeout_connect(Duration::from_secs(5))
            .timeout(Duration::from_secs(30))
            .build();
        let got = Kiff::read(
            local
                .post(&format!("http://127.0.0.1:{port}/v1/tafs/t/voice/session"))
                .timeout(Duration::from_millis(300))
                .send_bytes(b"{}"),
        );
        assert!(matches!(got, Err(KiffError::Offline)), "{got:?}");
        assert!(
            asked.elapsed() < Duration::from_secs(2),
            "{:?}",
            asked.elapsed()
        );
        silent.join().unwrap();
        // The source: a wait given is applied to the whole request, and only where given.
        let src = include_str!("kiff.rs");
        let within = &src[src.find("pub fn cloud_send_within(").unwrap()..];
        let within = &within[..within.find("\n}\n").unwrap()];
        assert!(within.contains("Some(w) => request.timeout(w),"));
        assert!(src.contains("cloud_send_within(token, languages, method, path, body, None)"));
        assert_eq!(tafs_core::voice::START_WITHIN, Duration::from_secs(15));
    }

    fn read(bytes: &[u8]) -> Vec<Event> {
        let (tx, rx) = async_channel::unbounded();
        read_stream(bytes, &tx);
        drop(tx);
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn the_key_sends_only_the_acts_own_request() {
        use tafs_core::signed::Act;
        let act = Act::RevokeDoorKey {
            taf: "t1".into(),
            door: "d1".into(),
            key: "k1".into(),
        };
        let (m, p, b) = act.request().unwrap();
        // Another method, path or body is refused before anything is sent.
        for (method, path, body) in [
            ("POST", p.as_str(), b.as_slice()),
            (m, "/v1/tafs/t1/doors/d1", b.as_slice()),
            (m, p.as_str(), b"{}".as_slice()),
        ] {
            assert!(matches!(
                send_with_key("tok", &["en"], &act, method, path, body, "x"),
                Err(KiffError::Unreadable)
            ));
        }
        // A trial Card's confirm goes only as itself: no other draft's, no `/approve`, no
        // planque path, no other body, and no confirm under any other act.
        let confirm = Act::ConfirmDraft {
            draft: "drf_1".into(),
            version: "v3".into(),
            trial: true,
            kinds: None,
            coach: None,
        };
        let (cm, cp, cb) = confirm.request().unwrap();
        assert_eq!(
            (cm, cp.as_str()),
            ("POST", "/v1/me/agent-drafts/drf_1/confirm")
        );
        for (method, path, body) in [
            (cm, "/v1/me/agent-drafts/drf_2/confirm", cb.as_slice()),
            (cm, "/v1/me/agent-drafts/drf_1/approve", cb.as_slice()),
            (cm, "/v1/me/agent-drafts/drf_1/submit", cb.as_slice()),
            (cm, "grants/g1/approve", cb.as_slice()),
            (cm, "/v1/accounts/t1/grants/g1/approve", cb.as_slice()),
            (cm, cp.as_str(), br#"{"version":"v3"}"#.as_slice()),
            (
                cm,
                cp.as_str(),
                br#"{"as":"trial","version":"v4"}"#.as_slice(),
            ),
        ] {
            assert!(
                matches!(
                    send_with_key("tok", &["en"], &confirm, method, path, body, "x"),
                    Err(KiffError::Unreadable)
                ),
                "{method} {path}"
            );
        }
        assert!(matches!(
            send_with_key("tok", &["en"], &act, cm, &cp, &cb, "x"),
            Err(KiffError::Unreadable)
        ));
        // Only a held call's answer goes as an answer.
        assert!(matches!(
            send_answer("tok", &["en"], &act, b"{}"),
            Err(KiffError::Unreadable)
        ));
        assert!(matches!(
            send_answer(
                "tok",
                &["en"],
                &Act::ApproveOnce {
                    call: "c".into(),
                    accounting_version: None
                },
                b"{}"
            ),
            Err(KiffError::Unreadable)
        ));
        // New key has no request here: nothing can be sent for it.
        let new_key = Act::NewDoorKey {
            taf: "t1".into(),
            door: "d1".into(),
        };
        assert!(matches!(
            send_with_key(
                "tok",
                &["en"],
                &new_key,
                "POST",
                "/v1/tafs/t1/doors/d1/keys",
                b"{}",
                "x"
            ),
            Err(KiffError::Unreadable)
        ));
    }

    #[test]
    fn a_streams_lines_become_its_events_in_order() {
        let events = read(
            b"event: text\r\ndata: {\"text\":\"Hel\"}\r\n\r\nevent: text\ndata: {\"text\":\"lo\"}\n\n\
              : a comment\nevent: unknown\ndata: {}\n\nevent: end\ndata: {\"status\":\"DONE\"}",
        );
        assert_eq!(events.len(), 3);
        assert_eq!(events[0], Event::Text("Hel".into()));
        assert_eq!(events[1], Event::Text("lo".into()));
        assert!(matches!(&events[2], Event::End { status, .. } if status == "DONE"));
    }

    #[test]
    fn a_line_longer_than_any_event_ends_the_stream() {
        let mut bytes = b"event: text\ndata: {\"text\":\"a\"}\n".to_vec();
        bytes.extend(std::iter::repeat_n(b'x', STREAM_LINE as usize + 10));
        bytes.extend(b"\nevent: text\ndata: {\"text\":\"b\"}\n");
        assert_eq!(read(&bytes), vec![Event::Text("a".into())]);
    }

    #[test]
    fn nothing_taking_the_events_stops_the_read() {
        let (tx, rx) = async_channel::unbounded();
        drop(rx);
        // Returns at the first event, rather than reading on.
        read_stream(&b"event: text\ndata: {\"text\":\"a\"}\n"[..], &tx);
    }

    /// This computer's zone goes with what tafs cloud says dates and times for (docs/voice.md):
    /// every send as the session, a call's start included, and every stream, as the phones send
    /// it; and the call's start body carries it too. A read carries none.
    #[test]
    fn a_call_and_a_message_carry_this_computers_zone() {
        let src = include_str!("kiff.rs");
        let body = |f: &str| {
            let at = src.find(&format!("fn {f}(")).expect(f);
            let end = src[at..].find("\n}\n").unwrap() + at;
            src[at..end].to_string()
        };
        let zone = r#".set("X-Time-Zone", &tafs_core::account_time::local_identifier())"#;
        for f in ["cloud_send_within", "cloud_stream"] {
            assert!(body(f).contains(zone), "{f}");
        }
        // Every send goes through the one that carries it.
        assert!(body("cloud_send").contains("cloud_send_within("));
        // A read sends none: on a new account, `GET /v1/setup`'s zone would set the account's
        // (docs/coach.md), and this computer changes nothing there.
        assert!(!body("get_with").contains("X-Time-Zone"));
        let chat = include_str!("taf_chat.rs");
        assert!(chat
            .contains("start_body(p.w.language(), &tafs_core::account_time::local_identifier())"));
    }

    /// Cancel is sent only for a path that names one ask of this computer's
    /// (`/v1/me/asks/{id}/cancel`): an empty id, `.`, `..`, a second segment, a query or another
    /// route is refused before anything is sent, so the header can't reach any other route.
    #[test]
    fn cancel_names_one_ask_or_sends_nothing() {
        for path in [
            "/v1/me/asks//cancel",
            "/v1/me/asks/./cancel",
            "/v1/me/asks/../cancel",
            "/v1/me/asks/a/b/cancel",
            "/v1/me/asks/a?b/cancel",
            "/v1/me/asks/a%2Fb/cancel",
            "/v1/me/asks/a",
            "/v1/me/asks/a/cancel/",
            "/v1/me/asksa/cancel",
            "/v1/me/accounts/a/cancel",
            "/v1/me/asks/../accounts/cancel",
        ] {
            assert!(
                matches!(
                    cancel_ask("t", &["en"], path, "h"),
                    Err(KiffError::Unreadable)
                ),
                "{path} is refused before it's sent"
            );
        }
    }
}
