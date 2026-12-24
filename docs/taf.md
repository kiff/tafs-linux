# A taf's page

The iPad's taf page (`TafDetailView`), beside the sidebar: a taf's row in Your tafs, a line of
the Overview, or a held call opens it. What it says is `tafs-core/src/taf_page.rs`, tested there;
the page is `crates/tafs-app/src/taf.rs`.

## The page

- **The head** (`header`): the avatar (34), the name (20 bold, one line), and its state as a chip
  (`StateChip`): Working in green, Waiting in amber, Stopped and Halted in red, Ready and Paused
  in the soft colour, each on its colour at 15%. When tafs cloud flags what went wrong, the chip
  isn't shown in place of Working.
- **The tabs:** Chat, Activity, Card and Setup, as the system's segmented control. A tafs cloud
  taf's page, signed in with KIFF, opens on its chat ([chat.md](chat.md)); without it, on Activity.
- **The Card bar** (`CardBar`): a small Card in the taf's colour (the dim colour when it isn't
  live, faded when revoked or not active) with the Card's mark, the Card's figure and words ("€1,960
  left today of €2,000", else its title), and under it its name, its environment when it isn't
  production, and how many Cards ("Refunds · Test · 3 Cards"); a chevron at its end.
- **A taf that never had a Card** (Home's `card.issued: false`: KIFF lists none for it, revoked
  or ended included) has no Card bar and no Card in its stack, and is never drawn as revoked. An
  issued Card that isn't active is the revoked one. A Home without `issued` (an older tafs cloud)
  reads as issued, as before.
- **Folding** (`folded`): while the person scrolls the chat, the Card, Setup or the sample's
  Activity down, the line under the name (its Files and versions) and the Card bar fold away, and
  they come back on the way up (0.2 s; none with the desktop's animations off). Only the person's
  own scrolling folds it: a wheel's notch, or 24 pixels of a touchpad or a finger, never the chat
  following an answer. A tafs cloud taf's Activity doesn't, as on the iPad (`fold.rs`).
- **Its held calls**, under NEEDS YOU in the amber, as Needs you's cards.
- **The side column** (`sideColumn`), on Chat and Activity when the page is wider than tall and
  keeps 430 for the chat beside a 360-wide column: the held calls, CARDS (or CARD) with their stack,
  and All of the Card (or All N Cards), which opens the Card tab. Meanwhile the Card bar and the
  held calls in the activity step aside, as on the iPad in landscape.
- **Activity** (the sample's, `activity(_:)`): All, Done, Held, Refused (Done is the iPad's
  `taf.halt.part_held`), then its lines by day, newest first, each day's heading with what was
  spent, each line as the Record's without its taf. "Nothing yet." with All, else "Nothing here."

- **Card** (`card(_:)`): the taf's Cards as a wallet stack (`CardStack`), the front one whole and
  each one behind showing its top 26 (`WalletLayout`), a shade darker the deeper it is; tapping one
  brings it forward. Each face (`TafCardFace`, 300×189, corners of 18) is white on the taf's
  colour, the dim colour when it isn't live, faded when revoked or not active: its title
  (monospaced 12 semibold) and its environment as a pill when it isn't production, the main
  limit's figure (34 bold) and words, its facts (monospaced 11, one line, smaller before it's
  cut), "No actions" when it has no limits, then "Issued by" who and when it ends ("Ends" or
  "Until", "No end date"). Under the stack, every limit of the front Card (`CardLines`): its
  label (15 semibold), what happens outside it (12, dim), and its summary (monospaced 13, at the
  end, red when never allowed). Then Revoke, in red, dimmed until it's ported, in the sample and
  for a taf this person manages (`manages`, KIFF's `GET /v1/me/access`). The Card bar opens this
  tab, and isn't shown on it.
- **Who issued a Card** (`issuer(of:)`): "You" in the sample and for a taf this person manages;
  for any other KIFF taf, the account's name, else "The account".

`--page taf` opens the sample's Support replies, as `taf.png`; `--page taf-card` opens it on its
Card tab, with its one Card named for its helpdesk and its replies counted, as `taf-card.png`; `--page taf-card:<id>` opens a taf
of `--home` on it.

## A tafs cloud taf's Activity

A taf tafs cloud runs draws its own Activity (`TafActivityList`), a page at a time from
`GET /v1/tafs/{id}/activity?filter=…&cursor=…` on tafs cloud as the session (`activityPage`), all
in tafs cloud's words (`tafs-core/src/activity.rs`):

- its held calls first, as Needs you's cards;
- its Card unit requests (`.cardUnits`), each as Needs you draws it (`CardUnitExceptionPanel`,
  its Coach button and Dismiss dimmed): the last page's own (`card_unit_exceptions`) once read,
  else Home's for the taf; then tafs cloud's notice (`card_unit_exceptions_notice`), 13, dim. A
  page that sends them reads as strictly as Home: one without what the iPad needs, and the page
  isn't read;
- tafs cloud's filters, from its first page, as bordered buttons (the chosen one in the amber as
  text); choosing one reads its first page again;
- each day group's title (12 semibold, dim), then each call (`SourceActivityRow`): its title (15
  semibold) and detail (13, soft), its time (12, dim) and amount (13 semibold) at its end. The row
  opens its receipt (`ReceiptView`, the Record's, on the call as the Record's line with tafs
  cloud's kind, title and detail: `activity::evidence`). Under it its next step (`NextStepRow`):
  for whoever manages the taf, signed in, a button in tafs cloud's words: Connect it again opens
  Connect apps (signing that connection in again where its vendor signed it out needs planque's
  grants, which this computer doesn't read), Ask Coach opens Coach on this taf with tafs cloud's
  message, else the row's own words, in the box, nothing sent (for whoever may use Coach); anyone else, and a
  kind the app doesn't know, reads the words alone (`activity::next_action`);
- at the foot: the next page as the list reaches its end (`next_cursor`), tafs cloud's end words,
  "Nothing here." when no page has an entry, or what went wrong and Try again.
- `--taf-activity crates/tafs-app/fixtures/taf-activity-next.json` (synthetic: the contract's page
  with two not-done calls and their next steps) in the contract's place: CI's `taf-next`.

Read as strictly as the iPad's decoder, with one exception: a call's `held`, which the iPad's
`ActivityCall` requires and tafs cloud's `taf-activity.json` doesn't send, reads as not held when
it's absent. `--home shared/contracts/home.json --page taf:<id>` reads `taf-activity.json` beside it
(CI's `taf-home`). With `--home crates/tafs-app/fixtures/home-waits.json`, its own
`taf-activity.json` (the contract's, with Home's request as the page's own, synthetic) draws one
(CI's `taf-units`).

## Its knocks

For whoever manages a tafs cloud taf, and only where Home says tafs cloud offers doors
(`doors_offered`), its doors' knocks come first on its Activity, before its held calls
(`TafKnocksPanel`, `crates/tafs-app/src/knocks.rs`, `tafs-core/src/doors.rs`). The doors are read as
the session when the Activity opens (`GET /v1/tafs/{id}/doors`), tried again quietly after 1 s and
3 s; nothing is drawn until they're read, and nothing when no message waits. Read as the iPad's
decoders read them: every door and app whole, or none; a knock without its id, door, app, sender
or time, none; the rest of a knock when it can be.

- **Knocks · waiting on you** (amber eyebrow, the panel's edge in amber at 45%): each open knock
  from someone not paired, then **Paired**, a paired sender's message kept from its knock. The
  door's line about its day's messages (`rest`) isn't one of them, here or on the doors' screen
  (as the iPad filters it); `KnockCard` draws it with OK (an Ignore) where it's given one.
- **Each knock** (`KnockCard`), on amber at 7% with an amber edge, a paired sender's on the panel
  with a quiet edge: "● KNOCK · BY EMAIL" or "PAIRED · BY EMAIL" (10 semibold, monospaced), with
  "· DIDN'T CHECK OUT" when the sender check failed; for a paired sender "Paired · Do it or
  Ignore this message"; "Ana Ruiz (ana@example.com) wrote about "…". Nothing was done." (14
  semibold); the message (14, soft, three lines, selectable); its attachments, not opened; why
  the sender can't be trusted, when it can't.
- **Its answers**, unsigned, `POST /v1/tafs/{id}/doors/knocks/{knock}` as the session: **Do it**
  (amber, not for a sender who failed the check) opens "Tell Rae what to do" with the owner's
  words (Do what it asks, within your Card) and Send to Rae; **Pair Ana** or Pair them, for a
  sender who passed the check and isn't paired yet, which reads the doors again, the message
  still waiting; **Ignore**. A knock answered goes away. Why one wasn't sent shows under the
  panel, or in Do it while it's open; a 429 without tafs cloud's words is the app's own line.

The same knocks show in its chat at their times ([chat.md](chat.md#a-doors-knocks)), from one doors
model for the taf, shared by its chat, this panel and its doors' screen.

`--doors <file>` with `--home` draws a taf's doors from a file, as if tafs cloud offered them, and
its answers send nothing: `crates/tafs-app/fixtures/taf-doors.json` (synthetic), with
`access-manage.json` so the taf is managed, CI's `taf-knocks`.

## Its mail threads

Where tafs cloud keeps cases (`docs/doors.md` › Cases at the pin), each mail thread through a door
is one case, and the same panel lists them first, above its knocks, as tafs cloud orders them
(`crates/tafs-app/src/knocks.rs`, `tafs-core/src/door_cases.rs`). The list is read with the doors
(`GET /v1/tafs/{id}/cases`), once: one that fails leaves the last list, and the doors read stands on
its own. tafs cloud marks a knock a case covers with that case (`case`, kiff/tafs
`contracts/doors-covered.json`); one on a thread drawn here is left out of the knocks, in the
panel, the taf's chat, the dial and the doors' page alike (`Doors::beside`), and any other is
shown, so nothing shows twice and nothing waiting goes unseen.

- **Each thread's row:** who wrote (their name, else their address) and the subject, on amber with
  an amber edge while it waits on the owner (`waiting_on_you`), calmly otherwise. A click opens it.
- **The thread** (`GET …/cases/{case}`), in the panel's place, with Back: each message as mail
  (plain, selectable, nothing in it a link, attachments by name only); the taf's reason under its
  label, only one tafs cloud marks `by: "taf"`; why tafs cloud held the draft (the proposal's
  `concerns`, kiff/tafs `contracts/door-case-concerns.json`), each line amber as served, and "Held
  for a reason this app couldn't read" when one can't be read, so Send is never drawn without them;
  the draft that would go, with its subject, on an amber edge.
- **Its handle** ("Case 12", tafs cloud's `handle`) shows above who wrote. A long thread opens on its
  newest 20 messages, and the 20 before are read (`GET …/cases/{case}?older=…`) only as the owner
  scrolls up to its top, with one quiet "Loading…" line, until the thread is whole. Each message is
  kept once, by its id.
- **Its buttons come only from `actions`,** in tafs cloud's order, each one this build knows
  (`door_cases::KNOWN`) with a label: Close, Archive, Keep, Undo, Pair, and Do it, which opens the
  same "Tell Rae what to do" sheet as a knock's and sends the owner's words as `say`. Each goes
  unsigned, `POST …/cases/{case}/actions` with `{action, say?}`, then the thread and the list are
  read again; a refusal (`action_not_offered`: the case moved on) reads them again and says why.
- **This computer signs nothing.** Send and Reply myself are the actions the route takes a
  signature for (`signed`, and always these two), and this computer can't sign
  (`approval::THIS_COMPUTER`), so they're never drawn as buttons, and Edit, which only leads to
  Send, isn't either. In their place the thread says "This device can't approve. Approve on another
  device signed in to your account."
- **Connect an app** (`connect_app`, on a writer the taf couldn't answer for want of an app) opens
  Connect apps and is never posted: tafs cloud answers it with 400, as it does Edit
  (`door_cases::APP_ONLY`). The cases show only to whoever manages the taf, as on the other apps.

`--doors <file>` reads a file's `cases` beside its doors, and `open_case` as the thread open:
`crates/tafs-app/fixtures/taf-doors-cases.json` and `taf-doors-case-open.json` (the contract's
case), CI's `taf-cases` and `taf-case`. Nothing is sent.

## Its record

Where tafs cloud serves them, a managed taf's Activity is its record: a **Cases** section and an
**Unknown senders** section above its runs (`GET /v1/tafs/{id}/activity/sections/{cases|unknown}`
as the session; `tafs-core/src/record_sections.rs`, `crates/tafs-app/src/activity_sections.rs`).

- **Each section:** its title as tafs cloud gives it (eyebrow), then its rows under tafs cloud's day
  titles (`day_title`), in its order. The app computes no day.
- **Each row** says what happened and when, in tafs cloud's words: a case's handle or a knock's
  title, its subject, its time, and its line (with where it came from, `source_line`); its link in
  amber where it has one. There are no buttons on the record: the whole row only opens where its
  item is, a case's thread on Activity, or the door's page for a knock, where it's answered.
- **20 at a time:** the next 20 are read as the section's end scrolls into view, with one quiet
  "Loading…" line. Rows are kept once by id, the newest kept. A page that can't be read says why
  with Try again and keeps what was shown. A section tafs cloud doesn't serve yet (404), or one with
  no rows, isn't drawn, and the panel above stays as it was.
- **Nothing twice:** once a section is served with rows, its cases and knocks are listed there only,
  and the knocks and threads panel above steps aside (it still shows an open case's thread).
- `--sections <file>` draws both sections from a file (`{cases, unknown}`, each as tafs cloud answers
  it), whose rows open nothing: `crates/tafs-app/fixtures/taf-sections.json` (synthetic), CI's
  `taf-record`. Tests: `record_sections.rs` (each section read leniently, its opens, its days, paging
  with each row once) and `door_cases.rs` (the handle, the older page, a thread joined once each).

## Its doors

`DoorsView` (`crates/tafs-app/src/doors.rs`, `tafs-core/src/doors.rs`), with one `DoorsModel` per
view that every panel and sheet on it listens to. At the pin the iPad's page has no tab for it (its
tabs are Chat, Activity, Card and Setup): one door's screen opens from Setup › Starts when › Doors ›
Edit (`only`), and the whole of it, with the doors' own dial, from nowhere. Linux draws both, in a
sheet over the page.

- **The doors' dial** (`DoorDial`, without the taf's own dial): DOORS · TURN TO PICK, PRESS TO
  OPEN; the taf's avatar in the middle on a knob with grip ticks, in a glow that breathes while a
  door is open; each door's arc on the ring, lit in the taf's colour while open, grey while resting,
  dashed while closed; a pointer at the top; each door's badge on the ring (`DoorBadge`: "@" for
  email, "W" for WhatsApp, else its initial; filled in its colour while open) with an amber dot
  while a knock waits there, its name outside in capitals, and a last dashed "+" stop, ADD. Under
  the avatar, "EMAIL · OPEN" or ADD A DOOR, in the taf's colour unless the door is closed. Under the
  dial, tafs cloud's tap words for the door, else "Press Rae to close Email", or "Press Rae to add
  a door". The ring is Cairo shapes; every word and letter on it is a label over it (rule 14).
- **Turning it:** dragging turns it (past 6 points), a tap on a stop turns the short way to it,
  the arrow keys a stop at a time, each springing to its stop (`DialMath`, its tests ported);
  with animations off it jumps. A tap on the taf, Enter or Space presses: for whoever manages it,
  the door at the top opens or closes, or Add a door opens. It's a slider to a screen reader, with
  "Email door, open, 1 of 3".
- **The door at the top** (or the screen's own door): tafs cloud's line that its settings are
  below; its badge, EMAIL DOOR and where it stands (tafs cloud's words, else Open, Closed or
  Resting until tomorrow), with a switch in green for whoever manages it; its address (monospaced,
  selectable), Copy address for email ("Copied" for 1.4 s); a meter of today's messages, in the
  taf's colour or grey while resting, and the day's lines. Then PAIRED · CAN GIVE WORK with each key
  ("You" only on this person's own sign-in email; a name that is only the address isn't said
  twice; Unpair for one the owner paired), how it knows who wrote, Pair someone; or, for a door
  that can't tell, why no one can give work. Remove door in red.
- **An email door's two answer settings** (`answer_settings`): Answers any proven address
  (`proven_senders`) and Sends its replies by itself (`replies` "auto"), each its title, its line and a
  switch showing its state, drawn only where tafs cloud's door words carry all three of its lines
  (`title`, `line`, `on_prompt`) and only on an email door. Turning one on stays the phone's: the
  switch is live only while it's on and only for whoever manages the taf, and turning it off sends
  `PATCH …/doors/{door}` with `{"proven_senders": false}` or `{"replies": "ask"}`, as the session,
  unsigned. With either off, the line that this device can't approve and another one can.
  Where tafs cloud serves a setting's `sheet` whole (its title and every section's heading and text),
  an ⓘ beside the title (`door.sheet.proven_senders`, `door.sheet.replies`) opens it as a dialog: its
  title, then each section's heading and text, in tafs cloud's words and order.
  `crates/tafs-app/fixtures/taf-doors-answers.json` draws it (`--page doors:<id>:door_email`; the
  `doors-answers-sheet` screen opens Answers any proven address's sheet).
- **With no door:** for whoever manages it, ADD A DOOR, what a door is, and Add a door (none left:
  "No more doors can be added here."); for anyone else, that someone who manages it can add one.
  A door removed from its own screen: "This door was removed."
- **Its knocks:** Paired, then Knocks · waiting on you, each `KnockCard` as on the Activity; why
  a change failed, in red; the footer.
- **Add a door** (`AddDoorSheet`): its title and Done, a search, the apps that can tell who's
  writing, then those that can't, each with its badge and how; "No app called "…" here yet." or
  none left; replies only go to who wrote.
- **Pair someone** (`PairSheet`): what pairing does, the sender (email address, phone number, Slack
  member ID or the door's own word for it), a name (optional), Pair while there's a sender, Cancel.
- **The owner's changes, as the session, unsigned** (`kiff::cloud_send`): adding a door
  (`POST /v1/tafs/{id}/doors {"app"}`), opening or closing it (`PATCH …/doors/{door} {"open"}`),
  pairing (`POST …/keys {"id", "name"?}`, the sender trimmed), unpairing (`DELETE …/keys/{sender}`),
  each answered with the door (`{"door"}`), which replaces the one shown; removing it
  (`DELETE …/doors/{door}`, answered `{"removed"}`), after its question. A change that fails says
  why in red and leaves the doors as they were.
- **WhatsApp:** Add opens tafs cloud's signup page in the browser
  (`/doors/whatsapp/connect?taf=…&state=…`), with this signup's own one-use `state` (32 random
  bytes, base64url). The owner signs in with their business and picks the number; the page comes
  back to `tafs://doors/whatsapp`, which this app handles beside `dev.kiff.tafs:` (the package's
  `.desktop` and the AppImage's own entry). Any page could open that link, so the app takes only
  the return carrying the `state` it sent, for that taf, within 15 minutes, once; any other is
  dropped unread. With a code, the door is added as the session
  (`POST /v1/tafs/{id}/doors {"app", "code", "phone_number_id", "waba_id"}`); without one, it says
  "WhatsApp's signup didn't finish." A signup started again replaces the one before
  (`tafs-core/whatsapp_signup.rs`).
- **A Slack door's removal**, from one door's screen: planque's subscription is stopped first,
  signed by the device; this computer can't, so Remove's yes shows the can't-approve line and the
  door stays ([approval](approval.md)). Adding one through Slack's own sheet is Starts when's.
- **A door "From another application"** (`kind: "api"`, `APIDoorPanel`): FROM ANOTHER APPLICATION
  over its name, the switch; while paused, "Requests are refused until you open it…" in amber;
  TODAY, a meter in the taf's colour and "37 of 100"; "Last request {time} · {status}" only in
  tafs cloud's words (none drawn until it sends them, never its raw `status`), the time in the
  account's zone (`locale::date_time`, the iPad's `.abbreviated` date and `.shortened` time). Then
  KEYS, each with its name and "Made … · last used … · ends …iXrW" (never a key), Revoke in red;
  New key (off at two keys); the two-keys note and what a door's key can't do; **API
  instructions**, a dialog with where to send work (the whole address on tafs cloud), the example
  request reading `$TAFS_API_KEY` (monospaced, left to right in every language, scrolled sideways)
  and that the key isn't here; Remove door.
  - **Pausing it** is the one change sent from here (`PATCH …/doors/{door} {"open": false}`).
    Opening it again, New key, Revoke (after its question) and Remove (after its) are signed at tafs
    cloud by the phone's approval key: this computer shows the can't-approve line with "Approve on
    your phone instead" and sends nothing (`signed::Act::at_api_door`). Another door's changes go
    unsigned at the same paths, so the path can't tell them apart: `DoorsModel` asks
    `doors::api::only_signed` before every call and drops these.
  - `--page doors:<taf>:<door>:<button>` presses a button once the door is drawn, for the
    screenshots: `crates/tafs-app/fixtures/taf-doors-api.json` (tafs cloud's contract) and
    `taf-doors-api-paused.json` (synthetic: paused, one key), CI's `doors-api`,
    `doors-api-new-key` and `doors-api-instructions`.

### The taf's dial

Where the taf's dial was read, it stands in the doors' own dial (`TafDialPanel`, `TafKnobView`,
`crates/tafs-app/src/dial.rs`, `tafs-core/src/knob.rs` › `nav`, `face_lines`), the door's panels
under it, as on the iPad's Doors tab:

- DRAFT · V8 · NOT LIVE while a version waits; Ask Coach or find anything (opens Coach); the
  service menu, "Showing All services", with This taf and each connection's stops ("Notion · 2
  stops"), a new choice starting from the job with every ring unturned.
- **The dial**, on its 360 grid: today's work round the rim (done green, working blue, retrying
  amber, needing you red), When, What and Where as bands in their own colours inside it, in tafs
  cloud's order, each showing six stops at a time (`page`), a door's stop with its arc (amber while
  a knock waits, grey while resting, dashed while closed) and its light; the pointer at the chosen
  ring's top stop, or at the rim; the face with its kicker, its big word (the stop's state, its
  size, its label; the call's amount; else the taf's why) and its hint. Choosing a stop turns its
  ring the short way to bring it to the top (`nearestTurn`), springing there as the iPad's ring
  does (at once with the desktop's animations off), and dims the other rings; a door's stop on
  When picks that door for the panels below. The rings are shapes; the stops' labels are buttons
  over them, each turned with its ring and half a turn more in the lower half, so none reads
  upside down (`labelFlip`).
- **The face pressed:** a held call that may be approved once (signed: the can't-approve line);
  Coach for an "Add a door" stop; else, for whoever manages the taf, the chosen stop's act as the
  session: a door opened or closed (`PATCH …/doors/{door}`), a run started (`POST …/run`), a
  follow-up removed; an app event to approve opens its filters (`AppEventApprovalSheet`), where
  Approve, signed at planque, stands as the gate's line ([approval](approval.md)). With nothing
  chosen, it walks to the first stop.
- Under it, the stop's words or the dial's caption, the size in force, Needs you while a call may
  be approved once (its face), ‹ Why back to the job; **the remote** (Back, Lower, the power
  button to pause or resume every start, Raise, Next), under the dial here since a sheet that
  scrolls has no foot to keep it on; the waiting version's lines and Make it live (refused, as in
  Starts when); tafs cloud's line for today's work, opening its requests (`KnobRequestsSheet`),
  the one still asking for attention opened at once on its own page (`KnobRequestDetail`).

`--knob crates/tafs-app/fixtures/taf-knob-dial.json` (synthetic: the iPad's `Screenshots.knob`
with four services) with `--page doors:<id>` is CI's `taf-dial`.

`--page doors:<id>` with `--doors` and `--home` opens the doors over the taf's page, and
`--page doors:<id>:<door>` one door's screen, from a file, sending nothing:
`crates/tafs-app/fixtures/taf-doors-dial.json` (synthetic, from the iPad's `DoorsModel.sample` and
`DoorsTests`), with `access-manage.json` and `me-manager.json`, whose email is the owner's key.
CI's `doors` and `doors-door`.

## What it made

After its Card unit requests and before its work, a tafs cloud taf's items (`TafItemsPanel`,
`crates/tafs-app/src/items_panel.rs`, `tafs-core/src/taf_items.rs`): what it made and keeps up to
date, from `GET /v1/tafs/{id}/items` (`contracts/taf-item.json`) as the session. A 404 is no
items, and nothing is drawn; any other failure keeps what's drawn.
- **Each card laid out by the fields its item fills,** never by its kind or look
  (`design/typed-items-mockup`, frame 2; `taf_items::layout`): the head (its icon and kind, its
  state as a pill in its tone), the title, the note; a picture preview leads here, as a file's first
  page; then the headline drawn large (its label small over its `display`), any other preview at the
  card's full width, the steps folded into a bar (one segment per step in its tone, with tafs
  cloud's `steps_line` and the first step that isn't done), the facts in two columns, and the source
  line last. An item that waits on the person (`waiting_on_you`) is outlined in the amber. An item
  that fills only a title and a state draws its head, its title and its source line, as before. Every
  fact is on the card, in the order served, until tafs cloud marks which ones the card shows; the
  items keep tafs cloud's order. `tests/taf_items.rs` reads the sources to keep the kind out, and
  plants a card with each field missing.
- **The whole card opens the item** (frame 3), in a sheet over the page: all of it, the picture, the
  headline, every fact, every step with its time (a dot in its tone), its links and its source. A
  picture is read through tafs cloud as the session, only from the path it serves
  (`/v1/tafs/{taf}/items/{item}/preview`, `preview_path`). tafs cloud answers where its bytes are
  for a minute (`{url, url_expires}`, `preview_url`: HTTPS with a host and no credentials), and
  they're read there bare, as a sent file is (`kiff::download`): no session, no redirect. Its words
  stand for it while it loads or when it fails, and name it to a screen reader.
- **As served:** each value's `display` is drawn as tafs cloud sent it, marks and all, never
  formatted here. Someone else's words the taf quoted (`by: them`) are set apart by a bar, in
  italics. An icon or tone the contract doesn't name is `item` and `neutral`; a preview of a type
  this app doesn't know is left out; an action it doesn't know draws no button (none yet).
- **A link** opens only over https to the host the item names, with that host as its tip;
  anything else is text.
- **Products** (`preview.type: "products"`, tafs cloud's own search for the taf; the mockup's
  frames 2 and 9, `design/product-cards-mockup`): each product a light card of its own, the picks by
  rank (`#1`…`#8`) and the late finds after them, at most 12. A card draws the shop's title, the
  price's `display` (`commerce.price_from` when a choice changes it), the shop's earlier price only
  in the price's currency and as the shop's words (`commerce.price_was`: "€399.00 before, says the
  shop", never a saving), and the shop. Its picture is read through tafs cloud as the session, and
  only from a `/v1/thumbs/` path the contract allows; nothing stands in for it while it loads or
  when it fails, and its words name it to a screen reader. tafs cloud's `how` line follows the
  cards. There's no Buy button: buying is the taf's offer in the chat. A product that breaks the
  contract (a rank and `late`, neither, a rank out of 1 to 8, a rank already drawn, no price or
  shop) is left out, never the preview.
- **More** (`common.more`) reads tafs cloud's next page while there is one. An item missing its
  id, title, state or source line is left out, never the page.
- The icons are the app's own where it has one, else the desktop's; the train, car, bed,
  ticket, truck, tag and cart have none there, and draw the generic one.

With `--items shared/contracts/items-fixtures.json` (and `--home`), the page draws the first three
scenarios as its items: CI's `taf-items`. With `--items shared/contracts/items-products.json`, it draws tafs
cloud's products example: CI's `taf-products` (no picture: a screenshot reads nothing). With
`--items crates/tafs-app/fixtures/items-typed.json`, the mockup's frame 2 items (a case waiting on
you, a purchase, a week's sales): CI's `taf-items-typed`; with `items-typed-opened.json` and
`--page taf-item:<taf>:<item>`, the mockup's frame 3 invoice opened: CI's `taf-item-opened`. Without it, a screenshot draws none, so the other taf
screens keep what they show.

## Its work

Above its Activity, after its held calls, a tafs cloud taf's work (`WorkPanel`,
`crates/tafs-app/src/work_panel.rs`, `tafs-core/src/work.rs`). It's read as the session
(`GET /v1/tafs/{id}/work`), and again after a change; nothing is drawn until it's read, as the
iPad's. Under "Its work":
- **its line** (15, ink), unless its health's first line already says it (`repeats(workLine:)`);
- **its health** (`HealthLines`): the work's, else Home's. Each line is amber, or red when it's
  failing. A `credits` fix opens Plan & usage. A `coach` fix, for whoever may use Coach and
  manages the taf, opens Coach with tafs cloud's words in its box, nothing sent;
- **its oldest waiting case** in tafs cloud's words, amber and semibold once past the promise;
- **Answer within** (`PromiseRow`), for whoever manages the taf: the promise ("4 hours", "1 day")
  or Not set, and a menu of Not set and 1, 2, 4, 8, 24, 48 and 168 hours; a choice is
  `PUT /v1/tafs/{id}/promise {"hours"}` (null clears it) as the session, then the work is read
  again; "It couldn't be set. …" when it wasn't. "You're told when a case waits longer." under it;
- **its requests and skipped firings,** newest first. A request's line is amber when it needs
  you, red when it failed, else soft, with what it used ("34 credits") and where its result went
  under it. A step the run handed its owner (`your_step`) stands in its line's place as its card
  (`YourStepCard`, [Needs you](needs-you.md)), without the taf's name: Home's copy of it where
  Home lists it, which carries the vendor's link when tafs cloud vouched for it, else the
  request's own. Done and Skip it are signed: their tap says this computer can't approve. A door reply given up on offers **Send again** to whoever manages the taf
  (`POST …/requests/{run}/deliveries/{place}/send`, unsigned; "Sending again…" while it goes,
  "It wasn't sent again. …" when it didn't). A skipped firing is dim: nothing ran, which isn't a
  failure.
- **What went wrong reading it** in red, in its place.

Read as leniently as the iPad's `TafWork`: a part that isn't one reads as none, and a list with
one item it can't read reads as empty. The screenshot (`--work
crates/tafs-app/fixtures/taf-work.json`, synthetic: no contract for it at the pin) is CI's
`taf-work`, and with `access-manage.json`, Answer within and Send again, `taf-work-manage`; a
screenshot's changes send nothing.

## Its runs

After its work, a tafs cloud taf's runs (`crates/tafs-app/src/runs_panel.rs`,
`tafs-core/src/runs.rs`):
- **Runs** (`RunsPanel`): it works from its chat (no schedule, no Run now); else Paused, or tafs
  cloud's words for its next run ("Next run Fri 12:30"), or "Next run at 12:30", or On its
  schedule.
  - **Run now** (`POST /v1/tafs/{id}/run` as the session, no signature) turns to "Starting a
    run…" on the tap, so a second tap can't send one. A run it started shows among the runs
    it kept, read again. If its check started no run, tafs cloud's words say why. If it
    didn't start, "The run didn't start." and why, in red.
- **The runs tafs cloud kept** (`RetainedRuns`): its heading, the first page's 3 runs (`GET
  /v1/tafs/{id}/work/runs?limit=3`) with the firings that started no run in their places, each
  in tafs cloud's words.
  - Under them, its "more" line (`more_title`) opens every run in a sheet, 20 a page. The next
    page is read as the list reaches its end, then tafs cloud's end words.
  - What went wrong reading is shown with Try again.
- **A run's own page** (`KnobRequestDetail`): each kept run, on the page and in the sheet,
  opens it over the window (`GET /v1/tafs/{id}/requests/{run}`), titled Request:
  - where it came from (`from`), and its line;
  - each step with its mark: done (ok), next (a clock) or what went wrong (a warning), both
    amber; its line under it;
  - for whoever manages the taf, Try the reply now on each delivery that can be sent again
    (`POST …/requests/{run}/deliveries/{place}/send`, unsigned). It turns to "Sending again…",
    and the page is read again. If it fails, "It wasn't sent again." and why.
  - Ask Coach, for someone who may use Coach and manages the taf (`offersAskCoach`), and in the
    sample: the sheets close, and Coach opens on this taf ([Coach on a taf](coach.md)).
  - What went wrong reading it shows with Try again.
- **Read as strictly as the iPad's `RunsPage`:** a page without its title, or with a run it
  can't read, isn't one.
- The screenshot (`--runs crates/tafs-app/fixtures/taf-runs-page.json`, synthetic) is CI's
  `taf-work`, with the work.

## A Card's own lines

On the Card tab, as the iPad's `card(_:)`, all from Home as tafs cloud read it from KIFF:
- **At the top,** tafs cloud's words for the zone its times are in (`time_zone_words`, 13, soft).
  When its schedule runs in another zone, those words follow (`schedule_time_zone_words`, amber).
- **Under the front Card's limits:**
  - its totals for each item apart (`each_item`, 14, ink), blank ones dropped;
  - **How this is counted** (`counted`), a row that opens each tool's title over KIFF's lines,
    as the owner approved them (`CountedView`). The app adds no words of its own;
  - what of its totals is from calls the tool refused (`pending_text`, the money total's then
    the count's, 13, soft). This shows only for a live, active Card (`countsForReal`), since a
    test Card's totals aren't what the taf may do for real;
  - why its total has no currency (`unit_words`, 13, soft), with **Reconnect it in Coach** for
    whoever manages the taf and may use Coach, signed in (`offersReconnect`), which opens Coach.
- **Revoke**, for whoever manages the taf: a view-only session (KIFF's `approval_mode: view`)
  gets "To revoke this Card, use a device that can approve." in its place, as on every device;
  otherwise its question (Revoke and stop in red), whose yes revokes each of its Cards at KIFF as
  the session (`POST /v1/me/mandates/{id}/revoke`, unsigned: it takes authority away), then the
  button goes; KIFF's refusal is said under it. The sample's is there, dimmed.
- The screenshot (`--home crates/tafs-app/fixtures/home-card-lines.json`, synthetic) is CI's
  `taf-card-lines`.

## Its Setup

**The sample's Setup** (`crates/tafs-app/src/sample_setup.rs`), as the iPad's over the sample: its
job (`sample.{key}.job`); what it remembers, the sample's three notes (`sampleNotes`,
`tafs-core/src/sample.rs` › `notes`), each with Forget, asked first as a real note is, and gone at
once, nothing sent; then Pause or Resume (`togglePause`), which the sidebar's line says at once
("Paused by you", "Back to work"), as a "stop" in its chat does. CI's `taf-sample-setup`.

A tafs cloud taf's Setup tab, signed in with KIFF (`TafDetailView.setup(_:)`,
`crates/tafs-app/src/setup_pane.rs`, `tafs-core/src/setup.rs`), read when the tab is first shown
(`GET /v1/tafs/{id}/setup`, as strictly as the iPad's `SetupView`). As the iPad's `loadTafSetup`,
the read carries planque's grants proof (`Planque-Device-Signature`), signed with this computer's
device key with no prompt, as Connect apps' read is (`coach::proof`, this computer's id in KIFF read
once a session, `home_device`), so tafs cloud can read the taf's connections. Without one (no key,
no tenant, or KIFF doesn't name this computer) it goes as the session alone, and tafs cloud sends
`connections_error` in place of the connections. Until it's read, a spinner; when it can't be, why and Try again. Then, in
the iPad's order:

- **Its Card unit requests** (`card_unit_exceptions`), as Needs you draws them.
- **Its own Connect again** (`connect_again`, for whoever manages it): tafs cloud's words in amber,
  and its button in tafs cloud's words. Signing that connection in again is approved at planque,
  signed by the device: the tap shows the can't-approve line and sends nothing ([approval](approval.md)).
- **The job:** THE JOB, and its job as tafs cloud says it (`job_summary`), else "Works under {n}
  Cards"; **Improve in Coach** for whoever manages it and may use Coach, which opens Coach on a new
  conversation on this taf ([Coach on a taf](coach.md)).
- **Starts when** and, after the connected apps, **Results go to**: rows that open their screens
  (below).
- **Connected apps** (`ConnectedToolsRing`): why tafs cloud left the connections out (when
  this computer couldn't send planque's grants proof, it says so), with Try again; the taf in
  the middle (its job in an alert), one node per app around it (`setup::nodes`: the connection with
  actions, else one to sign in again, else the first; its name and actions, green while it runs),
  dashed lines to it and a green arc while it runs, and + for whoever manages it, opening Connect
  apps. Under it the workflow, folded: its title and summary, each step (green while it runs) and
  Change the workflow with Coach. Between the ring and the workflow, **how it uses websites**
  (`browsing`, the iPad's `BrowsingPanel`; `tafs-core/src/browser_ways.rs`), every word tafs
  cloud's, direction characters taken out: the way's title and line, Coach's reason; then a route a
  site refused (its line and sites, no button), or else the other way's button, for whoever manages
  it and may use Coach, which writes tafs cloud's `ask` in Coach's box. A refusal in any shape means
  no switch; a way other than `cloud` or `chrome`, or one without its words, shows nothing. A node opens its sheet (`ConnectedAppSheet`): where it stands
  (Sign in again: signed, refused here), what it may do, its workflow, its calls (opening the
  Activity narrowed to them: tafs cloud's `activity_query` after the filter, as it wrote it, left
  out unless it's a plain query; "All apps" over the list shows every app's again), other
  connections, Add actions with Coach, and Remove access, whose question's yes is
  signed at planque and refused here. A browser connection's sheet also has, before what it may
  do, its way's title and line, each site with its initials and its sign-in's health in its tone
  (amber soon, red stopped) with Why? behind an ⓘ (`SiteHealthRow`), and, for whoever manages the
  taf, tafs cloud's Sign in again words and button, which opens planque's live view on the phone and
  the Mac and is refused here as signing in again is (`setup_pane.rs` › `browsing_section`). A
  connection no version uses shows tafs cloud's line in amber and, under it, tafs cloud's
  Disconnect, for whoever manages the taf. It asks tafs cloud's question (its title, its body when
  sent, its Disconnect in red, Cancel); the yes asks tafs cloud to check again
  (`POST /v1/tafs/{id}/connections/{grant}/disconnect-check`, as the session with planque's grants
  proof, as Setup's read; `tafs-core/disconnect_check.rs`), which disconnects nothing itself.
  Still unused (2xx), it goes on as any connection's Disconnect, with the security key; in use now
  (409), tafs cloud's words are said in the sheet (else the app's changed line), Setup is read
  again and nothing is disconnected; any other answer says the app's line for it, and nothing is
  disconnected. Pressed once, it waits for its answer; an answer for a session that's no longer
  this computer's is dropped, and a taf or connection id that is empty, "." or ".." sends nothing.
  The panel is drawn only when it has something for this person: a way, a site, or Sign in again
  for whoever manages the taf.
- **What it remembers** (`MemorySummaryPanel`): tafs cloud's line for its notes (15 semibold), its
  latest (14, soft, two lines), and See all.
  - **See all** opens every note (`MemoryPanel`, `GET /v1/tafs/{id}/memory?all=true`), newest
    first: its words (15), its name from its path and time (12, soft), and Forget; then what the
    notes are for. With none, "Nothing yet…". Why they couldn't be loaded, in red. The Setup is
    read again once it's closed.
  - **Forget** asks first ("Forget this note?", the note, that it can't be undone, Forget in red,
    Cancel). Its yes takes the note away at once and `DELETE`s it at tafs cloud as the session,
    unsigned; a note already gone (404) counts as forgotten. A refusal puts it back, with
    "It wasn't forgotten. {why}".
- **Remove for good**, for whoever manages it: tapped, it reads what goes with the taf
  (`GET /v1/tafs/{id}/removal`, ending nothing), then asks ("Remove Rae for good?", what always
  goes and tafs cloud's words, Remove in red). Its yes is signed: with this computer's security
  key, its touch and PIN approve the removal, the taf's Cards revoked first, as the iPad's
  `removeTaf`; without one, this computer shows the can't-approve line under the button, and
  nothing is removed.

`--page taf-setup:<id>` with `--home shared/contracts/home.json` reads the contract's
`taf-setup.json` beside it (`--setup` another, such as `taf-setup-reconnect.json`), and `--memory
crates/tafs-app/fixtures/taf-memory.json` (synthetic) for See all; Forget sends nothing. CI's
`taf-setup` and `taf-setup-apps`.

### Starts when and Results go to

`TafSetupViews.swift` (`crates/tafs-app/src/starts_when.rs`, `tafs-core/src/knob.rs`), each a sheet
with its own navigation, over the dial as tafs cloud sends it (`GET /v1/tafs/{id}/knob`, and when a
version waits, `?version=` that one; a 404 then reads it again as it is now). Read as strictly as
the iPad's `Knob`: a field in the wrong shape and the dial isn't read ("The dial couldn't be read:
…"); one missing takes the iPad's default. Until it's read, "Reading what starts it…" or "Reading
where its results go…". Pulled past its top (`.refreshable`: a touchpad's or a touch screen's
pull, as GTK reports it), or on Ctrl+R or F5 while the focus is in it, a screen reads its dial again (`loadKnob`), and
Results go to its work too (`loadWork`, whose failed read keeps what was read); what was read stays in sight meanwhile, and a pull while
one is on its way asks nothing more.

- **The waiting version** (`KnobPendingPanel`, for whoever manages it): DRAFT · V8 · NOT LIVE in
  amber, tafs cloud's lines for it, and Make 2 changes live with your passcode (what the iPad names
  on a device with no Face ID or Touch ID). Making it live begins tafs cloud's switch, which stops
  the taf until it's finished, after the device's own check: this computer begins nothing, and the
  tap shows the can't-approve line.
- **Starts when** (`StartsWhenView`): its schedule (each line, − and + through tafs cloud's sizes,
  held while a newer version than the one shown waits, `acceptsChoices`; the next run and the
  account's zone; Skip it or Run after while still working); app events (Approve, disabled as the
  iPad disables it where the device can't approve; or Listening and Stop); its doors (each with
  Edit, opening the door's screen on top, [its doors](#its-doors), and Add a door…, whose Slack door
  opens Slack's sheet (`SlackDoorSheet`): the taf's own Slack bot connections, from planque's
  grants read with this computer's device key (connected, its agent's, Slack bots); one is chosen
  at once, and a chosen bot's channels are read the same way (`…/grants/{id}/channels`), each by
  its name, a private one marked, "The Slack bot sees no channel yet…" with none, and why when
  they can't be read. Adding the door on a channel subscribes it at planque, signed with the
  phone's key, so in its place this computer says it can't approve. With no bot, it says to
  connect one first); follow-ups it set itself, with their end and Remove; Change when it starts with Coach;
  Pause every start, or Resume ("Not every start could be paused. Try again." on a 502).
- **Results go to** (`ResultsGoToView`): at least one place stays on; tafs' own places (Reply to
  the sender, Alert our phones, Email me with the person's email), switched from the live taf's
  `results` and never a waiting version's, the last one on disabled (`liveBuiltIns`, `places`);
  each place in a connected app, through its other choice; Add a place from a connected app… with
  Coach; replies not sent, with Send again.
- **As the session, unsigned:** a dial change (`PUT …/knob`, the live `setting` copied, changed and
  sent whole, `when: {busy}`; it waits as the next version), tafs' own places (`PUT …/results
  {"places"}`, live at once), a follow-up removed (`DELETE …/follow-ups/{id}`), every start paused
  or resumed (`POST …/pause`, `…/resume`), a reply sent again. Each failure says why in red.

`--page starts:<id>` and `--page results:<id>` (the iPad's `-screen starts`, `-screen results`) open
them over Setup, with `--knob crates/tafs-app/fixtures/taf-knob-setup.json` (synthetic, the iPad's
`Screenshots.setupKnob` with a version waiting), `--doors` and `--work`; nothing is sent. CI's
`taf-starts` and `taf-results`.

## Sharing it

Under the head row, for whoever manages the taf, signed in with KIFF (`headerLine`'s `ShareLine`):
**Share** (a capsule with the share mark, 15 semibold) and who it's shared with beside it (14,
soft): "Shared with Finance and sam@example.test", "Shared with everyone" for KIFF's default group
alone, "Not shared" (the reader is never named), "Sharing…" until read. The shares
(`GET /v1/agents/{agent}/grants`), groups and people are read as the session, and again when the
sheet closes (`share.rs`, `tafs-core/share.rs`).

Share opens its sheet (`ShareTafSheet`), "Share {taf}", in two steps:
1. **Who uses it**: each group, its people under it, managers first ("Maria (manager), Ana"), and
   each person with their badge, each picked with a circle; "Choose someone on the account." under
   them. Cancel at the start; Next once read and something changed.
2. **What it means**: "Who gets {taf}" (or "{taf} won't be shared"), then each person's own chats,
   who gets it (a group with its people, everyone, a person) and who stops using it. Back at the
   start. **Share** at the end is signed on the iPad (one Face ID for every grant added and taken
   away, `signsSetup`'s grants route), so its tap says this computer can't approve, and nothing is
   sent.

The line sits under the head row from `shell.rs`, as the taf page's own file belongs to another
port. Screenshots: `--home shared/contracts/home.json --access
crates/tafs-app/fixtures/access-manage.json --people crates/tafs-app/fixtures/people-kiff.json`
with `--page share:taf-aaaa0000000000000000` (step one, CI's `share`) or `share-step2:…` (step two
with a change picked and Share tapped, CI's `share-step2`).

## Its Usage

On the Card tab, for whoever manages a tafs cloud taf, signed in: Usage, in amber with a chart and a
chevron, opens Plan & usage on this taf's credits this period and its runs (`TafCreditsView`,
[usage](usage.md)); Back there returns to Plan & usage.

## Its versions and its trial

For the person who manages a tafs cloud taf, under its name (`VersionsPanel`, `TrialViews.swift`;
app `versions.rs`, `tafs-core/versions.rs`): "Version 2 · live" (else "Versions") with a clock and a
chevron, and, while a trial is open, "Trying v3 · Resume" in amber. Both are read from tafs cloud
as the session when the page opens (`GET /v1/tafs/{id}/versions`, `GET /v1/tafs/{id}/trial`);
nothing shows until they're read, or when they can't be. A 401 signs this computer out.

- **Versions**, in a sheet: the eyebrow and what versions are; a switch under way, with Finish
  and Cancel; then each version, newest first: its number, "Live now" (green) or "Trying"
  (amber), its note, who made it and when, "brings a new Card" when it does, and what each ended
  trial came to ("Tried Nov 2 · 3 calls, 1 held · went back"). The live one offers nothing; the
  one being tried offers Resume the trial; the rest offer Try it and Install this version, both
  closed while a trial is open, and Install closed while another version's switch is under way.
- **What's sent:** Cancel on a switch (`DELETE /v1/tafs/{id}/switching`), and the trial's chat.
- **Install this version, Finish**, for a version with no Card draft, **with a security key**: the
  switch is begun as the session (`POST /v1/tafs/{id}/versions/{n}/switch`
  `{"redraft":false,"stop_blocking":false}`); a run in the way says tafs cloud's words, and
  nothing is stopped from here. Then the install is this computer's signed act, as a removal is:
  the key approves `POST /v1/tafs/{id}/versions/{n}/live` and its exact body `{}`
  (`Act::InstallVersion`, "Use version 3 of Rae"), sent with `KIFF-Passkey-Assertion`, and tafs
  cloud has KIFF check it. The key's sheet closed drops the switch, so the taf runs as it was; tafs
  cloud refusing it leaves the switch, with Finish and Cancel. The versions are read again after.
  Without a key, or for a version that brings a Card, the switch itself is asked of the phone.
- **A version that brings a Card takes two yeses:** the version's, which begins the switch, then its
  Card's. While the switch waits for it, the Card is read from KIFF and drawn over Finish and Cancel
  (its new Cards as one, a changed one as it is now and after, one it takes away struck through: `AgentDraft::shown`),
  and Finish asks for that very draft's confirm (`POST /v1/me/agent-drafts/{id}/confirm`), of the
  phone or the key. One that's confirmed already is asked of nobody: Finish reads what came of it. A Card that can't be read, or that KIFF sent no words for, says so and leaves
  Finish off. tafs cloud makes the version live at the next read of the versions, once KIFF has the
  Card. Until then Install this version is closed for every version.
- **After a yes on the phone** the versions are read until they say what came of it, up to nine times, two seconds apart
  (`VersionState::came_of_yes`): the version is live, or its switch waits for its Card. With nothing under way at the last read,
  or the same Card waiting after its own yes, "Version 3 isn't live." Where they can't be read, or a switch still stands, nothing is claimed. The page's Versions link is
  drawn again from what was read.
- **Trying a version:**
  - Try it opens what trying it means ("While you try it" and its four lines), then its Card, as
    the owner reads it before approving (`trialCard`): tafs cloud prepares it as a KIFF draft
    (`POST /v1/tafs/{id}/versions/{n}/try?can=cardless`, as the session) and KIFF's draft is read
    and drawn under "Its Card"; one that can't be read says why.
  - **A version with no Card of its own to try** (a taf that works only from its doors): tafs
    cloud answers `{draft: null, cardless: true, words}` (`contracts/taf-try-cardless.json`). The
    sheet shows its `words` in place of the four lines, and no Card; Start trying needs no key
    (nothing to confirm in KIFF) and opens the trial with `PUT /v1/tafs/{id}/trial` `{n}`. Only a
    trial tafs cloud opens with `cardless: true` and no draft is taken for one; any other answer
    with no draft can't be read. **With a security key**, Start trying
    (`startTrying`) reads the draft again (changed since it was shown, it's drawn again with "What
    you're asked to approve changed…", to read first), the key approves KIFF's
    `POST /v1/me/agent-drafts/{id}/confirm` with `{"as":"trial","version":…}`, exactly the version
    read (`Act::ConfirmDraft`, the sheet saying "Try version 3 of Rae, with its own Card"), and only
    once KIFF's draft says `trying` does tafs cloud open the trial (`PUT /v1/tafs/{id}/trial`
    `{n, draft}`, as the session), whose sheet opens. A KIFF that answers anything else starts no
    trial, and says so. Without a key, Start trying stays disabled with why (`ApprovalNotice`).
- **The trial** (`TrialScreen`), in a sheet named "Rae · v3": its bar on the amber (Trying version
  3, "not live"), Go back with its ask: **with a security key**, the trial's KIFF draft is ended
  with the key (`Act::EndTrial`), then tafs cloud's trial as the session
  (`DELETE /v1/tafs/{id}/trial`) and the sheet closes; a trial with no Card of its own has nothing
  in KIFF to end, so only tafs cloud's, with no key; without a key, the can't-approve line.
  Install, for a trial with no Card of its own, **with a security key**: asked first, then the key
  approves `POST /v1/tafs/{id}/trial/install` and `{}` itself (`Act::InstallTrial`), and tafs
  cloud has KIFF check it. Its guide and both asks are tafs cloud's `words`. Install of a trial with a
  Card, **with a security key**:
  asked first ("Install version 3?"), then KIFF's draft is read and, not confirmed live yet, the
  key approves its confirm (`{"version":…}`, "Install version 3 of Rae, with its Card"), then
  tafs cloud installs it as the session (`POST /v1/tafs/{id}/trial/install`), the version going
  live and the trial ending; without a key, disabled with why; what the trial is, in tafs cloud's
  words (what's new, what to try it with, that the live taf keeps working, when it ends unused),
  before its first message only, as the iPad's; and the trial's own chat
  (`/v1/tafs/{id}/trial/conversation`, `/v1/tafs/{id}/trial/messages`, the words alone, no
  files), kept apart from the taf's.
- `--versions` (with `--trial`) reads them from files (synthetic: no contract at the pin);
  `--page versions:<key>` or `trial:<key>` opens the sheet, and `try:<key>` the versions with the
  first Try it open over them; `--trial-draft` gives KIFF's draft its Card is, from a file
  (synthetic, `crates/tafs-app/fixtures/trial-draft.json`). CI's `taf-versions`,
  `taf-versions-try`, `taf-versions-trial` and `taf-trial`.

## Not yet

- Remove for good on a computer with no security key (the phone's).
