# Approving on this computer

The iPad's approval key signs only after Face ID or Touch ID (`Biometry.swift` ›
`ApprovalReadiness`). Each state has its own words: none enrolled, no passcode, turned off for
tafs, locked or not available now, and no Face ID or Touch ID at all. `tafs-core/approval.rs`
ports each of them with its words, `path`, and when Open Settings and Check again help, and
tests them in every shipped language.

This computer has no Face ID or Touch ID, and its key is in software, so it is always
`Unsupported` (`THIS_COMPUTER`). It can never approve, and checking again can't change that.

## In an approval's place (`ApprovalSetupView.swift`)

- **`ApprovalGate`** (`approval::gate`, app `approval::gate`): signed in with KIFF, while the
  device can't approve, `ApprovalNotReady` stands where the approval's button would be. The
  sample signs nothing for real, so it keeps the button.
- **`ApprovalNotReady`** (`approval::not_ready`): the state's short line (14, ink). Where it
  applies, it adds the note that a new face or fingerprint ends the approval key (12, dim), Open
  Settings, and Check again. For this computer, that's the line alone: "This device can't
  approve. Approve on another device signed in to your account."
- **`ApprovalNotice`** and `approvalBlocked` (`approval::notice`, `approval::approval_blocked`):
  the same words for a button that stays where it is, disabled.

## What this computer can't sign

Every button whose act this computer can't sign goes one way (`approval::refuse_then`): the act is asked of the phone at once,
since the press was the asking (`ask_phone::act_box`, for a session that may ask), and the button's place says who was asked,
the time left and how it ended, as on a card. Once the phone did it, what stood there is read again: every caller says what
(`approval::Then`), since a screen left as it was would offer the same act again. Where KIFF says that the act isn't asked
for, the line names where on the phone it's done ("This is done on your phone, in Devices.").

- **A press asks anew** unless an ask is on its way, open, or couldn't be read (`HeldAsk::under_way`): a pause may be over, or a
  phone added, since the last refusal.
- **An act with more to do beside its signature isn't asked for:** a removed taf's Cards are revoked first, which the phone's yes
  alone wouldn't do. The line says where it's done, with nothing sent.
- **Several changes in one press** (a taf shared with two people) are asked for in turn, and the sheet closes after the last.
- **An act that KIFF would take from this computer's own key** (`go_on: sign`, a group's name) isn't signed here yet: it reads as
  before.

 `ApprovalNotReady`'s line stays where there's no phone to ask, or no request to ask with.

What a press answers is brought into view (`widgets::into_view`): under the window's edge, the button seemed to do nothing.

Linux draws it in place of "Did this happen?"'s No and Yes (`docs/needs-you.md`).

## A view-only computer

Linux never signs. For each act the iPad signs, this computer draws the iPad's button, and the
sheet the iPad opens before signing, with its fields. The tap that would sign shows
`ApprovalNotReady`'s words where the iPad says why an act didn't go, and nothing is sent
(`tafs-core/src/signed.rs` › `tap`, app `approval::refuse`). The sample, which never signs, says on
that tap that it isn't in the sample ("This isn't in the sample. Sign in with KIFF to do it.",
`sample.not_in_sample`), and sends nothing.

`signed::signed` says which calls KIFF takes only signed, as the iPad's `KIFFClient` lists them:
- `signsSetup`: a taf's draft, alert targets, keys, the time zone, deleting the account, raising
  the limit, an approval window, groups and sharing, declining a request, "Did this happen?",
  resuming, and confirming a draft or ending its trial;
- `grantsAuthority`;
- the session's approval key and its relink;
- what the iPad signs beforehand: a device signed out, a computer's pairing, a passkey.

A call this computer makes as the session is a `signed::Unsigned`, which can't be made for any of
them. The route is matched as KIFF matches it, without its query, fragment or a trailing `/`, and
a path that isn't plain (`//`, `/./`, `/../`) counts as signed, so no spelling of a signed route
can be made unsigned. Each signed act (`signed::Act`) names the call the iPad would make, and the tests check
that none of them can be made.

At tafs cloud, `signed::signed_at_cloud` names what the device checks or signs before the iPad
sends it: a version switched to or made live, a trial opened (on a KIFF draft the phone signed)
or installed, and a taf removed for good. Every write to tafs cloud (`kiff::cloud_send` and the
rest) refuses those routes by path, whatever built it, read as `signed` reads a route.

The acts drawn this way: People & groups' changes, signing another device out, and the
account's time zone (`docs/account.md`); declining a request (`docs/usage.md`); sharing a taf and taking a share away (`docs/taf.md`); connecting an app
once its taf is picked (nothing is started, so nothing waits at planque), removing an app's
access, cancelling its request or sign-in, clearing a removed taf's connections and signing in
again, which are planque's (`docs/connect-apps.md`); removing a Slack
door, whose subscription at planque the device signs first, making a taf's waiting version live, which the device checks before
tafs cloud's switch begins, and removing a taf for good, whose `DELETE` the approval key signs
(`docs/taf.md`); Done and Skip it on a step a taf handed its owner, whose answer carries the
device key's signature (`docs/needs-you.md`; `signed` lists `POST /v1/me/handoffs/{id}/answer`);
and on the taf's dial, approving a held call once and an app event (`docs/taf.md`; `signed` lists a
held call's answers, `POST /v1/me/card-exceptions/{id}/approve-once|reject|change-card`). Revoking a Card isn't signed (it only takes authority away): it really goes, as
the session, unless KIFF keeps the session view-only. planque's acts
(`Act::at_planque`) have no route here at all: this computer's only planque call is its grants read.
Making a version live and removing a taf (`Act::at_device`) are checked or signed by the device before a call it makes as the
session; this computer never begins either, since a switch stops the taf until it's finished.

Approving an app event's subscription in Starts when is one the iPad disables itself where the
device can't approve (`approvalBlocked`): disabled here too.

A button the iPad itself wraps in `ApprovalGate` is the exception: there, as on the iPad, the
gate's line is drawn in the button's place (`approval::gate`), not the button. Raise the limit is
one (`docs/usage.md`); so is a connection's approval (`docs/connect-apps.md`); an app event's filters before its subscription is signed
(`AppEventApprovalSheet`, `app_event_sheet.rs`) is another: the sheet is drawn whole, its filters
as the iPad's `JSONEncoder` writes them, and the gate's line stands where Approve would. It opens
from the dial, pressing an app event to approve. From Setup › Starts when it doesn't, as on the
iPad while the device can't approve: Approve there is disabled (`approvalBlocked`).
`--app-event item.json` opens it for its screenshot.

Not on Linux: `ReadinessReader` reads again when the app comes back, but this computer's state
never changes. `openTafsSettings` opens tafs' iOS settings, which don't exist here, and
`Unsupported` offers neither button anyway.

## Approving with a passkey

**A Linux computer paired without a security key approves nothing**: it's view-only, and every
approval goes to the phone. Paired with one, it approves with that key (below): a USB security
key (a FIDO2 key with a PIN), as kiff/tafs `docs/computer-passkeys.md` describes for a computer
with no key store of its own. What a passkey approval carries is in `tafs-core/src/passkey.rs`:

- **The message** a device key would sign. One request is `kiff.request.v1`: the tenant, the
  method, the path with its query, the body's SHA-256 in hex, and `signed_at`. Two requests
  signed together are `kiff.requests.v1`. The drive doc's test vector is a test here.
- **The challenge**, `base64url(sha256(message))`.
- **The client data**, `{"type":"webauthn.get","challenge":…,"origin":"https://kiff.dev","crossOrigin":false}`,
  these exact bytes, in this order.
- **The checks before sending**, refused in this order:
  - authenticator data that can't be read;
  - a relying-party hash that isn't `sha256("kiff.dev")`;
  - no user presence, or no user verification;
  - a credential other than the one asked for;
  - a passkey that is backup eligible or backed up.
- **The header**: `KIFF-Passkey-Assertion: t=<signed_at>,a=<base64url JSON>`. Two requests
  signed together add `,with=sha256:<the other's hash>`.
- **`signed_at`**: RFC 3339 with milliseconds, in UTC, and never the same twice.

The tests sign as a key would (`authenticatorData ‖ sha256(clientData)`, P-256) and verify each
header as KIFF does.

The key's side without the key is in `tafs-core/src/security_key.rs`, ported from macOS 12's
`SecurityKey.swift`. The app will ask the key through libfido2 with exactly these, as macOS 12
does:

- **What's asked of the key** (`AssertionAsk`, `CredentialAsk`): a 32-byte client data hash and
  a credential id of 1 to 1023 bytes, refused before the key is asked. A new credential is
  kiff.dev ("KIFF"), ES256 only, not discoverable, with a user id of 1 to 64 bytes. Presence is
  asked, and `uv` is left out because the PIN verifies the person (some CTAP2.0 keys refuse
  both). The UV flag is still required in the answer. The key waits two minutes for its touch.
- **Why the key gave no answer** (`Failure::of`, libfido2's codes from `fido/err.h` 1.17.0):
  - a wrong PIN, with the tries left;
  - blocked (including a wrong PIN with no tries left), or paused after three in a row;
  - no PIN set;
  - another key;
  - not touched in time;
  - denied;
  - unplugged;
  - anything else, by its code.

  The app adds no key, several keys, a U2F-only key, and a PIN missing, too short, too long or
  already used.
- **The PIN** (`Pin`): taken from the bytes typed, which are cleared whether it's taken or
  refused. It needs at least 4 characters and at most 63 bytes, with no NUL. It's handed to the
  key once as a C string, then cleared, even if the call panics. It's also cleared when dropped,
  and it never prints.
- **A new credential's attestation object**: `fmt`, `attStmt` and `authData`, in CTAP2's
  canonical order.

The key itself is `crates/tafs-app/src/fido_key.rs`, ported from macOS 12's `FidoKey.swift`.
It asks the one key plugged in through libfido2, with exactly those asks:
- **It loads the system's `libfido2.so.1` at runtime**, the first time a key is asked
  (Debian and Ubuntu's `libfido2-1`, Fedora's `libfido2`, 1.14 or later for the raw
  authenticator data). macOS 12 builds the library from pinned source instead. This way the app
  builds and runs without it, and a computer without it says so (`Missing::Library`,
  `Missing::TooOld`).
- **It starts libfido2 once**, with no U2F fallback. Its log goes to a handler that says
  nothing, set after `fido_init` (which sets its own when `FIDO_DEBUG` is set), so the frames
  sent to the key are never printed. The environment is left as it is, since changing it while
  other threads read it isn't safe.
- **It opens one key only**, with a PIN set. No key, several keys, a U2F-only key or a key
  without a PIN is refused before anything is asked of it. The key waits two minutes for its
  touch.
- **It asks only two things of the key:** `fido_dev_get_assert` and `fido_dev_make_cred`. It
  reads the retry count after a wrong PIN and for the PIN sheet. It never resets the key, and
  never sets or changes its PIN.
- **The PIN goes to the key once**, and is cleared whether or not the key was reached.
- **A request can be cancelled at the key** (`fido_dev_cancel`) from another thread. An
  `OpenKey` is one request, as macOS 12's `run` makes a new one each time. Once cancelled, it
  stays cancelled.
- **The answer is raw:** the authenticator data, the signature and the credential used, or the
  attestation object built from libfido2's three parts. `passkey::refusal` checks it whatever
  libfido2 says.

It's asked only when the person adds the key at pairing or approves with it. Its tests ask with
no key plugged in: where libfido2 is installed it finds none, and where it isn't, it says it's
missing. Either way, no PIN is left held.

**The PIN sheet** (`crates/tafs-app/src/pin_sheet.rs`) is ported from macOS 12's `PINSheet.swift`,
with its words from `SecurityKeyWords.swift` (`security_key::words`). It shows:
- the title ("Approve with your security key", 15 semibold) and what it asks (14, soft);
- the tries left, read from the key before the PIN is asked (13, dim);
- PIN, then the field; "Touch your security key." in amber while the key waits;
- each failure in its own shared `approval.security_key.*` line (13, red);
- Cancel and Approve.

How it behaves:
- **Each failure has its own line:** no key, several keys, a key that can't check a PIN, no PIN
  set, a PIN that's too short or too long, a wrong PIN with the tries left in each language's
  plural, locked, three in a row, another key, not touched in time, not allowed, unplugged.
- **Anything else** (an answer KIFF would refuse, a libfido2 that's missing) says the key
  couldn't sign, never that the key declined.
- **The sheet stays open to try again,** except for a locked key, or once the request has gone
  to KIFF (`KeyError::Sent`). Cancel or closing it approves
  nothing. If the key is waiting for its touch at that moment, the request is stopped at the key
  (`StopKey`, `OpenKey::cancel`, as macOS 12's sheet does), so a touch afterwards signs nothing.
  The attempt then answers `Cancelled`, and its caller sends nothing.
- **The PIN** is taken from the field as bytes and the field emptied at once. It's handed to
  the key once off the main loop, then cleared. As on macOS 12, GTK's own entry held the
  characters while they were typed, and this app can't zero that memory.

It opens when the person adds the key at pairing ("add" mode) and for each approval. For a
screenshot, `--page pin-sheet` shows it with canned answers (five tries left, no key plugged in):
no key is asked there, and nothing is signed.

## Registering the key at pairing, and approving with it

The contract: a computer whose device key is in
software pairs with `kind: "passkey"` and a **security key's credential**, and KIFF makes its
session `approval_mode: "passkey"`. The device key still grants nothing: only a fresh assertion
from that key approves, one request at a time, with presence and the PIN. Everything below waits
on KIFF's side of it (kiff/cloud#96), and is on (`passkey::ENABLED`).

**At pairing** (`pairing.rs` › `add_key`, `tafs-core/src/pairing_key.rs`):
1. With one key plugged in, the PIN sheet opens in its "add" mode before the code shows: "Add a
   security key", its ask, Add, and "Pair without a security key" in Cancel's place, which pairs
   view-only as today (`words::add_sheet`). No key, or several, pairs view-only too.
2. The key makes a credential for kiff.dev over `kiff.passkey.pair.v1\n<nonce>\n<pub>` (KIFF's
   `PairingCredentialMessage`), so it's made for this pairing and no other: a `webauthn.create`
   client data with that message's hash as its challenge.
3. The credential is read as KIFF reads it (`read_created`): kiff.dev's hash, presence and the PIN,
   an attested credential, not backup-eligible, and exactly an ES256 P-256 key, which becomes SPKI
   DER. Anything KIFF would refuse is never sent.
4. The code names it: `credential: {id, public_key}`, base64url. The check code is over the
   device key and the credential's key (`pairing_key::check_code`, KIFF's `PairingCode`), so the
   six characters the phone shows vouch for both.
5. The claim carries `credential_proof`: the client data and an attestation object of format
   `none` over the key's authenticator data. The key's own attestation is never sent.
6. The session keeps the credential only when KIFF answered `passkey` (`kept_with_key`). Any
   other answer keeps it view-only: the app never claims more than KIFF granted.

**Approving** (`key_approval.rs`, from `approval::refuse`): signed in with such a session, a tap
that would sign asks the key instead, for the acts whose whole request this app writes
(`Act::request`, the iPad's `KIFFClient` bodies: groups and their members, signing a device out,
the time zone, sharing, resuming, discarding a setup, removing a taf, going back from a trial, a trial's Card confirmed in KIFF to start trying it or to install it (`Act::ConfirmDraft`: KIFF's `POST /v1/me/agent-drafts/{id}/confirm` and nothing else, tafs cloud's own trial calls going as the session after it; [taf](taf.md#its-versions-and-its-trial)), a held call's "Allow this from now on" (`Act::AllowFromNowOn`: the same confirm, with the hold when it goes too, signed only when KIFF's draft is exactly what was offered; [needs you](needs-you.md#allow-this-from-now-on)), removing one of the account's own passkeys (`Act::RemovePasskey`), and an API door's
reopening, a key's revoking and the door's removal, at tafs cloud, whose `doorSigned` takes the
passkey header as the device's; then the doors are read again). **An API door's New key stays on
the phone**: its answer is the key, shown once, which this computer can't keep
from a screen recording or a clipboard manager's history.
- The request is the message a device key would sign (`kiff.request.v1`: tenant, method, path
  with its query, the body's hash, `signed_at`), its hash the challenge.
- The PIN sheet asks the key once. Its answer is checked (`passkey::header`'s refusals), and the
  request goes with `KIFF-Passkey-Assertion`, to KIFF, or to tafs cloud for what it takes signed
  (`Act::at_cloud`). `kiff::send_with_key` sends only the act's own request, byte for byte, and a
  call to KIFF only where KIFF takes it signed.
- **Approve once on a held call** (as the Mac's tafs-macos#162): its answer is signed, not its
  request. The key approves KIFF's `kiff.answer.v1` message (tenant, hold, `approve-once`, an empty
  next step and note, the hold's `accounting_version`, `signed_at`), and the assertion goes in the
  answer's body (`{"signature":{"signed_at", "passkey":{…}}}`, `passkey::answer_body`), to
  `POST /v1/me/card-exceptions/{id}/approve-once`, with no `KIFF-Passkey-Assertion` header
  (KIFF's `checkPasskeyAnswer`). It's offered on the taf's dial and on Needs you's card, where
  "Answer in KIFF" stays as the other way. A hold whose accounting version wasn't read can't be
  signed here: the phone.
- **Extra room** (`change-card`, the iPad's over-total branch): on a call over a total the Card
  keeps across calls, where Approve once can't pass, someone who manages Cards gives this call
  extra room until that total resets, signed the same way (`kiff.answer.v1` with `change-card`,
  `POST …/card-exceptions/{id}/change-card`), with the iPad's over-total line for managers.
- **Then the run goes on** (`continueHeld`, kiff/tafs#206): once KIFF takes Approve once or Extra
  room, from Needs you's card or the dial, `POST /v1/tafs/{id}/holds/{exception}/continue` goes to
  tafs cloud as the session, so the run that paused on the call goes on now, not at kiff/agents'
  next sweep. A 409 (`not_paused`) is the run already gone on, as KIFF's alert often makes it
  first: nothing is said. When no run waits on the call any more, tafs cloud answers 404
  `run_ended` with its words in the owner's language (kiff/tafs#1812): Needs you's card (or the
  dial) shows them, and the taf's chat says them as a run that failed part-way does, with Retry on
  the owner's last message (`runEndedAfterApproval`, `TafChat::run_ended_after_approval`).
  Unreached, or refused otherwise, why is said, in tafs cloud's words or the app's: never
  swallowed (`held::read_gone_on`, `needs_you::go_on`). A taf tafs cloud doesn't hold (KIFF's agent
  alone) sends nothing.
- **Then back to the chat that asked.** When the run went on and tafs cloud's answer names the
  chat (`chat: {taf, session}`, only for the person's own chat with that taf: not a trial, a job's
  run, a door's or another person's), an answer given on Needs you opens that taf, its chat, as
  the iPad goes back to the chat that asked (`held::asking_chat`, `held::back_to`). Only while Needs you is still
  shown: someone who moved on during the round trip stays where they went. And only to the call's
  own taf: a chat named on another stays here. With no `chat`, a 409, or
  `run_ended`, the app stays where it is. From the dial, or a card in the taf's own chat or page,
  it's already there, so nothing moves. Home's steps carry the same `session`
  (`YourStep::session`), read but not used: this computer doesn't send a step's Done or Skip it.
- **A fill in the person's Chrome is the phone's alone** (kiff/tafs docs/chrome.md: "never an
  allowing answer without its release"). A held call whose `browser` block carries `sealed_fill`
  (a saved password or username) or `fill` needs the phone's release beside its answer, and this
  computer has no approval key to make one. So Needs you's card and the dial offer neither Approve
  once nor Extra room on it, and the card says "Approve on your phone instead"
  (`held::needs_release`, `CardLines::needs_release`), and the key's answer refuses one too
  (`signed::Act::answer`, `held::release_needed`). KIFF's own page stays where it was.
- **Coach's held install of a version is installed, never approved once** (kiff/tafs#206:
  approving it is installing it). Any held `version_install` is one, keyed on the action
  (`HeldCall::is_install`), as `allow::allowable` already reads it: any agent's, and whatever its
  arguments say, so arguments that don't read never make it an ordinary call. Only a `taf` that's
  text and a version `n` that's a whole number above 0 name what an install elsewhere is matched on
  (`held::install_of`, as the iPad's `KIFFMapping.install`). Needs you's card and the dial offer neither
  Approve once nor Extra room on it, and the card says "Install it from its card: the version goes
  live, then Coach hears." (`CardLines::install`). The key's answer refuses one too
  (`signed::Act::answer`, `held::install_held`).
- **Once that version is live from this computer, Coach's held install of it is answered** (the
  iPad's `useVersion(approving:)`, Android's tafs#2867, Windows' `AnswerHeldInstallAsync`). After
  Install this version or Finish goes live (`POST …/live`), or a trial's Install does (`POST
  …/trial/install`), KIFF's held calls are read again and the one install whose arguments name
  this taf's id and this version exactly is found (`held::held_install_for`: by KIFF's record,
  never a name; only Coach's, held for Coach's agent in KIFF, `/v1/setup`'s `kiff_agent`, as
  the Mac and iPhone answer it, so another agent's stays in Needs you and with no Coach agent
  read none is answered; only one KIFF lets be approved once; never one that needs the phone's
  release). The key then approves it once, with
  its own touch, under "Answer {summary}" (`signed::Act::ApproveInstalled`, signed as Approve
  once's `approve-once`). `ApproveInstalled` is signed only for a hold surely read as an install
  (`held::read_as_install`: a poisoned record says no), and Approve once still never is, so
  nothing but a live version answers one. Nothing held, a read that fails, a key that can't
  approve, or a screen closed meanwhile asks nothing, and the hold stays in Needs you. A refusal
  is said in a dialog of its own, "KIFF doesn't take your answer to this one.", with KIFF's why.
  Only the first such hold is answered, as Windows does: one touch.
- **Disconnect and Clear** (as macOS 12's with Touch ID):
  ending a connection only takes access away, so on a computer with a security key the key's
  touch and PIN check the person, and then this computer's device key signs each connection's
  `DELETE …/grants/{id}` at planque, one of its safe routes (`planque::Safe::Disconnect`,
  `signedSafe` at planque, as Unpair). What the key signs is `tafs.presence.v1` (the tenant,
  `signed_at`, each `DELETE grants/{id}`), never sent and never a message KIFF takes; its answer
  is checked as KIFF checks one (kiff.dev's, present and verified, the credential asked, not a
  synced passkey), and its signature against the registered key's public half, kept from the
  pairing code (`passkey::signature_holds`), since nothing else ever checks it, before anything
  goes. A session kept before that public half was asks the phone instead. The sheet names it as the question did ("Remove access
  to Slack?", "Clear 2 connections from removed tafs?"), and Setup's sheet closes once it went, so Setup is read
  again. A connection planque already ended (404) counts as ended. Anything that grants access
  (connecting, Sign in again, keys, approvals) never goes this way, and a computer with no key
  gets "Approve on your phone instead" (`key_approval::end_with_presence`, `can_end`).
- **Removing a taf for good** goes in the iPad's order (`AppModel.removeTaf`): the key approves,
  then its Cards are revoked at KIFF with the session, one plain call each, then tafs cloud's
  `DELETE` goes with the approval. What didn't go is said in the app's words: Cards KIFF didn't
  revoke, the parts tafs cloud couldn't remove (`removal::after`), or that tafs cloud didn't
  answer (`removal::cloud_did_not_answer`).
- **The sheet names the act** in its lead ("This needs your security key: {act}. Plug it in,
  then touch it and enter its PIN."), `{act}` being the iPad's own Face ID reason for it
  (`approval::refuse_as`, `people::prompt`, `Act::own_prompt`). A held call's Approve once and
  Extra room name the call, as the iPad's `AppModel.answer` does ("Answer {summary}",
  `needs_you.prompt.answer`), on Needs you's card and on the dial's face.
- Once sent, the sheet closes, whatever comes back. A refusal shows KIFF's own line where the
  act's line is. A lost answer shows the network's line, and the sheet offers no second PIN try:
  the act may already have reached KIFF, and a new assertion would send it again (a group made
  twice). With no line to show, it's the shared "couldn't sign" line, never a code name.

Still refused here, whatever the key: planque's acts (their own signing), a held call's or a
step's answer (its signature is in its body), and Make live (the device checks it first).

### Raise the limit and Decline: the key's touch, then the device key

KIFF takes these two only signed by the device key (`KIFF-Device-Signature`, its signed
routes), never as a passkey's approval. A device key on a computer's disk proves no one is there,
so, as with Disconnect, the device key signs only after the security key checked the person, by
touch and PIN, for that very request (`tafs-core/device_signed.rs`, `key_approval::sign_with_presence`):
- **Every try, a new request.** Each PIN try builds the act's request with a new `signed_at`
  (`device_signed::Request`), and its `kiff.request.v1` message. Nothing is kept from a try before.
- **What the key answers over.** `tafs.presence.request.v1`: the tenant, `signed_at`, and that
  message's SHA-256. It's never sent anywhere. Its first line keeps it from ever being a message
  KIFF would take as an approval.
- **The answer, checked.** It's checked as KIFF checks an assertion (kiff.dev's, present and
  verified, the credential asked, not a synced passkey) and by the registered key's own
  signature. Only that makes a `Presence`, which nothing else can make or copy.
- **Then the device key.** It signs by taking the request and its `Presence` both, and only when
  the presence is that request's: `t=<signed_at>,v1=<base64 DER ECDSA>`.
- **Then KIFF.** `kiff::send_device_signed` sends only the act's own request, once. KIFF sees
  only the device key's signature: the security key's check is this computer's own guarantee,
  which KIFF can't verify (the agreed design, as for Disconnect). The sheet then
  closes, as an approval's does. `can_approve` and `send_with_key` never take these acts.

Raise's sheet shows, under its lead and before the touch, tafs cloud's offer ("Raise the limit to
€300") and the limit it's raised from ("The spend limit is €200 now."): the signed `from_cents`,
formatted here in the currency tafs cloud names beside it (`raise.currency`, ISO 4217, at that
currency's own decimals), never a guessed one. Without a currency named, nothing is raised.
Without the limit it's raised from, nothing is raised: "The limit can't be raised from here right
now." KIFF's 409s are said in the app's words: the limit changed meanwhile (the balance is read
again, offering the raise from the limit it is now), or it's as high as the app may raise it.
Decline signs the note as it stands at the tap; declined, its sheet closes and the requests are
read again. Not declined: "The request wasn't declined. {why}".

With no security key, or a session kept without the key's public half, both stay as before: the
can't-approve line, and nothing sent.
