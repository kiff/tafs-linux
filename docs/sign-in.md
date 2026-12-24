# Signing this computer in

One signed-out window, as the Mac's: **Sign in with KIFF** in the person's browser, and **Sign in
with your phone** by its code, both behind one tick for the terms ([the first window](#the-welcome),
`welcome.rs`). It's the only place a sign-in starts: Account › Sign in with KIFF, in the sample,
forgets the sample and opens it. What the two ways share is in `tafs-core/src/signin.rs`; the ways
themselves are `app_signin.rs` and `pairing.rs`, tested there.

## No sign-in without the tick

KIFF records a person's consent from the terms version a sign-in carries, so each way carries the one
ticked:
- **the browser's:** `app_signin::Attempt::token_body` takes the version, and Continue starts nothing
  while none is read;
- **the phone's:** `pairing::consent` makes no claim for a first sign-in with no version. A computer
  that's signed in already, view-only, and adds itself with the phone replaces its own session.

KIFF's device code, a code typed on KIFF's page, records no consent, so this app has no such way in, and
a test (`no_way_in_goes_round_the_terms_tick`) refuses one coming back. Only the person ticks the box: both ways
take the version from the tick itself, and the pages below that show it ticked draw it for a screenshot alone
(`only_the_person_ticks_the_terms`). Taking it back, or Cancel, stops the attempt wherever it is: a code
isn't sent, and a session KIFF hands over meanwhile ends there and is never kept (`app_signin::trade`). Both ways in, the browser's and the phone's, end in the same step
(`app_sign_in::landed`), which gives up a session the person stopped as it was being kept. Adding this
computer with the phone rests on the session it was started on: it ends with it (`pairing::session_ended`), and that's read
again as its own session lands (`pairing::stands`).

## After either way

- **Either way ends on the celebration** (`ConnectedView`, `crates/tafs-app/src/connected.rs`),
  over the account just opened: the computer and the phone joined, a check between them; "You're
  connected." and "Let's build great things together." (30 bold); **Let's go**, which closes it.
- **The drawings are shapes only**, drawn here: no letter, number or word (rule 14). Every word is
  a shared key.

`--page welcome` draws it with nothing reached, `--page welcome-ticked` with the phone's code,
`--page welcome-waiting` with Continue pressed, `--size 700x900` narrow; `--page connected` the
celebration (CI's `welcome`, `welcome-ticked`, `welcome-waiting`, `welcome-narrow`, `connected`).

## The welcome

The first window, before anyone is signed in, in two halves of the whole window, as tafs-macos's
`SignInView` (`welcome.rs`). Each half's content is centred, at most 400 wide. Under 920 wide they
stack, the phone's under KIFF's, and a short window scrolls.

- **On the left, Sign in with KIFF:** board 1, first run (a card opening, in shapes:
  [illustrations](app.md#illustrations)), the title (30 bold), the one tick and its links (below),
  **Continue** (the brand's button), off until the box is ticked, and Try it with sample data (the
  outlined one), which never waits on the tick and opens the [sidebar](home.md) over the sample.
- **On the right, Sign in with your phone,** on the raised colour. Until the tick: its drawing
  (`connected::phone_art`), its title and a Continue that's off. Once the box is ticked and the
  terms version is read, this computer's [pairing](pairing.md) code shows by itself. With a security
  key plugged in it waits for Continue, since adding the key opens its PIN sheet
  (`SignInPlan.showsCode`).
- **One way at a time:** Continue on the left puts the phone's code aside, with **Show the code**;
  Show the code there ends the browser's wait. Taking the tick back stops both.

**The one tick** (K5, kiff/tafs `docs/onboarding.md` step 1; `OnboardingView`, `ConsentTick`):
"I agree to KIFF's Terms of Service and the tafs Terms", each name a link to its page in the app's
language (KIFF's at `kiff.dev/<lang>/terms`, tafs's at `kiff.dev/<lang>/tafs/terms`). Under it,
privacy as two links, never ticked, and the age line: this computer's country's own age where the
law asks more than 16 (`onboarding::age_line`, from `ages.json` at the pin and the region of
`LC_ALL`, `LC_MESSAGES` or `LANG`), else the line every country reads. The box is its own control,
so a link opens its page and never ticks it.

## Signing in inside the app (Continue)

`tafs-core/src/app_signin.rs`, `crates/tafs-app/src/app_sign_in.rs`; KIFF's contract is
kiff/cloud's `api/internal/appsignin/README.md`.

1. **The terms version** in force is read as the welcome shows (`GET /v1/auth/app/terms`), so the
   version sent is the one the person saw. With none, Continue says signing in didn't work, and
   nothing opens: consent is never skipped.
2. **Continue opens KIFF's page in the person's browser:** `/oauth/authorize` with
   `client_id=tafs-app`, `redirect_uri=dev.kiff.tafs:/oauth`, a fresh S256 challenge over a
   43-character verifier, a fresh 256-bit `state`, and `ui_locales` where KIFF's page speaks the
   app's language. There's no private browser on a computer: the browser's own cookies come in,
   and KIFF's rule that the person acts on its page for each request is the guard (kiff/cloud#23).
3. **The way back:** KIFF sends the browser to `dev.kiff.tafs:/oauth?code=…&state=…`. The desktop
   hands it to tafs through the `.desktop` file's `x-scheme-handler/dev.kiff.tafs`. Run plainly,
   tafs is one app on the desktop (`HANDLES_OPEN`), so a second launch hands the link to the window
   that waits for it. **A window started with options** (`--lang fr`, a screenshot) is its own
   (`NON_UNIQUE`) and never hears the link: to try Continue by hand, start tafs with no options.
   GIO hands the link to `open` byte for byte (`app_sign_in` tests it through
   `g_file_new_for_commandline_arg`). Only this attempt's link is taken: `dev.kiff.tafs:/oauth` exactly, its
   `state`, each field once. Any other link is dropped, not even read as a refusal.
   - **An AppImage** has no install step, so on its first run it writes its own entry to
     `~/.local/share/applications/dev.kiff.tafs.desktop` (its `Exec` is the AppImage where it
     is, escaped as the Desktop Entry spec asks; a path with a control character isn't written)
     and asks `xdg-mime` to make it the scheme's handler (`scheme.rs`). An entry a package
     installed is left alone.
4. **The token:** `POST /v1/auth/app/token` with the code, the verifier, the terms version and
   this computer's key and name (`signin::start_body`). The session is kept in the keyring
   (`app_sign_in::keep`), then the celebration, then the three cards.
5. **How Continue ends otherwise:**
   - declined on KIFF's page (`access_denied`): nothing is said;
   - signing in inside the app is off (`unsupported_client`): "Signing in inside the app isn't
     on yet.";
   - the terms changed since the tick (409 `terms_outdated`): the box is unticked, "The Terms
     changed since you ticked the box…", and the new version is read. The code is kept for 50 of
     its 60 seconds, so the new tick sends it again without opening KIFF's page twice;
   - anything else: "Signing in didn't work.", the tick kept, Continue free again.
   - **While the browser has it,** "Waiting for your browser…" (`needs_you.waiting_for_browser`)
     stands in Continue's place, as on Windows, with **Open the browser again**
     (`connect.open_browser_again`: the same attempt's page) and **Cancel**, which puts Continue
     back. A computer has no "came back from the tab" signal, so a browser closed with no answer, or
     a link nothing on the desktop handles, leaves that wait on screen, never silence. The phone's
     half stays beside it with **Show the code**, for a computer whose browser can't hand the link
     back.
   - **The link back** asks the desktop to bring the window that waits to the front.
6. **The phone's way** carries the same terms version on its claim (`terms_version` on
   `/v1/pair/claim`, `pairing::claim_body`). Terms that changed close the pairing and
   untick the box, as Continue does.

## The first Home

Signed in with no taf, for someone who may use Coach, the Overview shows the first Home under
board 2 (the iPad's `HomeView` 137–152, on every desktop):
tafs cloud's own empty line when it sends one, else "No tafs yet" and what Coach does; **Ask
Coach**, a new conversation (`startNewTaf`); and **How tafs works**, the cards and the legal pages
(`overview::with_first_home`, `overview.rs` › `first_home`).

## The welcome, once per person (`first_welcome`)

"You're connected" and the three cards after it are the first-run welcome. tafs cloud keeps
whether this person has seen it (kiff/tafs `GET`/`POST /v1/me/welcome`, the shared flow
`contracts/flows/welcome.json`), so it shows right after a person's first sign-in, on this
computer or any other device, and never again. No mark on this computer decides it.

- **Asked first:** as soon as either way of signing in has the session, before the account's own
  reads, so they never hold it (main.rs `connected`). The app waits at most 4 seconds
  (`first_welcome::WAIT`, as Windows): later than that, no welcome.
- **Shown only on a 200 with `welcome.show: true`,** for the session still signed in. A refusal
  (whatever its body says), an older tafs cloud (404), no answer, a late one, or an answer without
  `show` draws none: missing it once is better than showing it again. An answer for a session
  that has ended or been replaced since is dropped (`first_welcome::decide`).
- **Let's go** sends `POST /v1/me/welcome` with `{}` and goes on to the three cards whatever tafs
  cloud answers. A `POST` that fails only means the welcome may show once more.
- `tests/flows.rs` › `the_welcome_follows_the_file` runs the shared file at the pin: each read
  through `decide`, what Let's go sends, and any key in the file it doesn't read fails it.

## The three cards

After the celebration (the welcome above), and again from Account › How tafs works (`onboarding.rs`, the iPad's `OnboardingCards`, `HowTafsWorksView`):
Your tafs (the sample's three tafs that move no money, as Home lists them), A Card is your
permission (the sample's Support replies Card, 12 of 40 used today, issued by you, drawn by the
Card tab's own face), You stay in control (Needs you's card over the sample's Deploys). Skip, Next
and Get started; Escape is Skip. The last card names how this computer approves:
`onboarding.control_lead_desktop` (from tafs#1710, in all 40 shipped languages). How tafs works lists the three cards, then, as the
iPad's, "tafs can work in your Chrome" (`help.chrome_*`) once planque lists Chromes for this
person, and "Sign in with a code sent by email" (`help.code_*`) once KIFF says it's available,
each read when the page opens (`chrome::offered`, `code_sign_in::available`; a failed read shows
neither), then "Approve with a security key on this computer" (`help.security_key_title`, `_lead`, `_use`, from
tafs#1848): approving here needs a FIDO2 key with its own PIN, added when this computer is
paired, and without one this computer only views. Then the four legal pages, KIFF's and tafs's,
each titled as its page is. The page scrolls when it's taller than the dialog. `--page how-it-works` with `--chromes` and
`--account-reads` draws both (CI's `how-it-works-help`).

## What a sign-in says about this computer

Both ways name it the same (`signin::start_body`, `pairing::Payload`):
- this computer's device key, standard base64 of SPKI DER, P-256;
- `"approval": "passkey"` in place of an approval key, which Linux doesn't hold, and
  `"key_store": "software"`, since the key isn't in hardware (see [keys](keys.md));
- "tafs on Reception", in the person's language (`pair.device_name_of`), by the computer's own name: the one its person gave it
  (`PRETTY_HOSTNAME` in `/etc/machine-info`), else the system's; a computer that's signed in keeps the name it signed in with;
- `platform: linux`, `kind: other`.

The token is handed over once and never printed. Once signed in, the window opens the sidebar,
with the view-only notice when KIFF's `approval_mode` says `view` (or says nothing this app knows).

## The kept session

Signed in, the session is kept in the person's keyring (the Secret Service: GNOME Keyring, KWallet,
KeePassXC), as the iPad keeps it in the Keychain, and read back before the window moves on. A
keyring that refuses signs the new session out at KIFF (`POST /v1/auth/device/logout`) and says
so, so no device is left at KIFF that this computer forgot.

- **What:** the token, tenant, subject, `approval_mode`, its expiry (90 days unless KIFF says),
  and the device key it's bound to. Never printed.
- **Read:** only for KIFF's exact API host, only until it expires; an unreadable one reads as none.
- **Where its token may go** (`session::may_send_to`): https only, on exactly `api.kiff.dev` or
  `cloud.tafs.kiff.dev`, on the default port, with no user in the link. Redirects aren't followed.
- **`approval_mode`:** `key` and `passkey` as KIFF says them; anything else (none, `device_key`, an
  unknown word) is view.
- **A session this one replaces** signs itself out at KIFF first, best effort, so its device
  doesn't stay there out of reach.
- **A session handed over after the sign-in closed** is never kept: it's signed out at KIFF.
- **KIFF ending the session** (a 401 on the account, Home or the held calls: the computer removed
  in Devices, the account gone): the keyring forgets it, and the welcome opens, saying
  "Signed out of KIFF. Sign in again."
- **This computer's device key** is kept on its own, apart from the session (`store::device_key`,
  `DeviceKey::to_kept`), as the phones and the Mac keep theirs. A sign-in here signs in with it,
  made the first time, so KIFF finds the same device again: it looks a key up among the person's
  live devices only, so after an expired session it's the same device, and after the device was
  removed it's a new one. Signing out and KIFF ending the session forget the session and never
  this key. A pairing's key goes with its session (`KeptSession::device_key_to_keep`): KIFF
  won't pair a key its live device holds again, and the next pairing makes its own. A session an
  older build kept gives its sign-in's key over as the device key when it's forgotten.

## Tests

`cargo test -p tafs-core` (`signin`, `session`, `keys`, and `tests/at_the_pin.rs` for every
line in the 8 languages): the start's body, the link check, the language, the poll's waits and
slow-down, expiry and refusals, the modes, a relaunch, the exact hosts. Nothing here reaches KIFF.

## Not yet

- **A passkey** that approves for this computer (contract §2.6): its own change, with KIFF's
  Linux origin.
