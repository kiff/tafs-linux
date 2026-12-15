# Plan & usage

The iPad's Plan & usage (`UsageView`), beside the sidebar: the account's balance, who bills the
plan and members' requests, then the credits its tafs used. Every line is tafs cloud's or KIFF's
words, as they write them, or the lines both apps share: the screen adds nothing but their order. The reads are `tafs-core/src/usage.rs`, tested there; the screen is
`crates/tafs-app/src/usage.rs`.

## The screen

It reads each time it opens: until then a panel with a spinner, at the screen's full width.

- **The balance** (`BalancePanel`), from `GET /v1/usage/balance`: tafs cloud's `words` (17
  semibold), a bar at `meter_pct` (green, amber when `warning`, red when `waiting`), the `detail`
  (14, soft) and the `warning` (14 semibold, in the state's colour). The panel's edge is red at
  50% while waiting, amber at 50% from the warning. When it couldn't be read, why, in red.
  Signed in with KIFF, tafs cloud's Raise offer (`raise.words`) goes under it, behind
  `ApprovalGate` as on the iPad. With this computer's security key, Raise opens the key's sheet,
  which shows the new limit and the one it's raised from; the key's touch and PIN come next,
  then the device key signs (`docs/approval.md` › Raise the limit and Decline). Raised, the
  balance is read again. Without a key, the can't-approve line is drawn in Raise's place, and
  nothing is sent. Raise the limit on a member's request works the same way.
- **KIFF's plan** (`GET /v1/me/usage` at KIFF), signed in with KIFF, in the iPad's order:
  - who bills it (`billingPanel`): "Billed by Apple", "Billed by Google Play", "Billed by KIFF"
    or "Managed by your company's agreement", none when no plan is billed; after a move from
    Solo in the App Store to Company, the line that Solo still renews with Apple until its long
    date. Manage and Cancel Solo open Apple's subscriptions page, which only an Apple device
    has: Linux shows the lines alone;
  - for someone without `billing.manage` (`askPanel`): their open request ("You asked an admin
    to raise the spend limit. An admin answers.") with Withdraw; else their last answer (raised,
    pack added, declined with its note, or ended with the period) and Ask an admin, where the
    plan lets them ask (a raise on Company, a pack on Solo while packs are on sale), in the
    primary style while the balance waits;
  - for someone who manages billing (`requestsPanel`): REQUESTS in the amber, each open request
    ("Someone asks to raise the spend limit.", "Someone asks for {pack}.") with its reason, Raise
    the limit where tafs cloud offers it, and Decline.

  When KIFF's read fails, why, once, in red, after the credits.

## Asking, withdrawing, answering

The iPad doesn't sign a member's asks, so they work here, at KIFF as the session:
- **Ask an admin** opens `AskAdminView`: Cancel, "Ask an admin", what asking does (for a raise or
  a pack), WHICH PACK on Solo (the packs on sale, the First month pack first while tafs cloud
  says it can be bought), WHY (OPTIONAL) with "What the credits are for", and Ask. Ask works once
  a pack is chosen where one is asked for, and says "Asking…" while it's sent.
  - It sends `POST /v1/me/pack-requests` with the reason (its first 500 characters, trimmed),
    and `kind: raise` or the pack's id.
  - Asked, the sheet closes and the screen reads again.
  - Not asked, "The request didn't go. {why}" in red in the sheet, and in the plan's message on
    the screen.
- **Withdraw** sends `POST /v1/me/pack-requests/{id}/withdraw`, then the screen reads again.
  When it fails, the plan's message says "The request wasn't withdrawn. {why}".

The plan's message (`planMessage`) is a panel after the balance, in the soft colour.

An admin's answers are signed by the device key, after the security key's touch and PIN for
each one (`docs/approval.md` › Raise the limit and Decline). Without a key, nothing is sent:
- **Raise the limit** on a member's raise request: the balance's Raise, from the limit tafs cloud
  offers raising. Raising answers every open request for one. Not raised, or without a key, the
  line goes in the plan's message's place.
- **Decline** opens `DeclineRequestView`: Cancel, "Decline", its question ("Decline the request
  to raise the spend limit?", "Decline the request for {pack}?"), NOTE (OPTIONAL) with "Why, for
  them", and Decline in red. Its tap signs the note as typed (`decline_act`). Declined, the sheet
  closes and the requests are read again. Not declined, the line goes above the button, where
  the iPad says why. Without a key, the line says this computer can't approve, and the sheet
  stays open.

Each send is an unsigned call (`tafs_core::signed::Unsigned`), which can't be one KIFF takes only
signed. A screenshot's account (`--usage`) sends nothing. `--page usage-ask` opens Ask an
admin's sheet (CI's `usage-ask`, the member's file), and `--page usage-decline` opens the first
request's Decline with Decline tapped (`usage-decline`).
- **Credits** (`CreditsPanel`), from `GET /v1/usage/credits`, unless the balance says
  `credits_panel: false` (no plan and no run lately): CREDITS, Last period and This period, then
  the period's `words` (17 semibold). Choosing Last period reads `?period=previous` the first
  time; until it's read a spinner, then its lines, why it couldn't be read, or "The last
  period's credits couldn't be read." Under the panel:
  - each taf that used credits, most first, as tafs cloud lists them. Signed in with KIFF, a
    taf's row opens its runs; the row for tafs removed since, and the sample's, don't;
  - Coach past its fair use, its own row;
  - Not counted, with each reason (14, soft);
  - the note (13, soft), last.
- **A taf's runs** (`TafCreditsView`), from `GET /v1/usage/credits/tafs/{id}` for the period
  shown: its name as the title and Plan & usage to go back, the taf's `words`, then its runs,
  newest first, each tafs cloud's words (semibold when counted, soft when not) and when it ended
  (in the account's time zone); More runs reads the next page (`after`) while there
  is one, none twice. When nothing could be read, why, and Try again. Each taf's runs are kept
  as last read while Plan & usage is open (`tafCredits`, by taf and period): opened again, they're
  read again, and where that read fails, what the last one gave stays, with why under its runs.
- **A run's own page** (`CreditsRunRow`): signed in with KIFF, a run tafs cloud says `opens`
  is a link, with a chevron, to the run's own page (`KnobRequestDetail`, [the taf's
  page](taf.md)), read as the session. Try the reply now is there for whoever manages the taf,
  and Ask Coach for someone who may use Coach and manages it (`offersAskCoach`), opening Coach as
  it was (`openCoach`). A run that doesn't open, and the screenshots' file, stay plain lines.

Pulled past its top (`.refreshable`: a touchpad's or a touch screen's pull, as GTK reports it),
or on Ctrl+R or F5 while the focus is in it, the screen reads again in place (`refreshUsage`): the balance, the credits and
KIFF's usage, and the period before once it was asked for. A taf's runs read their credits and
newest runs again the same way, and keep Try again while nothing is read, for a mouse. What was
read stays in sight meanwhile, and a pull while a read is on its way asks nothing more.

A read that fails keeps what was read before and says why: tafs cloud's own `words` when it
sends them, else "{what} couldn't be read: {why}". A tafs cloud without a read (404) shows
nothing for it. Each read goes to tafs cloud only, as the session (`may_send_to`).

The sample shows the iPad's sample balance (Solo, 48% used) and credits, both periods; its rows
don't open, and KIFF's panels aren't drawn. Signed out, or with `--home` (no session), the
screen is empty. `--page usage` opens it, as `usage.png`. `--usage <file>` with `--home` draws
it signed in with KIFF from a file of synthetic answers (`balance`, `credits`, `usage`,
`manages_billing`): `crates/tafs-app/fixtures/usage-kiff.json` (someone who manages billing) and
`usage-kiff-member.json` (a member), CI's `usage-kiff` and `usage-kiff-member`.

## Buying

The iPad sells credit packs and Solo in its store, where tafs cloud's balance offers them
(`buy`'s `packs` and `solo`), and approving a member's pack buys it there. Those flags are the
app stores'. kiff.dev sells Company, and Solo, its tiers and credit packs as KIFF's offering for
the web says (`GET /v1/offering?channel=web`). So a
computer says where to buy (`tafs-core/usage.rs` › `buying`), signed in with KIFF:

- **Under the balance**, where the iPad's Buy credits and Solo are: "Buy Solo or credits in the
  tafs app on your phone." (`billing.buy_on_phone`), then the web plan's link
  (`billing.team_on_web`, Company on kiff.dev), which opens `https://kiff.dev/dashboard/checkout` in the browser.
  KIFF signs the person in there.
- **On a member's pack request**, in Approve's place, while the balance offers packs: the same
  line.
- **Choose a plan**, signed in with KIFF as someone who manages billing, under the plan's
  billing line once KIFF's offering is read ("Change plan" when KIFF marks the account's plan): it opens the list below. Anyone else has no
  Choose a plan and no Buy: they ask an admin (`askPanel`), and Get tafs ready's
  Choose opens Plan & usage there, not the list.
- Nothing else is bought or sent from this computer.

## Choose a plan

The owner's single list, as on every app, from KIFF's offering for the web
(`tafs-core/src/offering.rs`, `usage.rs` › `plans_page`): `GET /v1/offering?channel=web` at KIFF
with the session and languages of KIFF's usage read, alongside it. Titled "Change plan" when KIFF
marks the account's plan, else "Choose a plan"; Plan & usage's one row reads the same. The read is
lenient: a read that fails, a refusal, an answer that isn't JSON, or one without `items` as a
list draws nothing and shows no error, and Choose a plan isn't offered; the app stores' flags
never stand in for it. An item whose kind isn't `plan` or `pack`, or whose id isn't in KIFF's
shape (`^[a-z0-9_-]{1,40}$` for a plan, `^[a-z0-9-]{1,40}$` for a pack), is left out. Every
figure is KIFF's as sent; the app computes none. KIFF's `country` is for display only and isn't
read; `who_key` is an id for its tests, and the who line is drawn as KIFF sends it. What each card
draws is kiff/tafs's `vectors/plan-cards.json`, walked case by case in the tests.

- **One column of full-width cards**, in KIFF's order: the plan's name, who it's for, then the
  price on one line with KIFF's `per_month` under it ("a month, VAT included" or "a month", as
  KIFF decides for the channel and the country, so the app holds no tax rule). No price is drawn
  without its period: an offering without `per_month` draws no price at all, and no plan Buy.
  No badge, bar, price per 1,000, featured outline, Compare or "Cancel anytime".
- **Buy**, one filled full-width button, the same on every card that has one: "Get {plan} on
  kiff.dev" (`billing.tier_on_web`, as on the Mac and Windows) filled with the plan's name as
  KIFF sends it. Only for whoever manages billing (`manages_billing`), as Choose a plan itself,
  and only where the shared rule draws one (`Offering::draw`, `vectors/offering-buy.json`): KIFF
  says `buy` (exactly `true`), the item has its `product`, and it isn't the current plan. A plan
  also has none while another channel bills the account's plan (`billed_by` sent and not
  `stripe`, kiff.dev's own), whatever `buy` says; and none where it would replace the account's
  plan (it names a `change`, the plan is billed, or a plan is current), since checkout on
  kiff.dev never changes a plan. A screen reader hears it with what it chooses
  (`plans.choose_price`): "Get Solo Plus on kiff.dev, Choose Solo Plus · €49 a month".
- **Why not, in the button's place** on every card without a Buy, never a blank card or a
  disabled button (`Offering::no_buy`): "Current plan" on the account's plan; KIFF's
  `scheduled_line` on a plan KIFF marks `scheduled`, the one the store already moves the account to
  at the renewal (a downgrade chosen in the period), before any other reason, since a Buy would ask
  for the same change twice (a mark with no line, or a pack's, changes nothing); KIFF's
  `billed_elsewhere` while another channel bills it; KIFF's `cancel_first` while the account holds
  a plan kiff.dev's checkout can't change; else the app's own line, "Not available here right
  now." (`plans.not_available`), also where KIFF sent no period for the price.
- **What it adds:** "Everything in {plan before}, plus:" (`plans.everything_in`) and only the
  `included` lines the plan before lacks, when the plan builds on it (it has every line of the
  plan before but at most that plan's credits line, the one starting with its non-empty `line`);
  never a heading over no lines. The first plan, or one that doesn't build on the one before,
  lists all it includes with no heading.
- **Once under the cards:** KIFF's renewal line (`renews`), then Terms and Privacy.
- **The packs** under KIFF's `packs_title` and `packs_sub`, each with its price, and Buy where
  KIFF says `buy` and the pack has its `product`, filled with the pack's name: "Get 500 credits
  on kiff.dev".
- **With nothing on sale** (no item draws a Buy: `items` empty, or only the current plan, which
  KIFF lists even when it isn't on sale), KIFF's `none` line, drawn instead of any Buy.

A press opens kiff.dev's upgrade page (`https://app.kiff.dev/upgrade`), the one place the plans
and packs are bought on the web; the page starts Stripe's Checkout itself, and nothing is bought
in the app. First it asks KIFF for a one-time link, signed in to this account:
`POST /v1/me/upgrade-link` as the session, with the languages of KIFF's other calls and the
item's own id as KIFF listed it, `{"plan": id}` or `{"pack": id}` (`Upgrade`); nothing else is
ever sent. The answer is read leniently, its `url` alone, and opened in the browser only when it
is that page: `https`, the host `app.kiff.dev` exactly, its default port, no user in the link,
the path `/upgrade` exactly, no query or tafs cloud's own (`key=value` pairs joined by `&`, each
key one of `plan`, `pack` and `lang` and at most once, never `from`, which only names an app the
page offers a way back to and this app sends none; each value 1 to 40 of `A`-`Z`,
`a`-`z`, `0`-`9`, `-`, `_`, as "pt-BR"; no empty `?`, no empty value, no escapes, no `+`, no
other character, invisible ones such as U+200B and U+FEFF included), and either no fragment or
the one-time token alone as the fragment: `#t=` and 16 to 512 base64url characters (`A`-`Z`, `a`-`z`, `0`-`9`, `-`, `_`),
no other key, no `&`, no second `#`, no escapes (`upgrade_page`). The token rides in the fragment
so it never reaches a server's log or a `Referer`; the page swaps it for the session itself. The
link opens exactly as KIFF wrote it, never rebuilt or escaped again, so the fragment is kept, and
a link not already in its plain written form is refused. Any other link, or none, reads as
unreadable and opens nothing. The plain page below, which the app writes itself, never has a
fragment, and takes the same check as KIFF's link.

- **No one-time link at KIFF** (404, 405 or 501), or KIFF not reached at all: the plain page
  opens instead, `https://app.kiff.dev/upgrade?plan=<id>` (or `?pack=<id>`), then `&lang=` with
  the app's language as KIFF knows it ("pt-BR" is `pt`), only when it is one of the shipped
  languages (`plain_page`, `kiff_language`). The query is escaped as a query, and nothing else
  goes in it. kiff.dev asks the person to sign in there, and once paid says "Go back to the tafs
  app": Linux sends no `from`, so the page offers no link back into the app.
- **A refusal** (401, 403, 409, 429, 5xx: `already_subscribed`, `billed_by_apple`, ...) opens
  nothing and shows KIFF's own words, in the person's language; with none, "The request didn't
  go." with the app's line for its status (`error.changed`, `error.busy`, `error.down`, ...),
  never KIFF's code (`upgrade_line`).

A second press while one is on its way asks nothing more, and an answer that comes after a
sign-out, another account, or Plan & usage left opens nothing. Plan & usage drawn again in the
meantime (the press itself draws it again, the buttons greyed) still opens it; an answer dropped
greys nothing.

When the app's window comes back to the front, Choose a plan or Plan & usage, if showing, reads
KIFF's offering and the plan again, and Home reads Get tafs ready again, so a plan bought on
kiff.dev shows as the current one once the person is back.

The view's own labels are app 1.2's `plans.*` lines (`plans.current`, `plans.per_thousand`,
`plans.what_you_get`, `plans.choose_price`, `plans.compare`), at the pin in every language
([words and contracts](words-and-contracts.md#new-lines-and-contracts)). The tests read KIFF's
offering contracts at the pin (`shared/contracts/kiff-offering-*.json`), and walk every web case
of the shared rule's vector (`shared/vectors/offering-buy.json`) through the app's own view, for
someone who manages billing: each item drawn with a Buy, as the current plan, or with neither,
and a tap that buys the item's product or nothing. `--usage <file>` draws the view from the file's `offering`, an answer as KIFF
sends it.
