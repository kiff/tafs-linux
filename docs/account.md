# Account

The iPad's Account (`SettingsView` in `SignInView.swift`), beside the sidebar, opened from
Account at its foot. What it says is `tafs-core/src/account.rs`, tested there; the page is
`crates/tafs-app/src/account.rs`.

## The screen

"Account" at 34 bold, then the iPad's grouped list: each section's header (17 semibold, dim), and
its rows on the panel colour with corners of 26, 17 in the ink, a line between them. In the iPad's
order:

- **Your account:** Mode (Signed in with KIFF, Sample data, Signed out); for a KIFF account,
  KIFF account with its name, and Signed in as with the email, said once (`AccountLines`): none
  when the account is named after it, as a Solo account is.
- **People & apps** (KIFF): People & groups, Devices, Connect apps.
- **Plan** (KIFF, `PlanRow`): once tafs cloud's balance is read with its `plan_line`, that line
  (16 semibold, in `plan_tone`'s colour: amber for a warning, red while waiting) with Plan & usage
  under it (13, amber); else Plan & usage alone. Either opens Plan & usage. It's the balance read
  with Home, for the sidebar's plan line. Under it, **Buying** opens Account › Buying (below).
- **Coach** (KIFF, for someone who may use Coach, once read): Show suggestions, a switch, with
  tafs cloud's words for what it does now under it (13, soft), read when Account opens
  (`GET /v1/me/suggestions`). It works for someone who manages Cards (`cards.manage`, none listed
  counting as allowed), else it's dimmed. A change is `PUT /v1/me/suggestions` with `show`,
  unsigned, as the session; the switch stays dimmed while it's on its way, and a refusal says
  "It didn't change. {why}" in red, in tafs cloud's words. A setting that can't be read draws no
  section. The recipes aren't read again at once, as the iPad's `loadRecipes` does: Home's are
  read with the next refresh.
- **Alerts:** opens Account › Alerts (below).
- **Theme:** Light, Dark or System, as the system's segmented control (a capsule track in the
  system grey, the chosen segment on it; in dark, #636366). The choice is kept across launches in
  the user's config folder (`tafs/theme`), as the iPad's `tafs.theme`, and the window follows it at
  once.
- **Language:** the app's language by its own name ("English", "Français"), and Change language.
- **The AI-data consent** (KIFF, once read, `GET /v1/me/ai-consent`; see below).
- **Time zone** (KIFF): the account's, from KIFF, else UTC.
- **Export my chats** (KIFF, `ExportChatsSection`), with what it exports under it: the same row
  as the KIFF account's (below).
- **Legal:** How tafs works (the three cards again, its one entry), then Terms and Privacy
  policy, tafs's own pages, saying "(in English)" outside English.
- **About:** Version, and "They taf. You kiff."
- **Account actions:** in the sample, Sign in with KIFF and Clear the sample; signed in, Sign out,
  and under it why signing out didn't work.

Until the list's end is in sight, a chevron at its foot, over a fade to the background, says
there's more below, as the iPad's does. It takes no taps.

## Buying

Account › Buying (`crates/tafs-app/src/buying.rs`, its rules `tafs-core/src/buying.rs`) is the
account's buying profile, as tafs cloud keeps it (`GET` and `PUT /v1/me/buying`, kiff/tafs
`docs/buying.md`). It's what a buying taf's Card is drafted from, and it gives no taf anything on
its own:

- **Who orders are for:** the buyer's name, the email shops write to, and a phone.
- **Deliver to:** 1 to 5 addresses, each removable, with Add an address.
- **Invoices:** the name, the address (or the same as the first delivery address) and a tax
  ID, with the help line for a company or for a person.
  - The tax ID is checked as kiff/tafs's `contracts/tax-ids.json` says (`tafs_core::tax_ids`): by
    the invoice country's shape, read as ASCII where a phone typed it otherwise (full-width
    forms, the ideographic space, Arabic-Indic digits), with the table's separators left out, and
    kept as typed. A company in a country the table says has no business tax ID (`name: null`,
    such as the Cayman Islands) isn't asked for one; a country the table doesn't list still asks.
- **Where the shop's documents go:** Files, a drive (a connected app and a folder), an accounting
  app, or another taf.
  - The taf and the connected app are chosen from tafs cloud's list (`GET /v1/me/buying/places`,
    kiff/tafs `contracts/buying-places.json`), by id and by grant, never typed.
  - Whether the account is a company comes from that list too.
  - An empty list says so under its choice (`buying.documents_no_taf`,
    `buying.documents_no_connection`). A list tafs cloud couldn't read says
    `buying.unavailable`, never "none".
  - With the connections unread, a kept drive or accounting place keeps its grant, for its own kind
    (`Places::grant_to_send`), so a change elsewhere in the form still saves. A list that was
    read is the whole choice.
  - A name is drawn without the code points that don't show (`HIDDEN`).

**Who.** Only whoever manages billing (`billing.manage`, once KIFF's account is read) gets the form. Anyone else, and a 403
from tafs cloud, reads why (`buying.error.forbidden`).

**Saving.** Save checks the whole profile first, as tafs cloud does: every case of kiff/tafs
`vectors/buying-profile.json`, its hidden code points included, is walked by the tests. A
refusal shows in the app's words, at its section (`buying.error.<code>`). The `PUT` carries the
version the form was read at. A change drafted on an older version is refused (409 `stale`): the
form is read again as it now stands, and says so (`buying.error.stale`). It never sends the
older draft over the newer one.

## KIFF's account

Signed in, the app reads `GET /v1/me` at KIFF as the session (`me`), with Home and the held calls:

- **Its name** (`name`): its display name, else its slug. It shows under Account at the sidebar's
  foot (`accountLabel`), and a screen reader hears "Account, Acme".
- **`approval_mode`:** what KIFF checks (contract §1.2). The view-only notice follows KIFF's word
  once it's read; until then, the one the session was handed.
- **Its capabilities:** `holds.answer` decides whether held calls say someone else answers them
  (none said: allowed, as the iPad's `allows`); Coach shows for `members.manage` until Coach's own
  access is read (`mayUseCoach`, which is off with nothing read).

## The AI-data consent

Every word is tafs cloud's (`AIConsent.words`), read as strictly as the iPad's decoder; one
without its title, its lines, Allow or Not now is no screen, and draws no row
(`crates/tafs-app/src/ai_consent.rs`, `tafs-core/src/ai_consent.rs`, tested against the pinned
`ai-consent.json`).

- **Account's row** (`AIConsentRow`): once given, tafs cloud's words for it ("AI use: allowed")
  and Withdraw in red, when it sends Withdraw's words; not given, its title in the amber, which
  opens the screen. Why an answer didn't go, in red, under it.
- **The screen** (`AIConsentView`), over the window: tafs cloud's sparkles mark, its title (24
  bold), its lines (16), why Allow didn't go, Allow and Not now.
  - **Allow** is `POST /v1/me/ai-consent` with the version of the words on the screen. tafs cloud
    refuses an older screen's yes (409) with the new words, which show in its place with why.
  - **Not now** (or closing it) puts it off for this session: it isn't put up again by a read,
    only from Account.
- **After sign-in** (`loadAIConsent`), the consent is read with the account; not given, the
  screen comes up over the window, unless Not now was answered this session. A new account's
  consent is its own, and an account that goes (signed out here or by KIFF) closes the screen if
  it's open, so its Allow is never answered for the account that left.
- **A yes at an earlier version is asked again once:** tafs cloud serves it given, with an
  `upgrade` (what's new and the current version's lines). After sign-in the screen shows what's
  new over the current lines, and Allow sends the current version (`AIConsent::upgrade_screen`).
  Not now, or closing it, keeps the yes as it was and is said to tafs cloud
  (`POST /v1/me/ai-consent/upgrade-seen {version}`), which stops serving that version's upgrade for
  the person on every device. A newer version's is shown.
- **Withdraw** is `DELETE /v1/me/ai-consent`. Each is unsigned, at tafs cloud as the session.

A turn tafs cloud refuses for want of the consent (`ai_consent_required`) puts the screen up on
the iPad; Linux sends no model turns yet (no chat or Coach), so nothing here asks for it.

The screenshots read `--account-reads` (`{"suggestions": …, "consent": …}`, each as tafs cloud
answers it; nothing is sent): `account-kiff` with `--me crates/tafs-app/fixtures/me-manager.json`
(an account that may use Coach and manages Cards) and `account-reads.json` (consent given), and
`consent` (`--page consent`, the screen as after sign-in, `account-reads-not-given.json`).
`account-kiff` also reads `--balance crates/tafs-app/fixtures/balance-home-line.json`, for the
Plan row's line.

## Signing out

Sign out asks first (`SignOutWay.signOut`): "Sign out of KIFF?", "This computer stops working for
your account until you sign in again. Your tafs keep working.", Sign out in red, and Cancel.
Then (`AppModel.signOut`):

- `POST /v1/auth/device/logout` with the session alone. A 401 means KIFF had already ended it.
- Signed out at KIFF, the keyring forgets the session, and the welcome opens. This computer's
  device key stays, so signing in again is the same device to KIFF ([sign-in](sign-in.md)). A
  keyring that refuses to forget is tried again; if it still refuses, the token it keeps is one
  KIFF has ended, so the next launch's reads get a 401 and forget it.
- When KIFF can't be reached, nothing is forgotten: Account opens again with "Not signed out at
  KIFF yet: … Try again, or sign this computer out from another device's Devices."

**Clear the sample** forgets the sample and opens the welcome; **Sign in with KIFF** from the
sample opens the sign-in over it.

## Against the iPad's, line by line

Each section and row of `SettingsView` is here, in its order, with `AccountLines` and `PlanRow`.
What differs:
- **The theme's segments** have their words alone: `ThemePicker`'s labels carry SF Symbols,
  which this computer doesn't have.
- **Where approvals are signed** is said under Your account, beside the sign-in it's about: "Every
  action a taf takes goes through KIFF, … Your approvals are signed on your phone."
  (`sign_in.every_action_taf_takes_goes_view`), since this computer signs nothing; the iPad's
  line says they're signed on this device. No section is only an explanation, and How tafs works
  is one entry, under Legal (kiff/tafs `docs/parity.md`, "One layout on every app").
- **Under Account in the sidebar** is the account's name (`accountLabel`), as the iPad's; its
  email is on Account itself, in Signed in as.

## Sign-in

Account › Sign-in (`CodeSignInRow`, tafs#1711; `crates/tafs-app/src/code_sign_in.rs`, `tafs-core/src/code_sign_in.rs`),
signed in with KIFF, between the AI-data consent and the time zone: "Sign in with a code sent by email", On or Off, and
what it means. Read from KIFF when Account opens (`GET /v1/me/sign-in`, `{email_code, available}`), as the session;
drawn once read, the section left out when it can't be. **Turn off** goes from here (`PUT /v1/me/sign-in
{"email_code": false}`, unsigned). **Turn on** needs a recent sign-in, which this computer's session never passes, so it
opens KIFF's own page (`https://app.kiff.dev/dashboard/sign-in`) in the browser, says so under the button, and the
setting is read again when this window is in front again. Where KIFF can't send codes, it says so. KIFF emails the
person about either change. `--page account-sign-in` scrolls Account to it for the screenshot.

## Time zone

Account › Time zone (`TimeZonePicker`, `crates/tafs-app/src/zones.rs`, `tafs-core/src/zones.rs`),
from Account's row or the KIFF account's: "Use this computer's: {identifier}", then tafs cloud's
zones (`GET /v1/time-zones?q=…`, every character of what was typed escaped but a letter or a
digit) for what the person types in "Find a time zone", read again a moment after the last key,
only the newest search's answer kept; the account's zone checked. Why the zones couldn't be read,
in red, under the first row. Read as strictly as the iPad's decoder: a zone without its `id` or
`title` fails the read.

**Choosing a zone** and **using this computer's** are the owner's act, which the iPad signs
(`setAccountTimeZone`: `tafs.time-zone.v1` behind Face ID, then `PUT /v1/me/time-zone` as a
signed setup call). The rows are buttons, as the iPad's are, and so is Use this computer's.
Their tap is the tap that would sign. With this computer's security key, the tap asks the key's touch and PIN, which approves KIFF's own request ([approval](approval.md#approving-with-a-passkey)). Without one, under the first row, where the iPad says why the
zone didn't change, it says "This device can't approve. Approve on another device signed in to your
account." Nothing is sent (`docs/approval.md` › A view-only computer). `--page time-zone-use`
taps Use this computer's (CI's `time-zone-use`).

## KIFF account

Account › KIFF account (`AccountView`, `crates/tafs-app/src/kiff_account.rs`): the round back
button, then the account's name, its id when it isn't its name, and who is signed in (as
`AccountLines`); its time zone (`time_zone` from `GET /v1/me`, UTC when KIFF sends none) with,
when this computer is in another zone, "Use this computer's: {identifier}" (this computer's zone
by `TZ`, else `/etc/localtime`), and "Holds' deadlines, Activity, the Record and what your tafs
write use this time zone."; Export my chats with what it exports, or Download my data in its
place; and Delete account with what it
deletes, for whoever may (`account.delete`). The time zone row opens its picker. Using
this computer's zone is signed: with the security key it's approved with the key's touch and
PIN; without one, its tap says this computer can't approve, under it, and sends nothing.

Export my chats (`ExportChatsView.swift`, kiff/tafs#424) reads `GET /v1/me/chats/export` as the
session, signed in with KIFF from a kept session. While it reads, "Preparing your chats…" shows
with a spinner.
- **The two files** are split as `splitExport` does: `tafs-chats.json` is the answer without
  `readable`, its keys sorted and pretty-printed, and `tafs-chats.txt` is `readable`. They're
  saved in a folder the person picks. The iPad hands them to its share sheet instead, and
  closing the dialog saves nothing, as closing the sheet does.
- **Saving again:** "Ready: tafs-chats.json, tafs-chats.txt. Share again" then saves them again.
  These are the iPad's words.
- **When it fails,** why shows in red and the row says Try again, as Android's `ErrorWords.of`
  and the Mac's `ChatsExport.why` say it (`export_chats::files_or_why`):
  - a refusal that carries tafs cloud's `words` (too many chats with one taf to export at once,
    503 `export_too_many_chats`, say): those words, in the person's language, as the iPad's
    `TafsCloud.refusal` (`export_chats::refused_words`);
  - a refusal with no words: "Your chats weren't exported." and what its status means
    (`signin::plain_words`): a 5xx "It isn't working on our side right now. Try again later.",
    a 401 "You're signed out. Sign in again.", a 403 not allowed, a 429 busy, else ours. Its
    English `error` is never shown;
  - an answer that came but isn't what tafs cloud sends (a 2xx that isn't an object, or one
    over 32 MB): ours, "This app and the server didn't understand each other. We're on it.";
  - only a read that didn't reach tafs cloud, or stopped on the way: "Your chats weren't
    exported. Check your connection and try again.";
  - files that couldn't be saved: "…this computer couldn't save the files."
- **The answer can be up to 32 MB**, as for receipts.
- **The files are the person's alone:** they're written with mode 0600, whatever the umask, so
  other accounts on a shared computer can't read them. Their names are fixed, so an export
  saved in the same folder replaces the last one there.
- **A screenshot's account sends nothing**, so its row stays dimmed.

### Download my data

Download my data (`design/download-my-data-mockup`, `crates/tafs-core/src/data_export.rs`,
`crates/tafs-app/src/data_export.rs`) takes Export my chats' place, here and in Account, once
tafs cloud offers it. Account reads `GET /v1/me/data-export` as the session when it opens. A 404
(`data_export_off`, or a tafs cloud from before it) keeps Export my chats, and so does a first
read that didn't go (offline, a 500): until tafs cloud says where the download stands, Export my
chats stays, and Delete account keeps its `export_first` line.
- **The row** says "Download my data", or "Try again" once one has failed. Tapping it sends
  `POST /v1/me/data-export`. One download at a time: while one is preparing, the row is dimmed
  and shows that one.
- **planque's part** is signed by this computer at the tap, for tafs cloud to read: the body is
  `{"planque_signatures":{"mine":…}}`, which is this device's signature over
  `GET /v1/accounts/{tenant}/export/mine` (`planque::Safe::ExportMine`). `account` is added, over
  `GET /v1/accounts/{tenant}/export`, only when KIFF gives the person `account.export`.
  - A session with no key or no tenant signs nothing. The body is then `{}`, and tafs cloud
    leaves planque's part out. A view-only session, and one that KIFF doesn't name this computer
    for, sign none of planque's, and only an admin's `kiff_signature` goes.
  - This computer never reads either route itself: `kiff::planque_safe` refuses both.
  - The tap checks its session before anything is signed and again before the POST, so a
    sign-out in between sends neither the last account's token nor its proofs. Each read checks
    it before its GET.
- **KIFF's account part,** for the same admin only: the body also carries `kiff_signature`
  (`data_export::kiff_signature`), as Android's from 192. It's the same device key over KIFF's
  `GET /v1/me/export` with no body (`kiff.request.v1`, `t=…,v1=…`), and names no device, so it
  goes even when KIFF doesn't name this computer yet. tafs cloud passes it to KIFF as it came.
  - Like planque's read proofs, it takes no security key touch: exporting approves nothing.
    `device_signed`'s touch is for KIFF acts (Raise the limit, Decline), and this is a read.
  - It's signed after the device read, so its time is fresh when it goes, as Android's.
  - A view-only session signs it too: it approves nothing, and KIFF refuses a view-only
    desktop's export unsigned and serves it signed.
  - A member or a session with no key sends none, and README.txt says the account's part is
    exported on kiff.dev. This computer never calls KIFF's export itself.
- **Preparing** shows "Preparing your data…" with a spinner, and "You can leave this screen.
  It'll be here when it's ready." under the section. It's read again every 5 s while the row is
  on screen. A read tafs cloud refuses (a 401, or a 403: the session signed out on another
  device, or expired) says why under the row ("Signed out of KIFF. Sign in again.") and stops the
  reads, since the same session would only be refused again; the row stays Preparing until the
  screen is opened again. A read that only fails (no connection, a 5xx, an answer that can't be
  read) says nothing under the row and is read again in 5 s, as the phones' and the Mac's rows
  do: one missed read is noise, and words under "Preparing…" would read as the download failing
  (`data_export.rs` › `refused`, `polled`, `keeps_reading`).
- **Ready** shows "✓ Ready · {size}" and Save, then "The download is kept for 24 hours. A new
  one replaces it." The size is in decimal units (1 MB is 1,000,000 bytes), as GNOME's Files
  writes a file's, with the app language's own short units and number format, as the files list
  writes a file's size ("48.3 MB" in English, "5,5 Mo" in French). A ready answer with no plain https link (a host, and no user or
  password) is read as failed.
- **Save** first asks where, in a save dialog named `tafs-data-{day it was asked, on this computer's clock}.zip`. It then
  reads a fresh link, because the link lasts a minute, and streams the .zip into the file as it
  comes, never holding it whole.
  - It's under way from the tap, as on the phones and the Mac: Save shows its spinner while the
    dialog is up, the link is read and the file comes, so a second tap opens no second dialog
    and no second download. Every way out (the dialog cancelled, a read that isn't a link, the
    download done or failed) offers Save again (`data_export.rs` › `SaveDone`).
  - It's written beside the picked file, as `<name>.part` with mode 0600, and moved onto the
    picked file only once the download is whole and its session is still the one that started
    it. So a file the person agreed to replace stays as it was until the new one is complete.
  - The link is read bare: no session or other header, and no redirect followed.
  - A save that doesn't finish removes its `.part`, and so does one whose session ends (sign-out
    stops it between parts). The picked file is left as it was.
  - A save that had its link and didn't finish says why, in the shared lines the phones and the
    Mac say (`save_failed`): a download that stopped (a link run out, no network, a sign-out) is
    "Your data didn't download. Check your connection and try again." (`export.download_stopped`),
    and a file this computer couldn't write (a full disk, a folder it may not write) is "Your data
    wasn't saved: this computer couldn't save the file…" (`export.download_not_saved`).
    `kiff::download_to` keeps the two apart. Never `error.ours`: the server answered.
  - If that fresh read finds the download no longer kept (its 24 hours are over, or a new one
    replaced it), the row shows Download my data again with the shared line "This download is no
    longer kept. Start a new one from Download my data." (`export.download_gone`), as the phones
    and the Mac say. A preparing or failed one is left to its row, and a read that fails says why
    (`save_refused`).
- **Failed** shows "Your data couldn't be prepared." in red, and the row says Try again. Why a
  tap or a save didn't go, or why a read was refused, shows under the section in red.
- **Under it:** "Your chats and notes, your approvals and devices, and what your role lets you
  see of the account's tafs, Cards and connections, in one download."
- **A screenshot's** `--data-export <answer.json>` shows that state and sends nothing. CI's
  `account-data-none|preparing|ready|failed` show the four states, and `delete-account-data`
  shows the sheet with a download offered.

Delete account opens its sheet (`DeleteAccountView`), with Cancel at the top:
- the warning ("This deletes your KIFF account. It can't be undone.", 15 semibold);
- with Download my data offered, "Your data can't be downloaded once the account is deleted…"
  (`settings.delete_account.download_first`); else "Your chats and notes can't be exported once
  the account is deleted." (`settings.delete_account.export_first`), as the phones';
- What goes, each line with its symbol: tafs, runs, chats and notes; app sign-ins; Cards and
  keys; KIFF records, after 30 days.

Deleting is confirmed by the device, which this computer can't do. So where Delete account would
be, the sheet says "This device can't approve. Approve on another device signed in to your
account." (`ApprovalGate`, `docs/approval.md`). The iPad's footer ("You confirm with Face ID…")
goes with the button, so it's left out. `--page delete-account` opens the sheet, CI's
`delete-account`.

## People & groups

Account › People & groups (`PeopleGroupsView`, `crates/tafs-app/src/people.rs`,
`tafs-core/src/people.rs`): the round back button to Account, "+ Group" for whoever manages
people (`members.manage`), then KIFF's error when it couldn't be read ("People and groups
couldn't be read. …"), the account's line ("Acme · 3 people", the count alone for a Solo
account), and each group (`GET /v1/groups`), KIFF's default one first ("Everyone", in the
person's language) then by name: its name (15 semibold) and the tafs it uses ("Uses Invoices and
Refunds", sorted; "Uses no taf yet"), its actions (rename, delete) for whoever manages people,
its people (`GET /v1/tenant/members`, the active ones), managers first, then by email, each with
the first letter on a raised circle, their email (else KIFF's id), and Manager (amber) or Member;
then "Add someone to Finance" for whoever manages the group, never for Everyone. "No groups yet."
when there are none. It reads again while it's open and the window is seen: 20 seconds later, then
further apart while nothing changes (40, 60, then 120 seconds, each a random ±20%), and at once
when the window is seen again (`tafs-core/src/follow.rs`).

Read as strictly as the iPad's decoders: a group without its `members` or `agents`, or a person
without `subject`, `role` or `status`, fails the read. The sample has no account: no groups.
`--people <file>` with `--home` draws it from synthetic answers
(`crates/tafs-app/fixtures/people-kiff.json`), CI's `people`.

**Every change is signed on the iPad** (`changePeople`, behind Face ID, each a call KIFF takes
only signed). This computer only views, so it draws each one as the iPad does, up to the
signature, and sends nothing (`tafs-core/src/signed.rs`, `docs/approval.md` › A view-only
computer):
- **+ Group** opens `GroupNameSheet` with Cancel, "New group", and Create, which works once a
  name is typed (trimmed), and stays off while the name as typed holds a character from the shared
  `hidden` list (one that draws nothing or can't be seen), as KIFF refuses them in its shown name.
  Under the field: "Add its people next, then share a taf with it from the taf's page."
- **A group's actions** (the ⋯ button, for whoever manages people, never on Everyone):
  - **Rename** opens the same sheet, "Rename Finance", with its name in the field, Save, and "Only
    the name changes: its people and tafs stay.";
  - **Delete** asks "Delete Finance?", with what it does and Delete Finance in red.
- **A person's menu** (the iPad's context menu and swipe: a right click or a long press here):
  - Make the manager, or Make a member, for whoever manages people;
  - Remove from Finance, in red, where the iPad's `mayRemove` lets them.
- **Add someone to Finance** opens `AddToGroupSheet`, "Add to Finance": As the group's manager,
  with what a manager does (for whoever manages people), then THE ACCOUNT'S PEOPLE not in it yet,
  each with their badge; "Everyone on the account is here. …" when no one is left.

Create, Save, Delete, each menu item and each person in the add sheet is the tap that would
sign. With this computer's security key, the tap asks the key's touch and PIN, which approves KIFF's own request ([approval](approval.md#approving-with-a-passkey)). Without one, it says "This device can't approve. Approve on another device signed in to your account."
In a sheet, the words go under its content and the sheet stays open. On the screen, they go
where the iPad says why a change didn't go, above the groups.

`--page people-rename` opens the rename sheet over Finance with Save tapped (CI's
`people-rename`), and `--page people-add` opens the add sheet (`people-add`).

## Devices

Account › Devices (`DevicesView`, `crates/tafs-app/src/devices.rs`, `tafs-core/src/devices.rs`):
the round back button to Account, then the devices signed in as this person
(`GET /v1/me/devices` at KIFF), each with its name (KIFF's `display_name`, else `name`, else "A
device"; 15 semibold) and when it was last used (13, dim): "Last used 3 hours ago", in iOS's
relative words for each language (`RelativeDateTimeFormatter`: the largest unit that fits; now
is "in 0 seconds"), or "Not used yet". This computer says "This device"; the others have Sign
out, in red. Under them: "Signing a device out ends its sign-in on this account at once. To
sign out this computer, use Sign out of KIFF." When KIFF can't be read, why, in red, above.

Read as strictly as the iPad's decoder: a device without its `id`, or with a date it can't read,
fails the read. The sample shows the reference set's three (this computer, used now; an iPhone 3
hours ago; a Mac a day ago) in a screenshot, and none otherwise, as the iPad's sample.
`--page devices` opens it, as `devices.png`.

**Signing another device out** is an approval the iPad signs with its approval key
(`removeDevice`). Sign out asks first, as the iPad's confirmation does: "Sign tafs on iPhone
out?" ("Sign this device out?" for one with no name), Sign out in red, and Cancel. Its Sign out
is the tap that would sign. With this computer's security key, the tap asks the key's touch and PIN, which approves KIFF's own request ([approval](approval.md#approving-with-a-passkey)). Without one, above the list, where the iPad says why a device wasn't
signed out, it says "This device can't approve. Approve on another device signed in to your account." Nothing
is sent (`docs/approval.md` › A view-only computer). The sample signs nothing, so there it says
"This isn't in the sample. Sign in with KIFF to do it." (`sample.not_in_sample`), and sends nothing. `--page devices-sign-out` opens the question over the sample's iPhone (CI's
`devices-sign-out`).

**Passkeys**, signed in with KIFF (`DevicesView`'s passkeys section): the account's passkeys, read
as the session with Devices (`GET /v1/me/passkeys`, `tafs-core/devices.rs` › `Passkey`), each by
its name ("A device" with none), and a computer's own with "Goes with its computer" under it. Why
they couldn't be read shows under PASSKEYS, apart from the devices'. Adding one is an iPhone's.

**Removing a passkey** (`removePasskey`), with this computer's security key. Remove shows only
where the iPad's `canAddPasskey` would: on one of the person's own passkeys (an `id`, no
`device_id`), for an owner or admin (`/v1/me`'s `member_role`), on a session that approves with
this computer's registered key (`key_approval::can_approve`). A computer's own passkey, this one's
included, never gets it, so the key that signs can't remove itself. Elsewhere there's no Remove
and nothing is sent.
- **The question:** "Remove Rae's iPhone?" ("Remove A device?" for one with no name), Remove in red,
  and Cancel. When it's the account's last passkey (`removesLastPasskey`, told apart by id, never by
  name), it says "This is your only passkey that can approve. Without it, you need another device
  that can approve." KIFF keeps no last-key guard of its own.
- **The approval:** Remove asks the key, its sheet saying "Remove the passkey Rae's iPhone from
  your account". It sends exactly `DELETE /v1/me/passkeys/{id}`, with the id escaped as a path part,
  no body at all (as the iPad's `preparePasskeyRemoval`), and one `KIFF-Passkey-Assertion`. KIFF
  takes a passkey's assertion for it from a computer's session, and only the person's own.
- **After:** the passkey leaves the list, and the list is read again. A read that started before
  the removal is dropped (`passkeysRead`), so it can't bring the passkey back.
- **When it doesn't go:** a closed sheet says nothing. Anything else says "Remove the passkey …
  from your account didn't go through." with why in the app's words, under PASSKEYS.
- **Where:** `tafs-core/devices.rs` (`remove_question`, `removes_last`, `may_remove`) and
  `signed::Act::RemovePasskey`.

Not on Linux: **Add a device**, since a phone pairs a computer (`PairComputerView`), never the
computer itself.
## Language

**Change language** opens **Account › Language** (`LanguagePicker`, `language_picker.rs`):
"This computer's language" first, then the app's 43 languages in tafs's order, each named in
itself ("Français", "Polski"), the one in use checked (`tafs-core/account.rs` ›
`language_rows`). The one in use does nothing. Any other applies at once: it's kept in the
config folder (`~/.config/tafs/language`), and the window is drawn again in it, on Account,
with no relaunch. Every read is made again, asking tafs cloud and KIFF in the new language
first. This computer's language removes the pick, and tafs speaks the desktop's again
(`LANGUAGE`, `LANG`). `--lang` still wins, and a screenshot never reads the pick.

## Alerts

Account › Alerts (`NotificationSettingsView`, `crates/tafs-app/src/alerts.rs`,
`tafs-core/src/alerts.rs`), with the round back to Account.
- **What an alert looks like** (`LockScreenAlert`): "Chargebacks needs you" with sound and
  "Refunds answered maria@…" silent, each with the mascot, on the raised colour.
- **Signed in with KIFF:**
  - **Alerts on this computer** turns the held calls' alerts on or off (`main.rs` ›
    `watch_holds`). Off, nothing new is announced; what's already shown stays.
  - **Sound** ("For a hold or a halt only") is off and greyed while alerts are off, and its
    choice is kept for when they're back.
  - Both are kept across launches in the user's config folder (`tafs/alerts`,
    `tafs/alert-sound`), on unless turned off. A notification here has no sound of its own, so
    with Sound on, a read that announces a call plays the desktop's alert sound once.
  - **Under them:** for a role that can't answer held calls, "Alerts go to the people who may
    answer held calls. Your role on this account can't."; else "Get an alert when a taf needs
    you". The iPad's "…this device tells you, even with tafs closed" is a phone's push. This
    computer reads only while tafs runs, so it isn't said here.
- **Not on Linux:** What alerts you and the tafs that alert (a phone's push choices, read with
  its push token, which a computer hasn't; the iPad draws none of it without one), and Haptics.
- **The sample** shows the two examples alone, as the iPad's.
- **Offered on Needs you:** while the switch is off, Needs you offers alerts, and its Turn on
  alerts turns this switch on ([Needs you](needs-you.md#alerts-offered)).
