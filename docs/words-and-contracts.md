# Words and contracts

Both come from kiff/tafs at the commit in `shared-pin.json`. `tools/sync.sh` puts them in
`shared/` (`shared/app/strings`, `shared/contracts`), never in git, with one of the iPad's own
samples (`ios/Tafs/Samples/connect-apps.json`, the reference set's Connect apps) and a shared test
vector: `vectors/api-door-endpoint.json`, an API door's endpoint and example, which every app's
tests read (`tests/at_the_pin.rs` › `an_api_doors_endpoint_keeps_the_shared_vector`: each exact
address shows exactly its endpoint, and each hostile one keeps tafs cloud's host over HTTPS, an
unreserved path, and no user, port, query or fragment).

`WordBook::load(root, language)` reads `app/strings/<language>/*.json`, the files the iPad's
`Words.swift` is generated from:

- `get(key, values)` fills `{name}` and `{name|possessive}` (English and German have a rule; the
  others keep the name), and `{name|this}`, or `{name|This}` to open a sentence: French "ce PC",
  "cet appareil" (`THIS` in kiff/tafs's `generate.py`; the others keep the name). A form it
  doesn't know is a missing value.
- `count(key, n, values)` picks the form the language gives `n` (Polish: one, few, many) and fills
  `{count}`.
- A missing key, or a value a line asks for and isn't given, is an error: no English fallback, no
  `{hole}` on screen.

`tests/at_the_pin.rs` checks every line the ported screens read, in all 43 languages, with the
values English has. It also fills every line at the pin, in every language, and fails if a `{`
is left, so a form this app doesn't read yet fails CI before the pin moves. A new key goes into kiff/tafs first, then the pin moves, in its own PR.

CI's `pin-drift` job (`tools/pin-drift.sh`) fails when the pin is more than 20 commits behind
kiff/tafs main, or when the first commit past it is more than 7 days old: the pin then moves to
main's commit in a PR of its own, unless the new pin's contracts or vectors need the app to change:
then the pin and that change are one PR, so main is never at a pin its own tests fail (kiff/tafs's
tax-ID table, whose `name: null` countries the app had to spare). Days are whole days, as the other
desktop apps count them, so 7 days and 23 hours still passes. A pin main doesn't hold (a branch's or
a pull request's head: the compare's `behind_by` above 0) fails whatever its distance, since it
isn't words anyone merged. The job first checks the rule's edges (21 commits, 8 days and a pin on
no main fail, 20 and 7 pass), then the read of saved compare answers (`tools/pin-drift.sh compare
FILE`): one with `behind_by` 1 fails, one 3 commits past and one at main pass. It runs on pull
requests and nightly, so a pin that falls behind turns red even
when nobody pushes, but not on a push to main.

## New lines and contracts

A line a screen needs goes into kiff/tafs's `app/strings` first, in every language, and the pin
moves; the app reads it with `get`, with no English of its own to fall back on. A contract goes
into kiff/tafs's `contracts/` first, and the tests read it from `shared/contracts/` at the pin.

App 1.2's lines came that way (kiff/tafs#2649): Choose a plan's labels (`plans.*`) and Get tafs
ready's (`ready.*`, on Home). A test checks that every one of them the screens read is at the pin
in every shipped language with English's values. One line of the batch isn't read:
`plans.buy_web` ("Buy on kiff.dev"), since Buy reads the pin's `billing.tier_on_web` ("Get {plan}
on kiff.dev") with the item's name, as on the Mac and Windows. KIFF's offering contracts
(`kiff-offering-*.json`) and tafs cloud's checklist contracts (`tafs-ready*.json`) are read at the
pin too, and so is the vector for buying from KIFF's offering (`vectors/offering-buy.json`): a
Buy is drawn only where its rule draws one (KIFF's `buy`, a `product`, not current; a plan also
not while another channel bills the account's plan, and never where it would replace one, since
kiff.dev doesn't change plans), and the tests walk its web cases.

## Languages

The app speaks every language tafs ships (`languages.json`'s `shipped`: 40, with pt-BR,
zh-Hant and sr-Latn; Arabic and Hebrew right to left), `words::SHIPPED`, the last six (ca, mk,
mn, ne, km, lo) from tafs#1710. Greek waits until tafs ships it.

- **A variant** (`variants`: pt-BR over pt) reads as its base's lines with its own on top, as
  `generate.py` builds it (`WordBook::load`).
- **Which one:** the first of the person's languages (`LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`)
  the app speaks, by its words' folder: `pt_BR` is pt-BR, `zh_TW` or `zh-Hant` is zh-Hant,
  Serbian only in Latin script (`sr_RS@latin`, `sr-Latn`), Simplified Chinese not at all
  (`language::words_language`). KIFF and kiff.dev know it by its
  code, pt and zh (`language::kiff_code`, as the iPad's `screenLanguages`).
- **Dates, weekdays, relative times, "and" lists, plural forms and numbers** come from CLDR,
  through ICU4X compiled into the app (`tafs-core/src/locale.rs`): the data the iPad's formatters
  read. Arabic writes Latin digits and the Gregorian calendar (`IOS_LOCALE`'s `nu-latn`); Thai
  counts years in the Buddhist era, and Nepali and Bengali write their own digits, as CLDR does. A
  count's `{count}` and the Card's calls figure are written that way too, grouped (`WordBook::number`,
  the iPad's `Words.number`): १२, ১২টি, 1,200. A time of day, wherever a line shows one ("answer by …",
  the next run, a version's byline, a memory note's line, a file's "in run"), is the chat's own stamp (`account_time::short_time` through
  `chat_time::time`, the iPad's `shortTime`): the language's digits and this computer's 12- or
  24-hour clock. Other figures a line fills (progress, versions, minutes)
  are written in Latin digits, as the iPad fills them. A plural form is kept to those
  `generate.py`'s `PLURALS` gives the language (Vietnamese has only `other`).
- **Ordinals and currency symbols** (`held::ordinal`, `money::symbol`) are ICU's
  digits-ordinal rules and standard symbols, written out: ICU4X has neither.
- **Terms and Privacy** open in the 38 languages kiff.dev serves them in, Traditional Chinese
  under `/zh/`, and pt-BR has its own lower-case `/pt-br/` pages (plain pt stays on `/pt/`); any other opens the English page
  and says so.

## Right to left

Arabic sets GTK's default direction to right to left before a widget is made, so every box,
list and row is mirrored, and the arrows take Adwaita's `-rtl` icons, as `chevron.forward` does on
the iPad. The dials and the drawn boards keep their screen angles (kiff/tafs
`docs/languages.md`, "Direction").

- **Which languages** are right to left comes from CLDR, not a list: `locale::right_to_left` asks
  ICU4X's `LocaleDirectionality` for the language's likely script, as the iPad reads
  `Locale.Language.characterDirection`. A language added later, or one written in another script
  (`uz-Arab`), takes its direction with nothing changed here; a tag that can't be read is left to
  right. Of the shipped languages, Arabic, Hebrew and Urdu are right to left
  (`every_shipped_language_keeps_its_direction`).
- **Each label's paragraph** takes the layout's direction, not its first letter's. Pango reads a
  paragraph's direction from its first strong letter, so under Arabic a line starting with "taf",
  "Card", a figure or tafs cloud's "1 taf ..." read left to right. Right to left, `widgets::text`,
  `one_line` and `eyebrow` start each paragraph that holds a character of bidi class R or AL with
  U+200F (`locale::in_layout`), now and whenever its text changes. The classes R and AL are kiff/tafs'
  `contracts/unicode/bidi-r-al.json` at the pin, compiled in (`locale::written_right_to_left`), so
  Linux answers as every app does, not as its ICU4X data's newer Unicode would; a test checks every
  code point against the table. Which way Pango will turn a paragraph is still read with ICU4X,
  as Pango reads its own data. The Arabic question mark and
  the tatweel count; Arabic-Indic digits don't. A direction mark (U+200E, U+200F, U+061C) never
  decides: the rule reads the paragraph without them. A paragraph it marks loses the marks it
  already opens with for its own U+200F; one it doesn't mark loses only U+200F and U+061C and keeps
  a U+200E, which holds figures alone ("10:30 – 11:00") in the order written. So
  "\u{200F}Refunds!" is drawn "Refunds!" (kiff/tafs `rtl-lines.json`, its `why` for each such
  case). A newline starts a paragraph (bidi
  class B, `locale::ends_paragraph`), and Pango reads each one's direction on its own, so a second
  Arabic paragraph that starts with "taf" is marked too. A paragraph with none (an English line, a
  name, "Coach") keeps its own direction. The mark is the app's own, added after tafs cloud's
  marks are taken out (`every_right_to_left_line_takes_the_layout_s_direction`, per paragraph).
- **Which side a line sits on** is the screen's language's, never the line's own letters
  (kiff/tafs `contracts/flows/rtl-lines.json`, `align`): `widgets::lay_out_for` sets the
  direction before any widget is made, and a line laid out at its start sits at the right in
  Arabic, Hebrew and Urdu, a site or a Latin name included. `tools/align-check.sh` draws each of
  the file's `align` lines with `widgets::text`, `one_line` and as a Coach answer in bold markup
  in the window, under a display, and reads the side of each drawn line from the pixels
  (`--align-check`), so a label of several paragraphs is read paragraph by paragraph. It also
  draws `tests/fixtures/align-paragraphs/rtl-lines.json`, a Latin paragraph then an Arabic one in
  `ar` and in `en`, until the pin takes those cases. Pango gives each paragraph its own
  direction from its first strong letter, and when that's the screen's other direction it swaps
  the label's alignment, so an Arabic line on an English screen would sit at the right:
  `widgets::at_layout_start` swaps it back, now and whenever the text changes, for every label
  `widgets::text`, `written` and `in_layout_direction` make. It reads the text as drawn, never
  markup, so a Coach answer opening with bold or a link is read by its words. A label centred or
  set at its end keeps its own alignment. A label has one alignment, so in a label of several
  paragraphs, `locale::on_one_side` turns each paragraph whose direction is the screen's other one
  to the screen's: the screen's mark, then an isolate in its own direction around its words
  (U+200F U+2066 ... U+2069 in Arabic, U+200E U+2067 ... U+2069 in English), so every paragraph
  sits on the screen's side and "Refunds!" keeps its "!" at its end. The first paragraph then
  decides for all, and one with no strong letter (figures alone) isn't swapped. Drawing a drawn
  line changes nothing, and a label given markup is read by its words.
  A case this app can't draw on its side yet would go in `align_check::GAPS`, with why; it's
  empty.
- **What a person wrote or will send** is drawn with `widgets::written`, in its own direction and
  never marked, so it reads as it will go: a knock's sender, subject and body, a case's messages,
  a held draft, and the held mail above Approve once (each field's value, the body, a file's
  label). The field names and flags stay in the layout's direction
  (`what_a_person_wrote_is_drawn_as_written`).

- **Each value** filled into a right-to-left line is put in a first-strong isolate (U+2068 …
  U+2069) with any direction character of its own taken out (`words::isolated`, the iPad's
  `Words.isolated`), so a name in Latin letters takes its own direction without turning the
  sentence around.
- **Captions** set monospaced and spaced out (the eyebrows, the Record's days, a Card's
  environment, the dial's kicker) take the plain face with no spacing when written in Hangul,
  kana, Han, Arabic, Devanagari, Bengali, Thai, Lao or Khmer (`words::ideographic`,
  `Eyebrow.ideographic`). So does every other monospaced line written in those scripts: a
  Card's face title, facts and rule summaries, Needs you's countdown and lines, and a chat's
  door stamp (`widgets::plain_if_ideographic`). Lines only ever in Latin letters (a code, a
  time, a link) stay monospaced.

## Served words

tafs cloud serves the apps' words for one language (`GET /v1/app/words?lang=`, no session; `shared/contracts/app-words.json`),
so a line can be fixed without a build. The app asks at its window's first activation and each time it is active again, at
most once an hour, with the kept version as `If-None-Match`; a 304 keeps the pack. A new pack is kept in
`$XDG_CACHE_HOME/tafs/words` and laid over the built-in lines at the next launch, before the window is made, never under a page
already shown. A screenshot draws the build's own lines.

Each served line is checked key by key against the build's (`served_words::check`, the patterns of the shared
`app/strings/served.py`): the key in the build, its placeholders token for token, its plural forms, and no hidden character,
markup, link, address or phone number the build's line lacks. A key the build's `held.json` holds is never taken, and a build with no `held.json`, or one that can't be read, takes no served line at all. A line that
fails keeps the build's line for that key alone. `shared/vectors/served-words.json` runs case by case in
`crates/tafs-core/tests/served_words.rs`.
