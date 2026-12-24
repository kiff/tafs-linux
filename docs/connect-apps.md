# Connect apps

The iPad's Connect apps (`ConnectAppsView`), beside the sidebar: what tafs cloud offers to connect,
the person's own first, in tafs cloud's order and words. The lines are
`tafs-core/src/connect.rs`, tested there; the screen is `crates/tafs-app/src/connect.rs`.

## The screen

- **The title** and, beside it, the search: as the person types, a moment after the last key, the
  first page is read again for what was typed (`GET /v1/connect/apps?q=…`). Only the newest
  search's answer is kept, and a new search drops the last one's pages at once.
- **Browsers**, first, as the Mac's (`connect.v2.browsers`, with its line "Where your tafs browse."),
  drawn whenever tafs cloud sends a way or a saved sign-in.
- **The two ways a taf can use websites** (`ways`, the iPad's `BrowserWayRow`), in Browsers: the cloud
  browser and the owner's Chrome, each with tafs cloud's title, its state on this account as a pill
  when sent, its line and its facts (`browser_ways::ways`, `connect.rs` › `way_row`). Each is read
  on its own: a way this app doesn't know, or one without its title and line, is left out, never
  the page.
  - **The cloud browser not offered** on this account (`available: false`): tafs cloud's
    `words.reason` under its facts, where Connect would be.
  - **No Chrome paired** (`paired: false`): the Chrome way offers **Pair a Chrome**, which opens
    Account › Chrome. It shows only once planque lists the account's Chromes, as Account's row
    does. When tafs cloud leaves `paired` out (it couldn't read the pairing, or is a tafs cloud
    before it), nothing is offered on a guess. The sample offers none.
- **The saved sign-ins** (`saved_sign_ins`, the iPad's `SavedSignInRow`), under their browser: each site signed in
  to on a cloud browser connection, set in under the cloud browser's way, each once (`browser_ways::sign_ins_after`;
  with no cloud way sent, after the ways, never dropped), with its initials, its health line and who uses it (amber when it needs the
  person soon, red when it stopped), Why? behind an ⓘ when tafs cloud says why, and Sign in again when tafs
  cloud offers it, in the amber when the sign-in needs the person (`browser_ways::saved_sign_ins`,
  `connect.rs` › `saved_sign_in_row`). Sign in again opens planque's live view on the phone and the Mac. This
  computer has no web view to hold it, and the view signs the person in for a connection, so it says this
  computer can't, with "Approve on your phone instead". Account › Chrome's Pair a Chrome says where to pair it
  instead: tafs on the phone, Account › Chrome › Pair a Chrome (`chrome.pair_on_phone`, `chrome::Lines::pair_on_phone`),
  since the extension trusts only the phone's approval key. A language without those words says this computer
  can't approve, with "Approve on your phone instead", as before.
  Account › Chrome also draws **Pictures of pages** once its words are pinned (`chrome::picture_lines`: all six of
  `chrome.pictures_*`, never half a section) and a Chrome is paired (`chrome::draws_section`). On the person's own
  Chrome (`yours`), its switch (`keep_pictures`) only goes off here: `{"keep":false}` to `…/chromes/{chrome}/pictures`
  (`chrome::switch`). An off switch is greyed, with why (`chrome::greyed_reason`): an admin's off for every Chrome,
  else where it turns on again (`chrome.pictures_on_from_phone`, once shared). An admin (`account.settings`) gets
  **Turn off for every Chrome**, asked first, which sends `{"off":true}` to `…/chromes/pictures`
  (`chrome::offers_off_all`). While planque still deletes kept pictures (`deleting`), it says so. Turning pictures on
  is the phone's. Both offs are planque's safe routes (planque#915), signed by this computer's device key over their
  fixed bodies, with no window (`planque::Safe::{PicturesOff, PicturesOffAll}`, `chrome.rs`, `tafs-core/chrome.rs`).
  **Watch the run**, before it, as the Mac's (`watch_run.open`), says the same: planque starts a watch
  (`POST …/grants/{id}/watch`) only on a routine signature, and this computer signs only planque's
  safe routes, so nothing goes to planque and no frame is asked for (`this_computer_cant`).
- **Yours** (`ConnectRow.split`): the apps that are connected, signed in, or to sign in again.
  **Discover**: the rest, without an app already under Yours in another of its catalog forms
  (Stripe connected through a provider's entry leaves out `stripe@3`, by `keys`: the entry's last
  part without its version, and the vendor, folded).
- **The table** (`ConnectColumns`), with its header row in each group: App, How it connects, Whose,
  Status. The App column has its room first; How, Whose and Status are 150, 130 and 230 wide and
  give way together, in proportion, down to 96, 84 and 180, so App keeps its least of 200.
- **A narrow window** (the iPhone's rows, below the table's least: 596 with its spacing, inside
  the page's margins): no header row; each app is its name and what it is, then one line (13, dim,
  amber while it needs signing in again): tafs cloud's words for an app to set up, else tafs
  cloud's `line`, else how it connects, whose it is, where it stands and who uses it, joined by
  " · " (`second`). Its ✓ or Connect at the end, as on the table. The window crossing that width
  draws the list again in the other form.
- **Used by**: tafs cloud's `used_by`, else the tafs this computer's connections name
  (`connectionGroups(of:)`); signed in with KIFF it has none (see below), the sample's screenshot
  has the reference set's.
- **Each row** (`cells`): its logo (24) where tafs cloud serves one (`logoURL`: only
  `/v1/logos/` and a 32-character hex key, read once a launch, without the session, at most 1 MB;
  nothing while it loads or when it fails), the name (16 semibold, one line, soft for an app not
  set up yet) and what it is (13, soft, two lines); how it connects ("Sign in", "With a key", by
  `method`, else `how`); whose it is, in tafs cloud's words; where it stands: "Connected" in green
  or "Sign in again" in amber, with "Used by Refunds and Chargebacks" under it when tafs cloud
  names the tafs, or tafs cloud's words for an app to set up. At the end, a ✓ for a connected
  app; else Connect, or Sign in again, as wide as its words, or Ask Coach where tafs cloud says no
  taf needs it (`needed_by` empty); nothing for an app to set up. An app with connections opens
  them, with a chevron (`opensConnections`): a connected one always, and one this computer holds
  a connection to that isn't connected (a sign-in the person declined, `listed`), its Connect
  still beside it, so its Remove access is in reach.
- **Over Discover**, "Apps connect for a taf. Make one first…" when no taf can have the apps
  (`connectableTafs`: a tafs cloud taf this person manages, by KIFF's access read). The sample has
  none.
- **More apps** while tafs cloud has a next page (`next_cursor`): it adds the next page's apps,
  for the same search and provider, one row per app (`connect::merged`, the iPhone's
  `ConnectApps.merged`).
  - When planque lists two routes to one app (our own registered app and the managed sign-in),
    tafs cloud sends one row (`app`, `route`, `routes`), whose fields are the chosen route's, so
    Connect starts that route.
  - A later page can bring an app again, by another route. Its row takes the earlier one's place,
    unless the earlier row is the person's own and the later one isn't, so a connection already
    made keeps its row. Either way the row keeps every route both pages listed.
  - A row from a tafs cloud before it is keyed by its `entry`.
  - An app's connections are those of any of its routes, by entry or grant (`connections_of`), so
    a connection made through the route not chosen is listed, and can be ended.
- **Not listed? Ask Coach** when tafs cloud says Coach can draft an app nobody listed (`by_key`):
  it opens Coach.
- Until the first page is read, a spinner; when it can't be read, why, in red ("The apps couldn't
  be read: …").

Read as strictly as the iPad's decoder: an app without its `entry`, or with a field of the wrong
kind, fails the whole read, as on the iPad; tafs cloud's words (`name`, `subtitle`, `line`,
`whose`, `method`, `words`) are trimmed and read as none when blank. `used_by` is read as tafs
cloud's `[{taf, name}]`; anything else reads as none sent. `app`, `route` and `routes` are read
leniently, as the iPhone's: a key of another shape is none sent, and a route without its entry is
left out, never the app.

The sample shows the iPad reference set's apps (`ios/Tafs/Samples/connect-apps.json` at the pin,
synced into `shared/`) in a screenshot, as the iPad's sample does, and nothing otherwise.
`--page connect-apps` opens it, as `connect-apps.png`; with `--size 900x800`, CI's
`connect-apps-narrow` draws the narrow window's rows. `connect-browsers` draws Browsers from tafs cloud's
`connect-apps-saved-sign-ins` contract: the two ways, and its two sites under the cloud browser.

## Connecting

Connect asks whom it's for (`ConnectRow.connectFor`): never a guess. Where tafs cloud names the
tafs that need the app (`needed_by`), only those, and none means Ask Coach (it opens Coach);
without it, every taf on tafs cloud this person manages. "Which taf is this for?" lists them,
with "{app} is connected for one taf…", even when there's one; Cancel closes it. No taf at all:
Connect is off, and "Make one first" says why.

Picking a taf is where the iPad starts the connection at tafs cloud (`startConnect`), only to
approve it on its sheet behind Face ID. Connecting is done on the phone: this computer can't
approve, so once a taf is picked it shows the shared can't-approve line over the list and sends
nothing (`signed::Act::Connect`, which `sends_nothing`). Started here, the request would wait at
planque for an approval this computer can never give, and nothing on any device would end it
but Cancel the request. "Which taf?" itself is drawn as the iPad's, so the person sees which taf
the app would be for.

The approval's sheet (`ConnectApprovalSheet`) is still drawn where this computer reaches it
without starting anything: Replace the key on a connection (the sample's screenshot). It shows the
connection's words, "This request doesn't match what it shows…" when its digest isn't checked,
for a key where it goes ("The key goes from this phone…"), and in the approve button's place
`ApprovalGate`'s line; without the request, "Reading the request…".

## An app's connections

`AppConnectionsView`, over the list with Back: "Your {app} connections", then:

- The account's connections, read from planque with this computer's device key on planque's
  safe route (`GET …/grants`, as Account › Chrome and a taf's steps read it), which signs and
  grants nothing (`readsConnections`, `refreshConnections`). Each is put under the taf whose holder
  in KIFF it names (`holderIDs`, from Home). They're read when Connect apps opens and again once
  the security key approved an act on one. A read that fails leaves them as they were. Until one
  is read: "Start from Connected apps on this computer first."
- A section per taf the connections were made for, those needing attention first (a sign-in that
  waits, one its vendor signed out), then by name (`connectionGroups`). A connection planque draws
  (`rowFromPlanque`: its health and actions) is its name, "Used by …", "Reaches only: …" when
  its files were picked (below), its health (dim, amber when not ok) and a misplaced line
  (`misplaced`), and opens its detail; any other is its name,
  planque's status words or "Waiting for the sign-in at …", the misplaced line, how to fix it (a
  provider's connection says to remove and connect again; else Replace the key, which opens the
  key's sheet, or Sign in again), and Remove access, or Cancel the request / Cancel while it
  waits.
- **Who keeps a connection's sign-in or key** (2.8, custody served), as the iPad's `holderLine`:
  tafs cloud's `connections[].route.holder_words` on the app ("Composio holds it", "tafs keeps it
  encrypted"), read with this computer's signed grants, by grant (`App::holders`,
  `connect::holder`). It's drawn under the connection's name on both rows, before its health or
  status, made visible (no direction characters, controls as spaces). A connection tafs cloud
  names nobody for says nothing: this computer never works out who keeps it.
- From removed tafs (`removed_tafs`): each with its taf's name as planque keeps it, planque's
  words, and "Kept: …'s Card uses it"; Clear these connections where tafs cloud lists one with
  nobody using it (`clearable`), asking "Clear 2 connections from removed tafs?" first.
- Other connections, whose taf this computer can't name.
- The footer, "Removing access takes its tools from that taf only…", to whoever manages Cards
  where a connection here is a taf's.

`ConnectionDetailView`: the connection's name, its health, "Used by …", "Reaches only: …", and
the actions planque offers that the app knows (`known`), Remove in red asking once more in
planque's words with what stops.

**The files it reaches, when only picked ones** (`picked`: Google Sheets with only the sheets
chosen in Google's picker, planque's `PLANQUE_PICKED_FILES`): planque's `picked[]` (`id`,
`title`), through `connect.picked.reaches` ("Reaches only: Orders 2026, Stock"), the titles joined
by ", ". A title is drawn with its direction marks taken out and each control character a space,
then trimmed. A file without an id, or with an id that isn't text, is left out, and one with no
title left, or a title that isn't text, is shown by its id, as the iPhone and Android. A list of another shape
is none, never the connection. It's read only: choosing other files is a signed `picking`/`picked`
pair the phone approves, so this computer offers no button, as the Mac (`row_picked`).

**A connection's last failure** (`lastFailure`): on its row and its detail, in red, the newest
Record line through one of its tools that wasn't done, its own taf's first ("Last failed: … · …"),
from KIFF's activity as the Record reads it; such a connection comes first in its app's list, as
one needing attention. **Its other Cards** (`alsoOnCards`): the row names the other tafs whose
Card draws on it ("Also on Invoices's Card").

**What else stops** (`alsoStops`): Remove access's question names the other tafs whose live Card
draws on the connection's tools (a rule or a tool on one of its actions, from Home), as the iPad's
`tafsUsing`.

**A grant's digest** is checked as the iPad checks it (`digestCovers`): over the request as planque
sent it (v1), or with the words and their language (`digest_v: 2`), in RFC 8785's canonical form
(`tafs-core/jcs.rs`); a grant whose digest doesn't match says so on its approval.

**KIFF's words for a connection's profile** (`ProfileWordsView`), on its approval: read from KIFF as
the session (`POST /v1/profiles/words`, the profile's canonical form), shown only once both digests
check, each line verbatim and what KIFF can't check in amber; "Reading KIFF's words…" until then,
and why when they can't be read or don't check (`tafs-core/profile_words.rs`, with KIFF's five
vectors). They're asked for in the app's own language (`?lang=` and its words' folder, such as
`fr`, `pt-BR`, `zh-Hant` or `sr-Latn`) when it isn't English and KIFF knows it; English, or a
language KIFF doesn't know, is asked with no `lang`. KIFF names the language inside the words
(`words.lang`, none for English), so their digest covers it, and the app reads it from that answer
only, never from what it asked. A 400 to a request with a `lang` is asked again in English. What
an approval signs of them (`kiff_profile`: `profile_sha256`, `words_sha256`) carries `words_lang`
only when KIFF's words had a language; English words sign none. The app never translates a line.

Removing access, cancelling, clearing and signing in again are planque's, signed behind Face ID
(`signed::Act::Disconnect`, `ClearRemoved`, `SignInAgain`, `at_planque`). Each asks the iPad's
question (`DisconnectWords`: naming the one taf it ends, what stops, and that a key is deleted
from tafs or a sign-in revoked at the vendor), and the tap that would sign shows this computer
can't approve, under the list or the row, unless this computer's security key approves the ones
it may ([approval](approval.md)); the connections are then read again. The sample, which signs
nothing, does nothing on that tap.

The sample's screenshot draws the reference set's connections (the iPad's `Samples/grants.json`,
kept as `crates/tafs-app/fixtures/grants.json`): Gmail for Support replies and for Lead
follow-up, and Zendesk for Support replies. `--page connect-app` opens the app with the most connections, `connect-connection` its
first connection, `connect-remove` its Remove access question. Signed in with KIFF,
`--connect crates/tafs-app/fixtures/connect-kiff.json` (the contract's first page with Qonto
needed by Rae) with `--page connect-which-taf` draws "Which taf?", and `connect-approve` Rae
picked, with the can't-approve line; a fixture's read never sends.

## An app's sign-in, opened here by a tap

`tafs-core/src/sign_in_tap.rs`, `tafs-app/src/app_page.rs`, on Coach's approval and sign-in cards. Only where planque's grant
says `sign_in_tap`: signing in there gives nothing by itself. Nothing is signed, and nobody is sent to their phone.

1. **Pressed,** tafs cloud is asked, as for any approval: its ask must say `tap: true`, for this very connection and request.
2. **planque gives the page** (`POST …/grants/{id}/sign-in/open`, with the person's session) and the browser opens it. Only an
   `https` address with no user in it is ever opened. Its `409 signature_required` leads back to the phone's way.
3. **The browser comes back** to `tafs://planque/signed-in` with a one-use code, which is taken once, for this account and this
   connection, in the session that opened the page, within the hour (`Waiting::code`). Any other link says nothing.
4. **planque takes the code** (`…/sign-in/confirm`), and tafs cloud is told, unsigned. It reads planque's own record and answers
   Coach: no answer is built here.

What a taf may do there waits for its Card, signed as ever. A window opened anew has forgotten the page it opened: pressed again,
the page opens again.

## Not on Linux

- **Starting a connection** (`startConnect`): it exists only to be approved, which is done on the
  phone (above).
- **Approving, giving a key, and the receipt**: signed. The key's sheet in tafs cloud's words
  (`ConnectionSheet`), pasting a key, the Card signed with it, its receipt with board 5 (an app
  connected) and its Remove access come only after a signature, so not here.
