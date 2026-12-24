# Adding this computer with a phone

How a Linux computer gets a session that may ask for approvals: a phone that already approves
signs this computer's key. The iPad has no computer side to port (it has the phone's side,
`PairComputerView`, not for Linux); this is tafs-macos's pairing (`docs/pairing.md`,
`Messages.swift`, `Signing.swift`, `Client.swift`, `SignInModel.pair`, `SignInView.pairing`,
`QRCode.swift`), after its #25 and #30, against KIFF's desktop-client contract §5. The logic is
`tafs-core/src/pairing.rs`, tested there; the screen is `crates/tafs-app/src/pairing.rs`.

## Where it opens

- **The first window's right half** (`PairSignInView(embedded: true)`), its code shown once the terms
  are ticked, in the half's own words ([sign-in](sign-in.md#the-welcome)). Continue on the other half
  puts it aside (`Pairing::pause`): its claim stops and **Show the code** starts a new one. A first
  sign-in with no ticked version makes no code (`pairing::consent`).
- **The view-only notice** beside the sidebar: **Add this computer**. The pairing replaces the
  view-only session (below). Once paired, the notice has no button and says approvals go to the
  phone ([home](home.md)).
- `--page pair` opens it over the welcome; with `--screenshot` its code is made here and never
  claimed.

## The code (`pairing::Payload`, `check_code`)

1. **The keyring first.** Before a code shows, the keyring is asked to take a session
   (`store::check_writable`, macOS #30's `SecretStore.checkWritable`): the session kept is written
   over itself and read back, or, with none, an empty item is written, read back and deleted. If
   it refuses, the pairing stops there, with no code and nothing for the phone to approve, and
   says what it needs in `pair.keyring_refused`'s words: a keyring that's running and unlocked
   (GNOME Keyring, KWallet, KeePassXC), then a new code. That line is the whole note, as the Mac
   draws `pair.keychain_refused`: it already says to show a new code and try again, so it never
   goes inside `pair.failed` (`Step::Refused`). The keyring's own error goes to the log only.
2. **A new device key and a new nonce** (32 random bytes, base64url) for each code. KIFF refuses a
   pairing for a key that's already a device's, so a view-only computer never pairs its old key.
   That refusal (409 `already_paired`, or `key_registered`) is said in words, alone:
   `pair.refused_key_registered` ("this computer is already paired with your account"), never KIFF's
   code inside `pair.failed` (`claim_step`). The next code is a new key, so showing one works.
3. **The QR code's text**, `kiff.pair.v1`, keys sorted, slashes as they are:
   `{"exp","key_store":"software","kind":"passkey","name","nonce","platform":"linux","pub","v"}`.
   `pub` is base64url (no padding) of the key's SPKI DER; `exp` is RFC 3339 UTC to the second, 5
   minutes ahead; `name` is "tafs on Reception", by the computer's own name, in the person's language. Linux's key is in
   software, so the code says so and carries **no approval key**: KIFF never lets that key approve.
4. **The QR code** is the text as bytes (byte mode), error correction M, black on white with a
   white margin, drawn as squares so it stays sharp at any scale. A test reads it back from the
   image, as a phone's camera would.
5. **The check code**: the first 6 characters of base32 (RFC 4648, no padding) of SHA-256 of the
   key's SPKI DER. The phone shows the same 6 before it approves.

## The claim (`pairing::claim`, `wait`)

`POST /v1/pair/claim` with `{"nonce","pub","proof"}`; `proof` is the key's signature (ECDSA
P-256, DER, standard base64) over `kiff.pair.claim.v1\n{nonce}\n{sha256 hex of the SPKI DER}`.

- It waits 3 s before the first claim and between claims. 400 `authorization_pending` claims
  again; 400 `slow_down` adds 5 s to the wait for good; past the code's 5 minutes it ends as
  expired without claiming again (never more than 10).
- Any other answer ends the wait: 400 `expired_token` is "This code expired." with **Show a new
  code**; anything else is "This computer wasn't added: {why}. Show a new code and try again."
  with **Try again**, where why is KIFF's own code (`invalid_proof`) or the app's line for what
  happened (offline).
- The answer is the session (`access_token`, `expires_in`, `tenant`, `subject`, `device_id`). It
  **approves nothing** whatever the answer says (`pairing::kept`): this computer's key is in
  software, and KIFF lets a software key approve nothing. KIFF answers `phone` when the phone
  that paired it can be asked to sign its acts (below), and `view` otherwise; `phone` is kept as
  said, and any other word as view. A `phone` session meets every check a view one does. The
  view-only notice is then drawn from KIFF's
  `/v1/me` (`approval_mode`), as for any session. It is also kept as paired
  (`KeptSession.paired`), so the notice says approvals go to the phone, with no button.

## Asking the phone (`asks`)

A `phone` session approves nothing here, but it may ask the phone that paired it to sign one act
(KIFF's `POST /v1/me/asks`), from wherever it was pressed ([approval.md](approval.md#what-this-computer-cant-sign)).

- **KIFF alone says what may be asked for.** It has the one table, and no list of routes stands in this app, so an act that KIFF
  opens to a computer one day needs no change here. What isn't sent is what can't be an ask at all: a path with an escape, a
  query, a fragment, an empty, `.` or `..` segment, and an act of planque's, which has no request here. Two requests have no act
  and go in one form each (`Ask::of`): Coach's tools batch, and planque's approve of a connection.
- **A refusal says how the act goes on** (`go_on`, read once in `go_on.rs`): `on_phone` and `not_yet` name the phone's own screen
  for it (`Act::place_key`), `add_phone` is said as having no phone, and a word this app doesn't know, or none, reads as before.
- **The ask is the act's own request** (`Ask::of_act`): `{"method", "url", "body"}` in that order,
  the url `https://` on the act's service (`api.kiff.dev` or `cloud.tafs.kiff.dev`), the body
  as text byte for byte, at most 64 KB, the whole ask at most 68 KB. A switch, which this computer
  never begins itself, is asked with the body it would send.
- **Only a computer added with a phone** whose session KIFF calls `phone` asks (`asks::may_ask`);
  a pairing with a security key KIFF didn't take keeps `phone` too, with no key.
- **Signed by the device key with nothing asked of the person** (`Ask::sign`), over
  `kiff.request.v1` for `POST /v1/me/asks` and the ask's bytes, as the talks-first draft is: the
  ask grants nothing; the phone's signature does.
- **KIFF's answers** (`Asked::read`, `Refused::read`): the ask's id, status and end, a time KIFF
  always says (an answer with none isn't KIFF's, so no wait goes on with no end); a status
  of `open`, `done`, `declined`, `expired` or `ended`, and any other word as not known, never as
  done, and still waited on until the ask's end; refusals `409 ask_open`, `403 asks_paused`, `403 view_only` (its phone removed: the screen that asks keeps the session as view from then on),
  `400 not_askable`, with its `go_on`, and `503 ask_unavailable`.
- **Sending and waiting** (`asks::ask`, `asks::check`, over the app's `asks::Calls`): nothing is
  sent for a session that may not ask, or for an act with no request of its own. KIFF's `201` must name an
  id this computer can read again (an id the phone reads, so its path is the ask's own), or it
  isn't an ask. Each read goes to that ask's own path, and an
  answer about another ask, or a failed read, is no answer: the wait goes on, never shown as done.
  A `401` ends the session.
- **A pause** says how it's ended (`approval.ask_paused_how`: Devices in tafs on the phone), with Ask again beside it, so the card
  isn't a dead end once it's lifted.
- **Which held calls offer it** (`CardLines::asks_phone`): only one KIFF serves as `askable: true` on
  `GET /v1/me/card-exceptions`, read whole, with its id and accounting version. KIFF says why not in
  `askable_reason` (`not_held`, `expired`, `not_approvable_once`, `install`, `phone_only`, `unchecked`), and
  `POST /v1/me/asks` checks the same rule, so this computer keeps no copy of it. A hold KIFF says nothing about
  is never offered.
- **The lines that name the phone** (`asks::shown`): sent, approved, declined, no answer and
  paused each name the phone as KIFF gives it (`phone_name`, cleaned). With no name, each takes its
  own whole line (`<key>_unnamed`, "your phone"), since the ask only goes to the phone this
  computer pairs with; "A device" is never put into a sentence.

## The session

- **The new session and its key are kept first**, read back from the keyring. If the keyring
  refuses then, the new session is signed out at KIFF and the pairing says so in the same words.
- **Then** a view-only session it replaces is signed out at KIFF, with its own token.
- If the pairing doesn't happen (the code runs out, KIFF refuses, the person cancels), nothing is
  kept and nothing is signed out: the computer stays as it was.
- **Cancel** stops the claims. A session handed over to a pairing that closed is signed out at
  KIFF at once, never kept.
- No request, answer, token or signature is logged.

## The screen

| Step | What it shows |
|---|---|
| The code | "Add this computer with your phone" (24 bold), the QR code (220, on white, rounded), "On your phone, open tafs, then Account, Devices, Add a device. Scan this code.", "Your phone asks if your computer shows this code:", the check code (mono, bold), and "Waiting for your phone…" |
| It ran out | "This code expired." and **Show a new code** |
| It didn't work | "This computer wasn't added: {why}. Show a new code and try again." in red, and **Try again** |

Cancel is at the top left, as the sign-in's.

## The network

The app's HTTP goes through the proxy the desktop names (`HTTPS_PROXY`) and trusts this
computer's certificate authorities, so a network that requires a proxy reaches KIFF too.

## Tests

`cargo test -p tafs-core pairing`: base32 against RFC 4648's vectors, the check code, the code's
exact text, the nonce, the proof verified with the public key, the claim's body, every answer the
contract names, a paired session kept view-only whatever the answer says, and as `phone` when
KIFF says so, the wait's pace, its end with the code, and a cancel. `cargo test -p tafs-core
asks`: each act's ask byte for byte, a request written by hand refused, paths that
aren't plain, KIFF's word for how a refused act goes on, the body's limit, the device key's signature over the ask and never over the act,
only a `phone` session asking, and KIFF's answers and refusals. No test reaches the network.
