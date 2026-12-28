# A taf's chat

The iPad's taf chat (`TafChatView`), on a taf's page's Chat tab, for a taf tafs cloud runs, signed in
with KIFF, and the sample's ([below](#the-samples-chat)). The page opens on it, as the iPad's does. What it reads,
holds and draws is `tafs-core/src/taf_chat.rs`, tested there and in every language at the pin
(`tests/at_the_pin.rs`); the pane is `crates/tafs-app/src/taf_chat.rs`. What it shares with Coach's
conversation ([coach.md](coach.md)) is shared code: the routes, bodies and answers of what's sent
(`tafs-core/src/coach_send.rs`: `messages_path`, `steer`, `stop`, `sent`, `steered`, `Refusal`,
`merge`, `stamp`, `steered_into`), the owner's bubble, an answer's words, the dots, the times between
parts and the message box (`crates/tafs-app/src/chat.rs`). Nothing it sends is signed: each goes to
tafs cloud as the session (`kiff::cloud_send`).

## What's read

`GET /v1/tafs/{id}/conversation` as the session, with no proof and no session: the taf's last runs
and the person's live chat (`conversation`). It's decoded as the iPad's `thread(_:)`:

- `messages` strictly: one the app can't read fails the read, and the chat says "The thread couldn't
  be loaded. …" above the box. Each message's marks (`work`, `door`, `delivered`, `counted`,
  `refused`, `answers`, `id`) as leniently as Coach's.
- `working` (`{session, run?}`) strictly when it's there.
- `steering`, `stopped` and `capped` leniently: one it can't read is none. `stopped` names any stop;
  an older tafs cloud's `capped` stands in for it.
- `ended` (`{run, words}`, `RunEnded`) leniently: one without its `run` or its `words`, or not an
  object, is none, never the thread with it. None while the conversation serves a `failed` (a null
  one is none).
- `components` must be a list. Of its cards, two are kept, and one it can't read is left out: an
  `ask_coach` card with words (`AskCoachCard`), and the loop card (`LoopCard`): a `confirm` with
  `loop`, an id `tafs-loop-…`, and at least one answer with both a label and a value. A taf's
  other cards aren't drawn in its chat, as on the iPad.

The thread is read when the Chat tab first shows. After that, plain reads are the fallback when
nothing streams (`followChat`; kiff/tafs `docs/scale.md`, `tafs-core/src/follow.rs`). While the taf
owes an answer (the owner's message is the thread's last) or works, the thread is read 2.5 s after
the owner wrote, then further apart while it doesn't change (5, 10, then 30 s; back to 2.5 s once it
does), each wait a random ±20%, for two minutes after each message of the owner's. An answer that
streams reads the thread itself, so nothing else is read meanwhile. Nothing is read while the window
is minimised or suspended, and it's read at once when it's seen again, whatever it owed: from another
tab of the page too. One read at a time, and none once the pane is gone.
A taf also says things nobody asked for just then, a list at its hour or after Run now. So a chat that
stands open is read again when Home's `last_run` of its taf has moved, and every five minutes, ±20%, though
nothing is awaited (`follow::QUIET`, as Windows').
What the chat holds (the thread, what was sent and not sent, the stop) is kept for each taf while the
app runs, and signing out forgets it, with the box's words.

## What's sent

All at tafs cloud, as the session, unsigned; a 401 on any of them signs this computer out.

**One message, one id** (`client_message_id`, kiff/tafs `docs/api.md`): each message composed here,
in a taf's chat and in Coach, gets its own v4 UUID. It goes on the stream, on the plain send that
takes its place when the stream fails (the same body), and on a steer. A Not sent row keeps it only
where tafs cloud may have taken the message: nothing answered (a dropped connection), a 408, a 5xx,
or a 2xx whose answer couldn't be read. Retry then goes under the same id, and tafs cloud answers a
repeat with the run it already started, never a second one. After any other answer (a 409, a 400, a
429), Retry is a new message with a new id (`retry_keeps_id`). Edit and a new message get a new id. An improvement's first
message (`/improve`) and a trial's chat send none, as on Windows. A 409 `dedup_key_conflict` is Not
sent with `error.sent_with_other_text`. The rules are `tafs-core/src/coach_send.rs` ›
`new_message_id`, `message_body`, `steer_body`, with tests in both chats.

- **A message** (`deliverChat`): `POST /v1/tafs/{id}/messages` with `{"text"}` alone: the taf's live
  chat (`ChatTarget.live`). Trimmed, at most 2,000 characters ("That's longer than 2000 characters…"
  above the box, the words left in it), one at a time. It shows at once, faded, stamped no earlier
  than the thread's latest, until tafs cloud's copy takes its place, by the id the send answered, else
  by its words (`SentMessages.merge`). The taf is then awaited (the dots, and Stop) until tafs cloud
  says it's at work or it answers, two minutes at most, and the thread is read again.
- **While the taf works**, Send writes to its run: `POST /v1/tafs/{id}/steer` with `{"run", "text",
  "hold": true}`. Taken, it shows under the thread with "Rae reads this at its next step" ("…when it
  carries on" while the run waits); kept, tafs cloud's held message shows with "Waits until it's done,
  then goes as your next message". `held_full` says tafs cloud's error above the box and leaves the
  words in it. With no run yet (the first message still on its way), the words stay in the box.
- **Stop** (Send's place while the taf works and the box is empty; Ctrl+.): `POST /v1/tafs/{id}/stop`
  with the session at work, else the thread's latest. Over here at once: Stop and the dots go, though
  tafs cloud may say it works until its next step. Stopped needs no line; "It didn't stop: …" when it
  didn't.
- **Refused:** 429 without tafs cloud's words keeps the message as Not sent with "That's a lot of
  messages in a few minutes. Give Rae a moment, then try again.", gone once a message goes through;
  `ai_consent_required` puts the AI-data consent's screen up and the words go back in the box; a
  credits code says tafs cloud's words above the box and the words go back; anything else keeps the
  message as **Not sent** with tafs cloud's words, Edit (back in the box) and Retry.
- **Refused for a halt** (`halted: "taf"` or `"account"`): "Not sent · " and tafs cloud's words, then,
  where the iPad offers Resume, why this computer can't (`ApprovalGate`'s line): resuming is signed,
  so it's done on the phone. Retry sends it again once it's resumed. An older tafs cloud's halt, known
  by its words, says "Rae is halted" and "Nothing reaches it until you resume it…", with the same
  line.
- **What a run never read:** tafs cloud's `steering.not_sent`, and what a run that's over listed
  unread ("You stopped it before it read this.", "It wasn't read before the work ended."), each shown
  once as Not sent. A Retry kept again still owes it. One that Retry sent, Edit or Delete took
  stays taken across launches (`settledKey`): its hash (the run, when it was written and its
  words, SHA-256) is kept in the person's config folder, never its words, 500 at most, the oldest
  dropped first. One only shown isn't kept, so a restart shows it again, as the iPad's.
- **An owner's message's menu** (a right click or a long press): Send again, Edit and send, Copy.
  A message not sent has its own: Copy, and Delete, which takes it out of the thread unsent
  (`discardUnsentChat`).
- `--chat <answer.json>` (with `--home`) draws a chat from a file: nothing is read or sent.

- **The answer as it's written** (`openStream`, `followChatStream`): a message goes streamed first,
  `POST /v1/tafs/{id}/messages/stream` to tafs cloud's stream host, as Coach's does
  ([coach.md](coach.md)), and plainly when the stream can't open; a trial's chat sends plainly. While
  it streams, the taf's words show as they come, each part up to a tool call kept as it was
  written (once: words the thread already holds show there), with `LiveWork` just before the
  first of them: the live line and the steps done. The words being written now show at an even
  pace, not in the bursts they arrive in, catching up within a few frames, and whatever they're in
  the middle of is closed so no Markdown symbol shows on the way: an open bold or code, a link
  whose address isn't in yet (its words). With animations off, all of it at once (`SteadyMarkdown`,
  `chat::steady_answer_words`, `coach_lines::healed`; Coach's answer streams the same way). A
  message the run took, or a run that said
  something, is read from the thread. At its end the thread is read, then the live answer goes.
  Stopped at its own cap, the chat says why. A run that ended with `ERROR` says what went through
  before it stopped (`failedWords`, in tafs cloud's words when it gave some), each call with what
  it moved where the Record has it (", €150.00", by KIFF's key for the call), with Retry, which
  sends its message again. Stop stops the streamed message's own chat first.
- **A link in an answer** (`PageLinks`, `ChatLinks`, `PageLinkGuard`; `tafs-core/chat_links.rs`,
  `chat::follow`): its words are a link; nothing opens it but this. One that isn't a clean `https`
  address, has a user or password in it, hides a code point in its host, or goes to tafs itself
  (the `tafs` scheme, or kiff.dev, tafs cloud, its stream or planque, subdomains included, compared
  as a browser resolves the host) says "This link won't open" with Cancel alone
  (`chat.link_blocked_body`, `chat.link_blocked_self_body`). A clean one in a taf's answer always
  asks "Open this link?", from a page the taf read (tafs cloud's `page_turn`) with
  `chat.link_confirm_body_taf`, else `chat.link_confirm_body_plain`; in Coach's answer it asks
  from a page Coach read or while the answer is still being written, and otherwise opens at once.
  The dialog names the site the link really goes to on its own line first (its registrable part),
  then the whole address as it opens, both isolated left to right; the host reads as the shared
  host table rules (`vectors/link-hosts.json`): every label in one script as its letters with the
  punycode after the address, a label mixing scripts, in a script not listed or that doesn't decode
  as punycode alone, an ASCII host as it is. What opens is checked again just before. A bare `https://` address outside code is a
  link too (`chat_links::bare`, the iPad's `ChatLinks.bare`): up to a space, an angle bracket, a
  quote, a backtick or a bracket, the sentence's own punctuation after it left out. Its words are
  the address shown readable (`chat_links::readable`, the iPad's `ChatLinks.shown`): the host
  first without "www.", the path decoded without its last slash, a query as "?…", no direction
  mark, and at most 64 characters as a reader counts them (an accented letter written with a
  combining mark is one); a character with a hidden code point in it, such as a joined emoji's
  joiner, is left out whole, as the iPad's filter does. What the dialog names and what opens is the
  address as written, through the same steps. Bold or italic around it stays outside it, read
  first as the iPad reads its Markdown. While an answer is revealed, an address the reveal is in
  the middle of stays text until all of it shows (`coach_lines::revealed_markup`), so part of it
  never opens another address. A written link's words that read as another site's host or
  address get the real site after them, in brackets, part of the link and styled as the words
  start (`[otto.de](https://evil.example/otto)` reads "otto.de (evil.example)"); words that are its
  own host or address show it readable; other words are as written (`chat_links::link_words`, the
  iPad's `ChatLinks.linked`).
- **A run picked back up** (`resumeChat`): when the chat opens, and at each read after, a run
  tafs cloud says is at work while nothing here follows it (the owner left the chat or the app and
  came back) is followed from its first step, `GET /v1/tafs/{id}/runs/{run}/stream?after=0` at the
  stream host, the second of the two routes the session may take there. Once per run: one whose
  stream can't open is left to the reads; never one the owner stopped, while a message is on its
  way, or in a trial's chat. Its answer sits under the owner's last message, which Retry sends
  again should the run fail.

## What's drawn

- **The pin** (`pinNext`, `pinned`, `PinnedTurn`; `tafs-core/src/pin.rs`, shared with Coach): a
  message sent goes to the top of the thread at once and stays there while the taf works and its
  answer grows below it, the work block under it and the words under that. The room under it is
  the view less its turn, so nothing moves as the answer grows; it stays once the run ends, until
  the next message is pinned. What's pinned is the message just sent, matched by its words
  (`matchesSent`) among what's new since Send: never a reply that came first, nor an older copy of
  the same words. When tafs cloud's copy takes its place under another id, the pin moves to it
  without the view moving (the 859 test); gone with no copy, the view goes to the latest. One
  written to the run and one tafs cloud holds are pinned the same way. A message that couldn't go
  lets the pin go, and the chat goes to its end, as Android's does (the iPad is to follow). The
  owner scrolling (wheel, touchpad, the scrollbar) hands the view back; ↓ lets the pin go and
  follows again. `tools/pin-check.sh` checks it in the window, as the iPad's `ChatPinUITests`:
  at the top within a second of Send, still there while it works (the work block under it) and
  writes, and unmoved when the stored copy replaces it.

In the iPad's order, in a column at most 720 wide:

- **The empty chat:** "Ask Rae what it did, or tell it what to do differently…".
- **The thread** by time, each item once (`chatItems`), with a header where a day starts and the
  time each message was sent under it ([When each message was sent](#when-each-message-was-sent)):
  - a run's kickoff as a small note, "Run started 08:00 · …", two lines at most;
  - the owner's words on the right, on the brand sweep, with "Answered the card above" under words
    that answered a card; a message by a door with its stamp above it ("BY EMAIL · ana@…"), and no
    menu;
  - what the taf did before writing its words, folded under them as "Worked for 12 s ›"
    (`WorkSummary`, `WorkLog`), which opens its steps (`StepList`): each in the taf's words ("Reading
    its notes", "Checking what waits for you", and a connected tool by the title its connection
    gives it, "Asking KIFF: Reading List payments (charges)…" (`toolTitle`, from planque's grants,
    read once when the chat opens with this computer's device key, `chrome::tool_titles`), else
    "Asking KIFF to run …" with the tool's name in KIFF in words), tries of one step
    after a failed one as one row ("2 tries"), a failed step left out once something worked, a step
    not made "not made · read first";
  - the taf's words full width, its Markdown as formatting, with tafs cloud's lines around them:
    where the run's result went above (`delivered`), what it counted under (`counted`), each 13 soft
    as written; a door's answer with how it went back under it ("↩ SENT BACK BY EMAIL · SAME
    THREAD", red when it wasn't); a connection refused, never folded (`RefusedLines`): tafs cloud's
    words in the failure colour, then why and what next;
  - **its held calls,** as Needs you draws them, placed after the words of the turn that asks for
    them (`heldAfterItsWords`), and waiting for those words at most 45 s after they were held
    (`withheldUntilWords`);
  - **a setting it hands to Coach** (`AskCoachCardView`): its words, and Ask Coach for someone who
    may use Coach and manages the taf, which opens Coach on this taf with the card's words in the
    box, nothing sent (`askCoachAbout`, [Coach on a taf](coach.md));
  - **the loop card** (`LoopCardView`), at its time: a run that read page after page of one list
    asks whether to read on. Its title ("Still reading"), its line and its answers (Read on, the
    first one, primary; Stop here) are tafs cloud's words as sent. A tap sends the answer's value
    (`tafs_loop_continue`, `tafs_loop_summarise`) once, to the taf's own route,
    `POST /v1/tafs/{id}/components/{component}/answer` with the card's chat, unsigned as the session
    (`answerLoopCard`). The card's answers go off at once. Taken, the taf reads as at work, the
    thread is read again, and the run that waited is followed to its end, even if it was followed
    before the pause. A card that no longer waits (409) is read again; anything else says "Still
    reading didn't go through." with why above the box, and the answers come back. Once the
    thread says it was answered, it shows tafs cloud's words for how, and no answers.
  - **the taf's own question** (`AskOwnerCard`, kiff/agents' `ask_owner`, tafs `docs/chat.md` "A
    taf's question"), at its time, on the panel with an amber edge: its title and words, then one
    outlined button per choice in the taf's own labels (a choice with no label or no value is no
    button). A choice sends its value once to the taf's own route with the question's own chat,
    which kiff/agents takes it only from: with no chat, nothing goes (`answer_question`). Then as
    the loop card: the choices go off at once; taken, the run is followed again; a 409 reads the
    thread again; anything else says why above the box. With no choices it's the question alone: a
    message typed in this chat answers it. Answered, it shows kiff/agents' words for the answer and
    no buttons. It's words, never an approval: nothing is signed. tafs cloud turns it on with
    `TAFS_ASK_OWNER`, once every app draws it and Needs you's row ([needs-you.md](needs-you.md#a-tafs-question)).
- Then the messages not sent, the dots while the taf works, what was written to its run and not
  read yet, why the latest run stopped at a cap ("Rae stopped: this task would cost more than its
  limit…", on the amber at 10%, `capWords`: `cost_cap`, `turn_cap`, `max_token`, `refused`) once
  nothing is at work, how a silent run ended, and what tafs cloud holds to go next.
- **How a silent run ended** (tafs docs/chat.md, "Stop, caps and failures"): a run that ended done
  with no answer while a call wasn't sent or its outcome isn't known. tafs cloud's `words` as they
  are (Activity's line for that run), in the dim colour, selectable, with nothing to press
  (`chat.ended`). Not beside a run that failed part-way here, nor while the taf is at work, a
  message is sending or the owner just wrote, or an answer streams.
- **Where it opens, and ↓:** opened, the chat lands on the taf's latest held call (`chatWaiting`), in
  the middle, unless it's among the last three items, which the newest shows; else at the newest.
  It follows what arrives while its newest is in view. Read back, ↓ over its foot goes to the
  newest, with the amber dot when something arrived below. While the held call is out of view, the
  Needs you pill names it ("Needs you · " and its summary) and shows it (`NeedsYouPill`).
- **After a call:** End call, Esc, or a call that ends by itself brings back the chat at its newest,
  following, even if it was read back before Talk, as Android and the iPhone land. A message pinned
  before the call lets go, and one sent just before it doesn't take the top when it comes
  (`Pin::call_ended`). The thread is read again from tafs cloud then, so what the call sent and the
  taf's answer are there at once (`end_call`).
- **A locked screen ends the call,** as on the Mac and on Windows, on most Linux desktops: those
  that say so on D-Bus. While a call starts or is open, the app listens to logind on the system bus
  (this session's object, from `GetSession("auto")`: its `Lock`, and `LockedHint` or `Active`
  changing; and `PrepareForSleep` on its manager) and to the desktop's screen saver on the session bus
  (`ActiveChanged` from the freedesktop, GNOME, Cinnamon or MATE one), each heard only from its own
  name. A lock, the lock hint set, the session no longer the active one on its seat, the screen
  saver on, or the computer going to sleep ends the call as End call does: `hangup` sent, no audio
  after it, the socket, microphone and speaker closed, the screen gone
  (`tafs_core::call_lock::ends`, `call_lock::watch`). The watch starts with the start, before
  tafs cloud is asked: a start that answers after a lock opens nothing, no microphone. Unlocking
  starts nothing; a new call is a new tap on Talk. The watch goes with the call. A desktop that
  says none of this keeps the call.
  - **The window put away or minimised ends it too,** as on the Mac and on Windows
    (`tafs_core::call_lock::out_of_view`, `Watch::window`): the watch hears the window's `visible`
    and its surface's `state`. During the start, the answer reads the window again and opens
    nothing if it's out of view. Behind another app, on another workspace, or made small in the
    app, the call goes on.
- **A call's turns:** a taf's own chat asks for them (`?spoken_turns=1`, `taf_chat::conversation_path`),
  the person's (`from: owner, spoken: true`) and the voice's (`from: voice`), and reads them as said
  in the call (`From::OwnerSpoken`, `From::Voice`), never as typed and never as the taf's. The
  person's are drawn in their own bubble, the voice's full width under "The voice"
  (`voice.turn.voice`), never the taf's name, and each under "Said in a call"
  (`voice.turn.said_in_call`), as plain text with no link, menu, report or pin (`Line::Said`,
  `chat::said`). Nothing reads one as the owner's last message or the taf's answer: one never
  starts or ends the wait for an answer (`awaiting_reply`), never answers a card, never takes a
  message on its way's place, and is never a run's start. Coach never asks for them, and leaves
  out a turn marked spoken (`coach::messages`).
- **A sender this build doesn't know:** a message whose `from` is none of `owner`, `taf` and, in a
  taf's own chat, `voice`, is left out of the thread, never drawn as the taf's, and never fails the
  read. A message with no `from`, or one that isn't words, still fails it.
- **This build, to tafs cloud:** every request to tafs cloud and to its stream host, reads
  included, carries `X-Tafs-App: linux/<version>` (`app_build`, three numbers from Cargo), so tafs
  cloud serves only what this build can show. Nothing else gets it: not KIFF, GitHub or storage.
  Every agent the app makes comes from `app_build::builder` or `app_build::builder_to_our_hosts`,
  whose middleware adds it once.
- **The trace on each request:** an agent for KIFF and tafs cloud (`builder_to_our_hosts`) puts a
  fresh W3C `traceparent` (`tafs_core::trace`: `00`, a new 32-hex trace id and 16-hex parent id from
  the system's secure random, flags `01`) on each request to KIFF's API and tafs cloud's two hosts,
  over https, and to no other host. It replaces any `traceparent` set before, and only this
  middleware makes or sets one; no code sets `tracestate` or `baggage` (a test reads every source
  file for them). ureq keeps a request's headers on a redirect, so that agent follows none, and an agent for
  anywhere else (GitHub's releases) carries no trace. It's never logged, and never in a link.
- **A call's zone and its microphone's counts:** a call's start carries this computer's IANA zone
  (`time_zone` in its body, `voice::start_body`), and every send to tafs cloud and every stream
  carry it as `X-Time-Zone` (`kiff::cloud_send`, `kiff::cloud_stream`), as the phones send it, so a
  call and a taf's answer say their dates and times in this computer's zone, not UTC; a read
  carries none (Coach's above). While a call is open, every 5 s, the socket sends `{type: mic}` with
  the counts so far, whole numbers only (`voice_socket::mic`): the microphone's buffers, the ones
  that were whole PCM and their bytes, the loudest sample, the audio sent, and the capture's mono at
  24 kHz with no voice processing (`processed` 0), and the taf's voice: frames the speaker wrote
  (`played`) and frames it didn't (`play_dropped`: no speaker, a write that failed, or the call
  already over), so the relay's end says whether the taf was heard here. No audio and no words are
  in it. A call's start waits at most 15 s for tafs cloud (`voice::START_WITHIN`,
  `kiff::cloud_send_within`), as the iPhone's: one sent over a line that dropped says why then, and
  Talk can be tapped again.
- **Talk's face** is the Calling mascot, the one the call shows, whatever the taf's state
  (`mascot_motion::TALK_BUTTON_FACE`), with no rings (`Mascot::without_rings`): what the design
  draws for the button, and nothing more. The taf's state stays on its row.
- **The mascot's motion** under `simple`, every app's default, is the state's own still floating
  and breathing (tafs `vectors/mascot-motion.json`'s `all.float` and `all.breathe`, the float's
  height by its drawn size), every frame the screen draws: Idle three times (12 s), then it rests;
  Calling, Working and Needs you while they last; Success bounces once (0.7 s, a small overshoot)
  and rests. Only under `rich` does the body move: the state's body still
  (`docs/brand/mascot/body/`, no floating pieces) moved, scaled and turned clockwise about its
  pivot (`mascot_motion::pose`, tafs's `scripts/mascot_body.py`, held to the file's samples), Idle
  resting after three breaths (9.6 s) and Success after its one 2 s jump.
  `mascot_motion::simple_never_draws_the_body_and_rich_does` holds the line between them.
  Calling's rings, Working's dots and Needs you's glow stay round it under either. With the
  desktop's animations off, or tafs cloud's `still`, it's the whole still, unmoved. It moves only
  on screen.
- **Talk's room**: the thread keeps Talk's height and a gap under its last line while Talk shows
  (`talk_state`), inside what it scrolls, so its newest ends above Talk. The room comes once the
  voice read is in, after the chat landed at its newest: a thread that follows goes back to its
  foot then (`Jump::keep_following`), once the layout that grew it is done, and a pinned message
  keeps its place. The screenshots' `taf-chat-talk-long` shows it: a thread longer than the window,
  opened at its newest under Talk.
- **The call made small** (`design/voice-f-mockup`, "During the call, made small"): the chevron at
  the top of the call screen, on the start side of the taf's name (`voice.call.minimize`, drawn
  only with its line), puts the screen aside and lays the call bar over the chat (`voice_bar`):
  the mascot, the status as on the call screen, the call's time (`voice_socket::call_time`), Mute
  and End call. The bar itself is one button, "Open the call with Rae" (`voice.call.bar_label`),
  and opens the same call's screen again (`open_full`). Each time the call changes sides
  (`voice_socket::turn_ended`), the chat under it is read again, so whole turns land as they're
  said. Talk is hidden while a call is on, the screen's or the bar's. Typing stays on: a typed line
  goes as a typed message. There's no dictation mic here to turn off (see "No mic").
- **Mute** (the bar's mic, `voice.call.mute`; **Unmute** when muted, a struck mic in a light
  circle): each frame the microphone hears goes to the relay as silence of the same length
  (`voice_socket::silence`, `Link::set_muted`), so the voice hears nothing and the call keeps its
  pace; the status reads **Muted** (`voice.call.muted`) until Unmute on the bar, and **Muted ·
  the taf can't hear you** (`voice.call.muted_cant_hear`) on the call screen. A mute tapped before
  the socket opened holds once it does.
- **Mute, End call and Audio** under the call screen, three round buttons with their names under
  them, in the iPhone's order (`voice_call::control`). Mute is the bar's, one state: muted, it
  reads **Muted** in a light circle, and a screen reader hears **Unmute**. Once the call is over
  the buttons go. Screenshots: `taf-talk-call`, `taf-talk-call-muted`.
- **Audio** (`voice.call.audio`, `tafs_core::call_outputs`) is named for the output the voice
  plays on: the one picked, else the audio server's default, by the name the system shows
  (made visible: no direction characters, controls as spaces), and Audio when that shows nothing.
  Its icon is the output's: headphones when the sink's active port, form factor or icon says
  headphones or a headset, else the speakers (the iPhone draws its route's symbol).
  The outputs are the audio server's sinks (`pactl list sinks` and `pactl info`, in the C locale),
  read when the screen opens and every 2 s while it's up; the server's own no-device sink is
  never offered. A read that fails, takes longer than 1.5 s (`pactl` is stopped then) or lists no
  output is no read, and nothing changes on it: it isn't evidence that the output picked went
  away, so one bad read never moves a headset call to the speakers. A tap does nothing before they're read, as Android's; with one output it shows
  `voice.call.only_output_headphones` under the buttons for 4 s, read out (headphones, never
  AirPods, as Android's line); with more, a list of them, the one
  in use marked. A pick reopens the call's speaker on that sink (`Link::use_output`,
  `Audio::speaker_on`); the voice queued carries on there, and an output that can't open leaves
  the call where it was. The output picked going away takes the call back to the default: a
  write that fails tries the default once, and a read that lists other outputs without it drops
  the pick. Without `pactl`,
  Audio stays Audio and its tap does nothing.
- **The voice's note** on the call screen is drawn under its label, "The voice's note · not sent
  to your taf" (`voice.call.note_label`), upright, then the note in italics (`note_markup`).
- **The box:** "Message Rae", or "Write the next message" while it works; Send on the brand sweep, its
  label "Send to Rae while it works" then; Stop in the ink. Ctrl+Enter sends.

## When each message was sent

As every other app draws it (kiff/tafs `docs/chat.md`, "When each message was sent"; the iPad's
`ChatTime`, Windows' `ChatViews.DayHeader` and `SentTime`), in a taf's chat and Coach's alike
(`tafs-core/chat_time.rs`, drawn by `chat::day` and `chat::with_sent_time`):

- **A header where a day starts,** over the thread's first item and the first of each later day,
  a card or a result as a message: **Today** (`calendar.today`), **Yesterday**
  (`chat.day.yesterday`), else the date with its weekday in the language's own order (CLDR's
  `MDE`, "Wed, Nov 18", "mer. 18 nov."), with the year (`YMDE`) when it isn't this one. Days are
  the account's zone, so 23:50 then 00:10 starts a day, twenty minutes apart. It replaces the time
  drawn where parts were an hour or more apart (the iPad's old `gapTime`).
- **Under each message, its time, small:** the person's under their words at their side, the
  taf's or Coach's under its own; none on an answer still being written, and a run's start keeps
  its own note, whose time follows the same clock.
- **This computer's clock:** 12 or 24 hours as GNOME's Date & Time sets it (`clock-format` in
  `org.gnome.desktop.interface`), read when the app starts and each time it changes; a desktop
  without that setting keeps 24 hours, and so does a screenshot. The time is in the app's
  language, from CLDR ("2:05 PM", "下午2:05", "১৪:০৫").
- **Not yet:** the app's other times of day ("next run at", "halted since") still read 24 hours;
  they move to the same clock with the calendar's hours.

`a_chat_s_days_and_times_read_in_every_language` checks every shipped language: Today,
Yesterday, a date with and without its year, and the two clocks apart.

## No mic

The iPad's mic dictates on the device only (`requiresOnDeviceRecognition`), and a Linux desktop
has no on-device speech recognition, so there's no mic here; nothing of tafs sends a voice off the
device.

## Files

Attaching photos and files (`AttachViews.swift`, `tafs-core/attach.rs`, app `attach.rs`), in a
taf's chat and in Coach's alike:

- **The paperclip** at the start of the box: Choose photos, or Choose file, with this computer's
  file chooser. There's no camera to take a photo with. It holds five files a message
  (`FilePrep.perMessage`), and says so when it's full.
- **Each file is made ready as the iPad makes it** (`FilePrep`). A photo is redrawn as a JPEG on
  white, its long edge at most 2,576 px, so nothing but its pixels goes. Any other kind tafs takes
  (PDF, text, CSV, Markdown, Word, Excel) is checked against its limit before it's read (10 MB a
  photo, 25 MB a PDF, 2 MB the rest); one over it, or of a kind tafs doesn't take, says why in the
  tray and isn't added.
- **Up as soon as it's picked**: declared to tafs cloud as the session (`POST
  /v1/tafs/{id}/attachments`, its kind, name, size and SHA-256), whose answer says where its bytes
  go. They go straight to that storage address, with only the headers tafs cloud gave: no
  session, HTTPS only, no credentials in the address, no redirect followed. Nothing is signed.
- **The tray** above the box (`FileTray`, `FileChip`): each file's icon or thumbnail, its name,
  and Uploading, Ready, or why it didn't go (in red), with its remove control. Send waits while a
  file is still going up ("Send once the files are up"); files ready to go make Send sendable with no
  words.
- **With the next message**, by their ids (`attachments`); a message the send didn't take puts its
  files back in the tray.
- **In the thread** (`MessageFiles`): a message's files under it at the end, each its icon and
  name. A message of files alone has no bubble. A tap asks tafs cloud for that file (`GET
  /v1/tafs/{id}/attachments/{file}`, only the person's own), reads its bytes from the storage
  address it answers (HTTPS only, at most 25 MB), saves them in this app's cache
  (`~/.cache/tafs/opened/{id}/`) under the file's name with the extension of its kind, so the
  desktop never takes it for a program, and opens it with the desktop's app for it, as the iPad's
  Quick Look. One that can't be opened says why in the tray.

`--attach crates/tafs-app/fixtures/attach-tray.json` (synthetic) fills the tray as a screenshot
draws it: CI's `taf-chat-attach` and `coach-attach`. `taf-chat.json` sends one message with a
photo.

## Reporting an answer

Each of the taf's answers that tafs cloud has an id for (`canReport`: never the owner's words, a
kickoff, or one on its way) has a menu, on a right click or a long press, with **Report this answer**
(`reportable`). Coach's answers have the same ([coach.md](coach.md)). It opens a sheet
(`ReportAnswerSheet`, `crates/tafs-app/src/report_sheet.rs`, `tafs-core/src/report.rs`): Cancel,
"Report this answer", Send; "What's wrong with it?" and the four reasons (Offensive, Harmful, Wrong,
Other), the one chosen checked in the amber; "Add a note (optional)", with "A note is at most 1,000
characters." under one longer; "A person at KIFF reads your report, with the answer as it was
written." Send is there once a reason is chosen and the note fits, and sends, as the session,
unsigned, `POST /v1/tafs/{id}/messages/{message}/report` with `{"reason", "note"?, "session"}`: the
note trimmed and left out when blank, the answer's chat as `session` (Coach's by Coach's taf). The
answer, `{"report": {"id", "at", "new"}}`, is read as strictly as the iPad's `AnswerReport`. Sent, the
sheet says "Thanks. Someone at KIFF will read your report.", or "You've already reported this
answer." when `new` is false, with Done. Not sent, it says "Not sent: " and why, and stays open to send
again: tafs cloud's words when its refusal has them, "This answer isn't on tafs cloud any more." for a
404, else "It didn't reach KIFF. Try again.". `--report` (with `--chat`) opens it over the chat's last
answer that can be reported; its Send sends nothing.

## A held call in a streamed answer

As the iPad's `streamingItems`, `anchorHeld` and `placed` (kiff/tafs#206):

- **While it streams,** a call KIFF holds shows in the answer where it was made, after the words
  before it and those that ask for it, not by the time KIFF held it. It's known by KIFF's decision
  id, which the stream's `held` names, against the cards' (`heldKeys`).
- **KIFF is read again for this taf** (its `refresh`) when a call is held and when the stream ends,
  so the card is there without the window being drawn again: its pin and scroll stay.
- **Home is read again too** (`refresh`), when a call is held and when a stream ends, in a taf's
  chat and in Coach: the sidebar's rows, Needs you's count and NEEDS YOU are drawn anew in place,
  what's chosen stays chosen, and the chat beside it isn't drawn again; every page opened next has
  what was read (`shell.rs` › `home_read`, `main.rs` › `reread_home`).
- **Once the answer is recorded,** each held call stays after the recorded words it came after, or
  after the owner's message when it came first (`anchors`, kept while the app runs).
- **Answered,** its card becomes what became of it, in the same row (both are keyed by its Record
  line's id, `heldKey`: `recordID(proposalID ?? kiffID)`): in the answer where it was made while
  that answer streams, else by when it was answered.
- The rules are `tafs-core/src/taf_chat.rs` › `items_of`, `placed`, `anchor_held`, with tests.

## What it's handling

As the design of record's running list (kiff/tafs `contracts/taf-handling.json` at the pin): one
line above a tafs cloud taf's thread, in tafs cloud's words whole (the thread's `handling_count`,
"Handling 11 · 2 need you"), with an amber mark only while something needs the owner
(`tafs-core/src/taf_chat.rs` `HandlingCount`, `crates/tafs-app/src/running_list.rs`). The app joins
no words and applies no plural or zero rule of its own. No line with nothing open, or in a trial.

- **A click opens the whole list in the thread's place,** with Back and no box under it
  (`GET /v1/tafs/{id}/handling` as the session, `tafs-core/src/handling.rs`): tafs cloud's groups
  (Needs you, Today, This week, Earlier) in its order, each titled by it, so the app computes no
  day or week. Back shows the thread as it was, its error included.
- **Each row:** its title, a case "From {door}" and a run "A scheduled run"
  (`chat.handling.case_from`, `chat.handling.run`), then tafs cloud's line for it. A case with no
  door shows its line alone. A row whose target this build can't read isn't drawn, and the rest of
  the page still is.
- **Where a row opens** comes from its `open`: a case opens its thread on Activity; a run waiting on
  others opens that run's page on Activity; a run waiting on the owner (`needs_you`) opens Needs you,
  where its answer is, with the card of KIFF's hold brought into view when tafs cloud names it
  (`hold`), else at the top.
- **20 at a time:** the next page is read with tafs cloud's cursor as the list is scrolled near its
  end, with one quiet "Loading…" line. A page's rows join their group at its end, or a new group
  after it in tafs cloud's order. One row per item, the newest kept, so an item that moved shows
  once, where it is now. The list ends when a page names no next. A page that can't be read says
  why, with Try again, and keeps what was shown. A 401 signs out, as every tafs cloud read does.
- Tests: `handling.rs` (the page read leniently, each `open`, the titles, paging 20 then 20 joined
  once each in order) and `taf_chat` (the count and its line).
- `--handling <file>` with `--chat` draws the list from a file (the page as tafs cloud answers it,
  one page), and `--open-handling` opens it at once: `crates/tafs-app/fixtures/taf-handling.json`
  and `taf-chat-handling.json` (synthetic, shaped as kiff/tafs `contracts/taf-handling.json`), CI's
  `taf-chat-handling` (the line) and `taf-handling` (the list). Nothing is sent.

## A door's knocks

As the iPad's `.knock` items and `KnockCard` in TafChatView: where Home says tafs cloud offers doors
(`doors_offered`), someone who wrote through one of the taf's doors shows in its chat at the
knock's own time, so a reply newer than it comes after it (`Item::Knock`, `Line::Knock`); a door's
line about its day's messages shows there too, with OK. The card is the Activity's
([taf.md](taf.md#its-knocks)), eight lines of the message, with Do it, Pair and Ignore, unsigned,
as the session (`POST /v1/tafs/{id}/doors/knocks/{knock}`).

- One doors model for each taf (`doors(for:)`, `crates/tafs-app/src/doors.rs` › `shared`), shared
  by its chat, its Activity's knocks and its doors' screen: an answer in one shows in all.
- The doors are read when the chat is first read, and again each time its thread's messages change
  (`.task(id: chats[tafID]?.count)`); this computer has no push, so a new knock arrives when the
  thread's messages next change, or when the chat is opened again. A knock doesn't count as the taf's words for a held card waiting for them.
- A trial's chat has none. The rules are `tafs-core/src/taf_chat.rs` › `items_of`, with tests; the
  screenshot is `taf-chat-knocks` (`--doors crates/tafs-app/fixtures/taf-doors.json` with the
  chat's fixture).

## What became of its calls

As the iPad's `OutcomeLine` in a taf's chat (`chatItems`' outcomes, `outcomeText`, `outcomeTone`,
`outcomeMark`), from the Record (KIFF's activity, `GET /v1/me/activity?limit=100`, this taf's
lines): since the chat's first message, each call approved or refused, and each call the owner
approved that wasn't done, is on its way, or whose outcome is unknown, as one line with its mark.

- "Refund order 4410: approved by you, done" (green tick) when KIFF says the reader answered it
  (`answer.you`), else "…: approved, done"; "…: refused, not sent" (grey cross); "…: sent, waiting
  for the app" (amber clock); "…: outcome unknown" (amber question mark); "…: {why}" for one not
  done (red cross). This computer answers no held call, so there's no line of its own.
- It goes where it was answered (`answer.at`), between the taf asking and what it did next; with
  no answer's time, where its card was (`made_at`, else when KIFF recorded it), after the words
  that ask for it.
- The page opens with the Record as Home read it, with its held cards; KIFF's activity is read
  again here, with its held calls, when a call is held, when a stream ends, and when a run seen at
  work here is over (`loadChat`'s `refresh`). A read that fails changes nothing; a 401
  signs this computer out.
- The rules are `tafs-core/src/taf_chat.rs` › `outcomes`, `outcome_line`, `call_amounts`,
  `items_of`, with tests. The screenshot is `taf-chat-outcomes` (`--activity
  crates/tafs-app/fixtures/taf-chat-activity.json`, synthetic).

## The sample's chat

As the iPad's sample (`loadChat`'s hello, `loadSample`, `sampleReply`, `deliverChatOnce`'s sample
branch), each sample taf's page has its Chat, and nothing is read or sent
(`tafs-core/src/sample_chat.rs`, `ChatSource::Sample`):

- **It starts** with the taf's hello: "Hi, I'm Deploys. I'm on it: {what it's doing now}. Ask me
  what I did, or tell me what to do differently. I stay inside my Card either way." Support replies
  also has the owner's "How did this morning go?" and its answer. Its held call is there as its
  card, where it was held, and the chat is kept while the app runs (the iPad keeps none across
  launches either).
- **Each message is answered** from the taf's record, whatever it says: "Lately:" with its last
  three Record lines (or "Nothing done yet today."), then how many things wait on the owner in
  Needs you, then "(Sample reply. Signed in with KIFF, your taf answers for real.)". No word in a
  message is read for what it means: nothing typed pauses, resumes or asks for room. Pausing and
  resuming are its Setup's Pause and Resume.
- **The answer streams** as a run's does, at the iPad's pace (a beat is 0.35 s): what it's
  thinking, its notes read (`memory`), then its words, a twelfth of a beat each; then it's kept
  with what it worked on ("Worked for 2 s"). A second message while it writes stays in the box.
  There are no files, no Stop and no steering in the sample, as on the iPad.
- **Paused or carrying on**, from its Setup's Pause and Resume, shows at once on
  the sidebar's row ("Paused by you", "Back to work") and on the taf's page, whose state chip
  hears it (`taf_chat::on_sample_pause_seen`). The Overview already open shows it once drawn again.
- `--page taf-sample-chat` opens Support replies on its chat, CI's `taf-sample-chat`; a
  screenshot answers at once. `--page taf` stays on Activity, as the iPad's `-screen taf`.

## Not yet

Nothing: every branch is drawn and acts.

## Screenshots

`tools/screenshots.sh` saves `taf-chat` (`crates/tafs-app/fixtures/taf-chat.json`: a scheduled run's
report, a question and its answer, a setting handed to Coach, a message by email and its answer, a
connection refused, a message a stopped run never read, and the cost cap) and `taf-chat-working`
(`taf-chat-working.json`: at work, with Stop, the dots, a message the run hasn't read and one tafs
cloud holds), `taf-chat-stream` (`--chat-stream taf-chat-stream.txt`, a stream's `event:`/`data:`
lines taken after `taf-chat.json`'s thread: the answer's words so far, its step running and the one
done before) and `taf-report` (Report this answer over the chat). Both are synthetic, shaped as tafs cloud's `coach-conversation.json` and the iPad's
`TafsCloud.Thread`: there's no contract for a taf's own thread at the pin.
