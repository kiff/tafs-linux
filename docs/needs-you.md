# Needs you

The iPad's Needs you (`NeedsYouView`) and its held call cards (`HeldCallCard`), beside the
sidebar. What they say is `tafs-core/src/needs_you.rs` and `held.rs`, tested there; the page is
`crates/tafs-app/src/needs_you.rs`.

## The screen

- **"Needs you"** at 34 bold, then each held call's card, 14 apart, the pane's full width with 16
  from each edge.
- **With nothing waiting:** board 6 (an empty tray under a calm check, in shapes:
  [illustrations](app.md#illustrations)), then a panel, "Nothing is waiting." (15 semibold) and "When a taf asks for
  something outside its Card, it shows up here and on your lock screen." (14, soft).

## Alerts offered

While alerts are off here, Needs you offers them first, under its title, as the iPad's
`AlertsCard` (`tafs-core/src/alerts.rs` › `offers` and `offer`):

- **When:** signed in with KIFF, on a computer holding the session's device key (a session kept
  here: the iPad's `sessionHasKey`), for someone who may answer the account's holds
  (`canAnswerHolds` not false), while Account › Alerts' switch is off. It's read each time Needs
  you is drawn, so turning alerts on in Account › Alerts takes the card away.
- **What it says:** "Know the moment a taf needs you" (15 semibold), then Account › Alerts' own
  line, "Get an alert when a taf needs you" (14, soft). The iPad's "…even with tafs closed" is a
  phone's push. This computer reads held calls only while tafs runs, so it isn't said.
- **Turn on alerts** turns on Account › Alerts' switch, and the card goes. A desktop's
  notifications need no one's permission first, so there's nothing to ask and nothing to wait on.
- **Not on Linux:** the offer right after signing in (`AlertsOfferSheet`). Needs you's card is
  where it's offered.
- `--page needs-you-alerts` draws it for the screenshot without touching the switch (CI's
  `needs-you-alerts`).

## A held call's card

An amber-edged panel (`Panel(stroke: amber 40%)`):

- **The taf:** its avatar (32) and name (14 semibold), else "A taf"; at the end, the time left,
  counted down every second ("9:37 left", monospaced 12, in the amber as text), then "expired".
- **The amount**, when the call has one, at 44 bold: on a money call, KIFF's own text for it
  (`moves.text`, "€20.00"), never a figure worked out here; when KIFF couldn't read it in a
  currency (`moves.read` false), "KIFF couldn't read the amount." in its place (16 semibold, in
  the amber as text), and no figure; the same when KIFF sent a `moves` that doesn't read (fails
  closed). Only with no `moves`, or a null one (an older KIFF), as before: in its own currency, or
  saying it has none. A screen reader says it as drawn: "Amount: €20.00", or
  that KIFF couldn't read it.
- **What it asks** (16 semibold), and what it's for (14, soft) when the sample says. With no amount
  and no "couldn't read" line, what it asks leads instead, at an action's size (22 bold), so an
  identifier never reads as supporting text (the design book's page 3, the iPad's `leadsWithMoney`;
  `CardLines::leads_with_money`). The taf's name, what it asks and what it's for wrap however long
  they are, never cut short.
- A screen reader reads the face as one sentence: "Rae asks: Refund a payment, €150. €150 is over
  the €100 limit for one call. It lapses at 13:10. Nothing is sent until you approve."
- **A held mail send as it will leave**, when KIFF names it whole (`mail` on the held call, read
  from the call's own arguments; the iPad's `HeldMailView`, `held_mail::HeldMail` here): To, and
  Cc, Bcc and From when sent; the subject on one line; KIFF's flags as lines (replies in the
  thread, saves a draft, adds the signature); the body with its breaks, the disclosure line
  included, as plain text (HTML shown as written, never rendered); and each file as the taf's own
  label ("Attached by the taf: agenda.pdf") with the file it actually sends under it, whole, and
  its size in the person's language ("File it sends: … · 2 kB"), never as a checked file. Every
  line is selectable, never markup or a link. A `mail` that doesn't read whole is none, and the
  call is read only in part (below).
- **The taf says:** what the call is on and why, in the taf's own words, under their own heading
  on a soft wash: drawn verbatim, never as markup or a link, and never in place of KIFF's amount,
  rule or action. One plain line each, control characters and line breaks as spaces, cut to
  KIFF's caps (120 and 280) with "…".
- **Details:** what a call is on, one line an argument, monospaced and selectable, behind a
  disclosure: never the amount again, nor KIFF's own arguments.
- **Why it's held**, KIFF's ask with its line breaks, in its own amber band (14 medium on the amber
  at 14%, full width) right above "Nothing is sent until you approve." and the answers, so the
  rule sits beside the action (the design book's page 3, as the iPad's). A purchase keeps it
  too (`CardLines::asks_in_band`): the iPad leaves it off only because its purchase body draws
  KIFF's own lines, and this card has no such body. A screen reader isn't told it twice: the face's sentence says it.
- **Under it:**
  - **Expired:** "Expired. Nobody answered in time, so KIFF refused it and nothing was sent."
  - **Someone else answers** (the person can't answer the account's holds): "Nothing is sent until
    you approve." and "Someone who approves on this account answers this. Their answer shows here."
  - **A call from KIFF:** "Nothing is sent until you approve.", the iPad's line for answering in
    KIFF, and **Answer in KIFF**, which opens the call's page (`https://app.kiff.dev/needs-you/<id>?lang=…`).
    With this computer's security key, Approve once and Extra room go from here, and so does the
    third answer, **Allow this from now on** (below). A session with no key gets the line and
    Answer in KIFF alone. `--held` reads KIFF's held calls beside `--home`; CI's `needs-you-kiff`
    draws one.
  - **The sample's:** "Nothing is sent until you approve.", Approve once (when approving once can
    pass it, else why not), its next steps and Refuse.

## Allow this from now on

The iPad's `AllowSheetView` and `HoldAllow` (kiff/tafs `docs/allow-from-now-on.md`): a held call's
third answer changes the taf's Card, as narrowly as it can, so calls like it go on their own.

- **When it's offered**, decided from the held call alone, with no request (`allow::offers`):
  - KIFF names `holds.allow` among the account's capabilities (a missing list shows no button);
  - the person manages Cards;
  - the call's taf is tafs cloud's;
  - the hold is from KIFF, isn't a sign-in fill nor Coach's install, and every breach is one a
    Card change lifts (`per_action_exceeded`, `limit_reached`, `resource_not_on_card`);
  - this computer's security key approves for the session. Its button, an outline, follows
    Approve once.
- **The tap** opens the sheet and asks tafs cloud for the offer now, as the session
  (`POST /v1/tafs/{id}/holds/{exception}/allow`, `{}`). Its answer is read as strictly as the
  iPad's decoder. A `none` shows tafs cloud's words, with nothing to sign.
- **This computer reads KIFF's draft itself** (`GET /v1/me/agent-drafts/{id}`, as the session) and
  checks it's exactly what was offered (`allow::matches`, the iPad's `HoldAllow.matches`). The
  draft must:
  - be for the call's agent, and from this hold when it says;
  - retire no Card and add none;
  - change only the Cards the offer names, each once, and each must read as that Card in force
    with the one offered change made (`applied`: a per-call cap on the held action, a total or a
    count in its unit and window, or one value added to the held action's scope);
  - leave every other term as in force: actions, caps, scopes, states, next steps, totals with
    their measure and per-item parameter, what happens past a limit, holders, domain, environment,
    location and validity. A time is compared as the instant it names. A Card KIFF marks
    unchanged must read as in force;
  - when KIFF names the Card in force a revision is compared with (`current.id`), be the one it
    revises (`revises`);
  - carry on each of its Cards only keys the check reads (`allow::keys_known`, the iPad's
    `HoldAllow.keysKnown`, over the draft's bytes as KIFF sent them), so a term KIFF adds later is
    never signed unseen. The keys are kiff/tafs `vectors/agent-draft-keys.json`'s, by object. A
    key whose value is null sets nothing, a Card's `id` is the Card it revises, and a
    `quantity_of` says what its `quantity` says. The vector's cases, over KIFF's own draft pinned
    in `contracts/kiff-agent-draft-from-hold.json`, are this computer's tests
    (`tafs-core/tests/allow_keys.rs`). Both checks are `allow::signable`.

  Anything else shows "This change isn't what was offered.", and there's no Approve.
- **The sheet:** its title; tafs cloud's change, before and → after; KIFF's own lines for each
  Card that changes; what it would have done; **Let this one go out too** (on by default), and
  with it off, that the call still waits for its own answer; **Round up to {amount}** when the
  offer names one, which asks tafs cloud for the rounded draft and checks it the same way (the
  app never rounds); then **Approve**.
- **One approval with the security key** (`Act::AllowFromNowOn`): KIFF's
  `POST /v1/me/agent-drafts/{id}/confirm` at the version read, with
  `{"hold": {"id", "accounting_version"}}` when the switch is on, so KIFF lets the call go under
  the same signature. KIFF takes a passkey's assertion as critical, as a Card change that widens
  needs. Without the hold's accounting version, nothing is signed ("KIFF doesn't take your answer
  to this one."). Nor with the switch on for a call `Act::answer` never approves once (read only in
  part, a sign-in fill, Coach's install): `Act::allow_from_now_on` refuses the whole answer rather
  than send the change without the call, and the sheet says the same line. The check runs again
  as the key is asked (`Act::request`), and once more just before the signed request is sent
  (`Act::still_requests`, in `key_approval::approve` and `kiff::send_with_key`), so a call read
  again since the tap is judged as it reads then, as `Act::answer` judges Approve once. Read
  again while the key was asked, nothing is sent and the key sheet closes with the same line; so
  does Approve once's or Extra room's signed answer (`Act::still_answers`).
  Its key sheet says
  "Change the Card so requests like this go on their own".
- **After:** the sheet closes. With the call sent too, its card goes and the run that paused on
  it goes on (`continueHeld`), as after Approve once. With the switch off, the card stays for its
  own answer.
- **Where:** `tafs-core/src/allow.rs` (the rule, the offer, `matches`), `drafts.rs` (the draft's
  full terms), `signed.rs`, and `crates/tafs-app/src/allow_sheet.rs`.

## KIFF's held calls

Signed in, with Home, the app reads `GET /v1/me/card-exceptions?status=held` at KIFF as the
session (`heldCalls`), and each call as the iPad shows it (`KIFFMapping.held`):

- **Its name** (`says`): its tool's title, with the action in words unless the title names it;
  a grant's own prefix and suffix never shown (`toolWords`).
- **Why** (in this order): KIFF's own words (`reason_text`), in the reader's language; else its
  outcome in words ("Over the Card's limit for one action"), never KIFF's reason code as sent. This
  app words no Card's limit itself. KIFF's words are drawn as the shared held-shown table says
  (tafs's `vectors/held-shown.json`, read row by row by `tests/held_shown.rs`): direction marks
  dropped and KIFF's own spaces as sent; on one line in the sidebar, the dial and the alert, each
  control character and line separator (a line break, U+2028, U+2029) a space (`held::one_line`);
  on the card with its line breaks, a CR LF, a lone CR, U+2028 or U+2029 one break
  (`held::as_drawn`). A hold with no `reason_text`, or one with nothing left to show once drawn
  (blank, or only direction marks, control characters and characters that draw nothing, the
  iPhone's `Handling.hidden` set: U+00AD, U+180E, U+200B to U+200D, U+2060 to U+2064, U+FEFF,
  U+206A to U+206F, U+E0000 to U+E007F; `held::shown`), is read only in part: the owner can't
  read why, so Refuse only, as on the iPhone (`held_mail::partly_read`). One of those inside real
  words is drawn as sent.
- **Its amount:** a parameter KIFF declares a unit for, in that unit; else the parameter a breach
  sums, as a bare number.
- **What it moves** (`moves`): KIFF's own read of a money call's amount, read apart, never a
  failed hold (`held_moves::of`). It reads only as `read` false, or `read` true with `minor` and
  `scale` whole numbers from 0, `currency` three capital letters and `text` that isn't blank once
  its direction characters are gone (`held_moves::read`). It fails closed: any other shape KIFF
  sends is unread, so the parameters' figure never comes back that way. Absent or null is none.
- **When it lapses:** KIFF's time, else 10 minutes after it was held.
- **Its taf:** the one Home lists for the KIFF agent it's held for, else "A taf".
- Each held call is read on its own, as strictly as the iPad's decoder (`heldRead`,
  `held::read_held_each`): a call lacking a field it requires, or with one of the wrong type, is
  left out and counted, and every other call shows, in KIFF's order. A call left out is never
  drawn, so nothing offers to approve it; it still waits in KIFF. Needs you says how many, above
  the calls it could read, and that none goes ahead without the person's approval
  (`needs_you.held_unread`, `needs_you::with_unread`), as every app does; so it never says nothing
  is waiting while KIFF holds one. The count also goes to the app's log (standard error), as a
  number only, never the call's content.
- **Read only in part** (`held_mail::partly_read`, the same field list on every app, from KIFF's
  `withHeldWords`): something the owner must see before saying yes was sent but doesn't read here.
  That is KIFF's line for the call (`summary`), the amount or its text, an argument line
  (`details`, where a send's recipient is), the mail, or `arguments_unavailable`, or argument lines
  with no arguments to match. A field that's absent or null is no field, and the taf's own words
  count neither way. Such a call is listed, says "This held call can't be read, so it can't be
  approved. You can still refuse it.", and offers no Approve once, Extra room or Allow this from
  now on; `signed::Act::answer` refuses to sign either for it, and `Act::allow_from_now_on` to send
  it, whatever draws the button (`held::read_in_part`). Refuse goes in KIFF.
- A body that isn't KIFF's list fails the read, and no held calls are drawn; Home still is. It's
  never taken for "nothing held". The minute watch for notifications reads the same way.

The held calls also feed the sidebar's NEEDS YOU and the Overview's, Needs you's count where
tafs cloud sends none, and Your tafs (a taf a call waits on is relevant now, and comes first).

## Steps and Coach's waits

Signed in, Home's (`your_steps`, `coach_waiting`, `coach_waiting_clear`) come before the held
calls, in the iPad's order:

- **A step a taf handed the person** (`YourStepCard`), in the amber: tafs cloud's title, the taf,
  what (16 semibold) and why (14, soft); the vendor's page when tafs cloud vouched for its link
  (an https link whose own host is tafs cloud's `link_host`, the two compared as each reads in
  ASCII, punycode, since Home sends the host as punycode and the link as written; a host with a
  port, path, user or anything but a name is no button, as is anything else), which opens in the
  browser exactly as it was parsed and checked (never the string as sent), with its host under it
  in the form the shared host table rules (`vectors/link-hosts.json`, `chat_links::host_shown`):
  every label in one script as its letters with the punycode in brackets, a label mixing scripts
  or in a script not listed as punycode alone, an ASCII host or an address by number as it is. The
  line is one left-to-right isolated run, never cut: a long host wraps, so its registered end is
  always on screen. Then Done and Skip it. The answer is signed by the device key
  (`answerHandoff`), so their tap shows the can't-approve line under them and sends nothing
  ([approval](approval.md)).
- **"Set all aside"** above two or more of Coach's waiting chats, when tafs cloud sends its words
  (amber, `SetAllAsideButton`). Tapped, tafs cloud's one ask: its title, its words, its yes (red)
  and its no (else Cancel). Yes sets every listed chat aside.
- **A Coach chat waiting on the person** (`CoachWaitingCard`): tafs cloud's line with Coach's
  mark; Open Coach, for someone who may use Coach, which opens Coach on that chat
  (`openCoachWaiting`); Set aside (soft), when tafs cloud sends its words. One without its chat
  or either line isn't listed.

Setting aside is tafs cloud's "not now", never an approval, and nothing is signed
(`setAsideCoach`): `POST /v1/home/coach-waiting/{session}/set-aside`, or
`/v1/home/coach-waiting/set-aside` for every one, as the session. This device's signed read of its
connections goes with it as `Planque-Device-Signature` when it has one, so tafs cloud can withdraw
a connection the chat asked for. A row goes once tafs cloud names it among the chats it ended
(`set_aside`), and Home is read again; a refusal keeps the row and says why, in tafs cloud's
words; a 401 signs this computer out. While it's on its way, the row's button and Set all aside
send nothing more. The iPad's swipe on the line isn't drawn: the button does the same.

"Nothing is waiting." shows only when no step, Coach chat or held call waits. Read as the iPad
reads Home: a step without its `handoff` fails Home; a Coach wait never does.
`--home crates/tafs-app/fixtures/home-waits.json` (synthetic) draws them, CI's `needs-you-waits`.

## A saved sign-in a taf needs

Home's `sign_ins` (`sign_in_soon`, `sign_in_stopped`), after Coach's waits, as the iPad's `SignInNeedCard`
(`tafs_core::sign_in_needs`, `needs_you.rs` › `sign_in_card`). Each is read on its own: one of a kind this app
doesn't draw, without its connection, site or taf, or without every word it needs is left out, never Home.
- **The card:** every word tafs cloud's, its edge red when the sign-in stopped and amber when it's soon, and its
  eyebrow so too; then the title, the line, Sign in again, and Later (soon) or Skip this run (stopped). Why? is a
  button when tafs cloud titles its answer; with no title, the answer shows as it is.
- **Later and Skip this run** are tafs cloud's "not now", `{}` as the session, nothing signed:
  `POST /v1/needs-you/sign-in/{grant}/{site}/later` and `POST /v1/tafs/{taf}/held-sign-in/skip`. The card goes at
  once, and Home is read again once tafs cloud takes it; a refusal brings it back with tafs cloud's words. A
  connection, site or taf id that is empty, "." or ".." makes no path (`sign_in_needs.rs`), and the button sends
  nothing.
- **Sign in again** opens planque's live view on the phone and the Mac. This computer has no web view to hold it,
  so it says this computer can't, with "Approve on your phone instead".

## What a taf handed the person in planque's hosted browser

Home's `held_sends` and `your_turns` (tafs cloud's `heldSendsOf` and `handsOf`), after the sign-ins
(`tafs_core::hands`, `needs_you.rs` › `held_send_card`, `your_turn_card`): held sends first, then "Your turn"
steps, each oldest first, at most 20 of each. Each is read on its own, and one that doesn't read (an id or host
that isn't one, no taf, or without the words its kind is drawn with) is left out, never Home. Either one waiting
means "Nothing is waiting." doesn't show.
- **The card:** every word tafs cloud's: the taf, the title, the line (a "Your turn" step's is the taf's ask,
  quoted), and until when it waits. A held send and a step have **Not now** and **Open**; a send that couldn't be
  shown has **OK** alone.
- **Open** asks planque for its live view (`…/grants/{grant}/hands/{hand}/view`). This computer has no web view to
  hold it, so Open says this computer can't, with "Approve on your phone instead", as Sign in again does.
- **Not now, and OK on a notice,** are planque's decline of that one hand (`…/hands/{hand}/decline`), signed by this
  computer's device key with no prompt (`planque.rs`, `Safe::Decline`): it only ends that hand (nothing is sent, kept
  or widened). Only a hand Home listed for this account is declined (`hands::decline`), with its connection and hand
  as Home gave them; the signature covers this account, that connection and that hand, so it can't be taken for any
  other. It goes to planque alone, never with the session, with the empty body it was signed over.
  - 2xx, or 410 (it no longer waits): the card goes, and Home is read again.
  - 401 (KIFF doesn't vouch for this computer), or 403 `window_required`: "Approve on your phone instead", the card
    staying. planque files the decline as a routine route, so it takes a computer's device key with no approval
    window only until planque asks a computer for one; this computer can't open one.
  - Anything else: the card stays, with planque's words when it sends them, else the plain line.
  - A computer without its key, or that KIFF doesn't name, says "Approve on your phone instead" and sends nothing.
- **What tafs-core reads already** (`hands.rs`), for the day this computer has a view: Open's and Not now's paths and
  their body (`{}`), and a view opened only on planque's own `/browser/view/`. A masked value is never kept. There is no
  Send it here: it's on planque's own view, so this computer never asks planque to send a held request.
- The `needs-you-hands` screenshot shows a held send, a send that couldn't be shown and a "Your turn" step.

## A taf's question

Home's `replies_waiting` (tafs `docs/api.md`, "A taf's question"): a run of the person's own paused
on its taf's question, oldest first, one per run, after the refusals (`replies_waiting.rs`, as
Android's `ReplyWaitingPanel`). Every word but the eyebrow is tafs cloud's: Needs you in amber,
`words.line`, and `words.open`. Open opens the taf's page, on Chat, where the question is and a
reply goes to it ([chat.md](chat.md)). A row with no taf, run, chat or either of its words is left
out, never Home, and a second for the same run too; only a question whose taf this computer lists
is drawn, since Open goes to its page. A question still waits on the person, so "Nothing is
waiting." isn't said while one is here.

## Did this happen?

A money call whose outcome KIFF can't prove (`DidThisHappenCard`): its answer was lost, the tool
refused it with nothing showing it had no effect, or it's one of the first calls of a money
operation on probation. Read from KIFF (`GET /v1/me/did-this-happen`, `tafs-core/unproven.rs`)
only for someone who may answer holds (`holds.answer`), as `loadUnproven`; an answer that can't
be read shows none, and a 401 signs this computer out. They come after Coach's waits and before
the held calls, newest first, and "Nothing is waiting." shows only when none waits either.

Each is an amber-edged panel: "Did this happen?" (13 semibold, amber), KIFF's words for the call
as they are (15 semibold) or, before KIFF sent them, its title and amount; why KIFF asks, in its
words (13, soft). No and Yes are signed like an approval, and this computer approves nothing (its
key is in software), so where they'd be the card says "This device can't approve. Approve on
another device signed in to your account." (`ApprovalGate`'s `ApprovalNotReady`, 14 in ink;
`docs/approval.md`), as tafs-macos #76 does: it's answered on the phone. `--home shared/contracts/home.json --unproven
crates/tafs-app/fixtures/unproven.json` (synthetic) draws two, CI's `needs-you-happened`.

## Card unit requests

A taf asked for more of a Card's unit than the Card allows (`CardUnitExceptionPanel`), from tafs
cloud's Home (`card_unit_exceptions`). Every field is required, as the iPad's synthesized decoder
reads them, so one missing fails Home. They come after "Did this happen?", and "Nothing is
waiting." shows only when none waits either.

Each is a panel: tafs cloud's title (16 semibold), words (14, soft) and history (12, dim); its
Coach button (`action_title`) only for someone who may use Coach and manages the taf (`canDiscuss`:
the access read's `manage` for the taf's KIFF agent); then Dismiss in red. The Coach button opens Coach in a new
conversation on the request's taf with tafs cloud's `coach_text` in its box, for the person to
edit and send; nothing is sent (`discussCardUnit`, [Coach on a taf](coach.md)). Dismiss is signed like a refusal (`dismissCardUnit`, KIFF's `reject`), so its tap shows
the can't-approve line under it and sends nothing. The same panel stands on a taf's Activity and
Setup. `--home crates/tafs-app/fixtures/home-waits.json` (synthetic) draws one, CI's
`needs-you-waits`; `needs-you-set-all-aside` and `needs-you-dismiss` tap Set all aside and
Dismiss.

## Knocks

A knock at a taf's door waits for its owner too. Home's tafs carry their doors (`doors`:
`DoorLight`'s app, open, resting and knocks; a field missing or of the wrong kind reads as nothing
to show, and a door that isn't an object fails Home, as the iPad's keyed decoder does). After the
held calls, each taf whose doors' knocks add up to more than none has a row, in the tafs' own
order: an amber-edged panel with its avatar (32), name (14 semibold), "Someone knocked at its door.
Nothing was done." or "{count} knocks at its doors. Nothing was done." (14, soft), and a chevron.
It opens the taf's page, whose Activity opens first, where knocks are answered; a screen reader
hears "Opens {taf}, where you answer it". A knock also makes its taf relevant now in the sidebar
(`relevantNow`). "Nothing is waiting." shows only when none knocks either.
`--home crates/tafs-app/fixtures/home-waits.json` (synthetic) draws one, CI's `needs-you-waits`.

## Notifications for held calls

The iPad's hold notification (`HoldNotification.swift`: `words`, `fill`, `time`), and removing it
once the hold is gone (`PushDelegate`'s `removeAlerts(forHold:)`), are ported to
`tafs-core/src/hold_alert.rs` and `main.rs` › `watch_holds`. The iPad gets tafs cloud's push and
fills it in from KIFF. A computer gets no push, so while tafs runs signed in with KIFF it reads
KIFF's held calls (`GET /v1/me/card-exceptions?status=held`) about once a minute (±20%, so computers don't read in step), as Windows does
(tafs-windows#69):

- **What's notified:** each call held since the last read, as a desktop notification
  (`gio::Notification`), unless its time to answer has ended (`expires_at` at or before now;
  none says, its hold time plus 10 minutes): as on the phones, a call that can't be approved any
  more gets no notification, though KIFF may still list it (`hold_alert::fresh`). Its title is "Rae needs you", Coach's own agent reads "Coach needs
  you", and an agent no taf has reads "A taf needs you". Its body is what the call does and its
  amount, why it's held, and when to answer by, in the account's zone with the zone's short name
  when this computer's clock differs, then "Nothing is sent until you approve.".
- **What isn't:** what already waited when the account was read. That's in Needs you, and
  opening tafs doesn't announce it.
- **Who's notified:** only someone who answers held calls (`holds.answer`, as `canAnswerHolds`).
- **Gone:** a hold no longer held (answered elsewhere, or lapsed) loses its notification at the
  next read. Signing out withdraws every one, and ends the reads.
- **Clicking one:** tafs comes to the front and reads the account again, opening on Needs you
  (`PushDelegate.open`), and once Needs you lists that hold, its card (or its Card unit
  request) is brought to the top (`requestedHold`). CI's `needs-you-hold` opens as one would.
- **A read that fails** changes nothing, and the next minute reads again. A 401 signs this
  computer out, as any read does.
- **Each notification's id** is its hold's id hashed (SHA-256), so any id KIFF sends is a safe
  one.

Unlike Windows, the reads don't pause while the window is minimised: a minimised window is when
a notification helps. Needs you itself is read when the account opens and when a notification
is clicked, not every minute.

## Not yet

- **Signed answers:** a held call's answers, a step's Done and Skip it, and dismissing a Card unit
  request are signed, so their tap says this computer can't approve, and nothing is sent. With a
  security key, Approve once, Extra room and Allow this from now on go from here; the rest stay refused
  whatever the key ([approval](approval.md)). The sample's answers come with the sample's Card
  checks: until then they're dimmed.
