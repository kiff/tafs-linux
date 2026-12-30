#!/usr/bin/env bash
# Each screen built so far in en, fr, ar (right to left) and ja, light and dark (TAFS_LANGS to change them), at 1280×800 (saved at 2×), into
# screenshots/. Fails if any is missing: a crash at launch, or a word missing at the pin, stops
# the app before it saves. Needs a display: run it under xvfb-run on a headless machine.
# With Xvfb at hand, the launches run side by side, TAFS_SHOT_JOBS at once (the machine's cores
# by default): each worker has a display of its own (TAFS_SHOT_SCREEN), so every window is alone
# and in focus as it would be on its own, and each launch has its own settings, data and cache
# folders, so none reads what another wrote. Without Xvfb they run one by one on $DISPLAY.
set -uo pipefail
cd "$(dirname "$0")/.."
app=${TAFS_APP:-target/release/tafs}
export GSK_RENDERER=${GSK_RENDERER:-cairo} NO_AT_BRIDGE=1 GTK_A11Y=none
mkdir -p screenshots
# The desktop's font is the person's. The screenshots take Inter, the nearest to the iPad's face,
# so every machine saves the same pictures.
export XDG_CONFIG_HOME=$(mktemp -d)
mkdir -p "$XDG_CONFIG_HOME/gtk-4.0"
printf '[Settings]\ngtk-font-name=Inter 11\ngtk-hint-font-metrics=1\n' > "$XDG_CONFIG_HOME/gtk-4.0/settings.ini"
missing=0
expected=()
joblist=$(mktemp)
shot_jobs=${TAFS_SHOT_JOBS:-$(nproc)}
# At least one worker: a count that isn't a whole number above 0 is one.
[[ "$shot_jobs" =~ ^[0-9]+$ ]] && [ "$shot_jobs" -ge 1 ] || shot_jobs=1
command -v Xvfb >/dev/null || shot_jobs=1
# One launch, saving $1, in folders of its own: the settings copied from the shared ones above.
shot() {
  local out=$1 home
  shift
  home=$(mktemp -d)
  cp -r "$XDG_CONFIG_HOME" "$home/config"
  XDG_CONFIG_HOME="$home/config" XDG_DATA_HOME="$home/data" XDG_CACHE_HOME="$home/cache" XDG_STATE_HOME="$home/state" \
    "$app" "$@" --screenshot "$out" >/dev/null 2>&1
  rm -rf "$home"
}
# Worker $1 takes every shot_jobs-th launch of the list, on a display of its own when Xvfb is
# at hand (one past those xvfb-run picks).
worker() {
  local i=$1 n=0 line xvfb=""
  if command -v Xvfb >/dev/null; then
    local display=$((200 + i))
    Xvfb ":$display" -screen 0 "${TAFS_SHOT_SCREEN:-1400x1500x24}" -nolisten tcp >/dev/null 2>&1 &
    xvfb=$!
    for _ in $(seq 50); do [ -e "/tmp/.X11-unix/X$display" ] && break; sleep 0.1; done
    # A display that didn't come up is said here; its launches then save nothing, and the count below fails the run.
    [ -e "/tmp/.X11-unix/X$display" ] || echo "worker $i: display :$display didn't start" >&2
    export DISPLAY=":$display"
  fi
  while IFS= read -r line; do
    if ((n++ % shot_jobs == i)); then
      eval "shot $line"
    fi
  done < "$joblist"
  [ -n "$xvfb" ] && kill "$xvfb"
}
# Home with tafs cloud's refusals (contracts/home-refusals.json; a copy in tests/fixtures/refusals/
# until the pin holds it): Needs you's refusal card, design/refusal-actions-mockup frame 4.
home_refusal=$(mktemp)
python3 - "$home_refusal" <<'PY'
import json, sys
home = json.load(open("shared/contracts/home.json", encoding="utf-8"))
refusals = json.load(open("tests/fixtures/refusals/home-refusals.json", encoding="utf-8"))
home["answer"]["refusals"] = refusals["answer"]["refusals"]
json.dump(home, open(sys.argv[1], "w", encoding="utf-8"), ensure_ascii=False)
PY
# Home with a held send, a send that couldn't be shown and a "Your turn" step in planque's hosted
# browser (the held-send design, frames 1 and 5): Needs you's hand-over cards.
home_hands=$(mktemp)
python3 - "$home_hands" <<'PY'
import json, sys
home = json.load(open("shared/contracts/home.json", encoding="utf-8"))
send = {"title": "Send this to shop.example?", "line": "The page wanted to send something there. KIFF held it: nothing has left yet.",
        "until": "Waiting until 14:32", "open": "Open", "not_now": "Not now"}
home["answer"]["held_sends"] = [
    {"kind": "send", "grant": "grt_1", "hand": "hh_1", "to": "shop.example", "since": "2026-12-16T13:22:00Z",
     "expires": "2026-12-16T13:32:00Z", "taf": {"id": "taf_1", "name": "Address updates"}, "words": send},
    {"kind": "send_not_shown", "grant": "grt_1", "hand": "hh_2", "to": "shop.example", "since": "2026-12-16T13:23:00Z",
     "expires": "2026-12-16T13:33:00Z", "taf": {"id": "taf_1", "name": "Address updates"},
     "words": {"title": "Not sent to shop.example", "line": "The page wanted to send something KIFF can't show you, so it wasn't sent. The taf is told.", "ok": "OK"}}]
home["answer"]["your_turns"] = [
    {"grant": "grt_2", "hand": "hh_3", "site": "mail.example", "since": "2026-12-16T13:20:00Z", "expires": "2026-12-16T13:30:00Z",
     "taf": {"id": "taf_2", "name": "Inbox summaries"},
     "words": {"title": "Your turn on mail.example", "ask": "\u201cAccept the cookie choice, then tap Done\u201d", "until": "Until 13:30", "open": "Open", "not_now": "Not now"}}]
json.dump(home, open(sys.argv[1], "w", encoding="utf-8"), ensure_ascii=False)
PY
# Coach's tools as tafs cloud serves them to a session that approves nothing: given on another device.
setup_elsewhere=$(mktemp)
python3 - "$setup_elsewhere" <<'PY'
import json, sys
setup = json.load(open("shared/contracts/setup-coach.json", encoding="utf-8"))
setup["answer"]["tools"]["approves_here"] = False
json.dump(setup, open(sys.argv[1], "w", encoding="utf-8"), ensure_ascii=False)
PY
# A held call from KIFF, held a moment ago and lapsing in ten minutes, as the iPad's card counts it.
held=$(mktemp)
sed -e "s/__HELD_AT__/$(date -u -d '-30 sec' +%FT%TZ)/" -e "s/__EXPIRES__/$(date -u -d '+10 min' +%FT%TZ)/" \
  crates/tafs-app/fixtures/held-kiff.json > "$held"
# The same hold, over a total the Card keeps across calls: Approve once can't pass it, Extra room can.
held_total=$(mktemp)
sed -e 's/"can_approve_once": true/"can_approve_once": false/' "$held" > "$held_total"
# Home with a door open and a knock waiting: the rim round the taf's avatar (`avatar_rim`, `DoorRim`).
home_rim=$(mktemp)
sed -e '0,/"color": 0,/s//"color": 0, "avatar_rim": {"visible": true, "tint": "knock", "length": 0.34},/' \
  shared/contracts/home.json > "$home_rim"
# Home with an open trial on the taf, relevant now so it's listed: its trial's row under it (`tafLinks`).
home_trial=$(mktemp)
sed -e '0,/"color": 0,/s//"color": 0, "trial": {"id": "tr_1", "n": 2, "draft": "drf_1", "started": "2026-11-22T10:00:00Z", "used": "2026-11-22T11:00:00Z", "ends": "2026-11-29T11:00:00Z"},/' \
  -e 's/"relevant_now": false/"relevant_now": true/' shared/contracts/home.json > "$home_trial"
for screen in welcome welcome-ticked welcome-terms-changed first-taf first-coach first-yes first-card how-it-works how-it-works-help welcome-waiting welcome-narrow pair overview overview-home overview-rim overview-empty first-home overview-unread needs-you needs-you-kiff needs-you-alerts needs-you-key needs-you-key-room needs-you-empty needs-you-waits needs-you-set-all-aside needs-you-dismiss needs-you-hold needs-you-happened needs-you-refusal needs-you-hands record taf taf-card taf-sample-chat taf-sample-setup taf-home taf-home-card taf-card-lines taf-work taf-work-manage taf-items taf-items-typed taf-item-opened taf-products taf-next taf-receipt-report taf-receipt-shot taf-report taf-card-manage taf-card-band taf-card-calm taf-card-unread taf-run taf-knocks taf-cases taf-case taf-record doors doors-door doors-answers doors-answers-sheet doors-pair-sheet doors-api doors-api-new-key doors-api-instructions taf-dial taf-setup-apps taf-starts taf-starts-pause-sheet taf-results taf-setup taf-units usage usage-kiff usage-kiff-solo usage-kiff-member usage-ask usage-decline connect-apps connect-apps-narrow connect-browsers connect-by-taf connect-by-taf-narrow connect-sites connect-chrome connect-ways connect-ways-tapped connect-app connect-connection connect-remove connect-kiff connect-which-taf connect-approve devices devices-sign-out people people-rename people-add files files-file chrome chrome-unpair share share-step2 kiff-account account-data-none account-data-preparing account-data-ready account-data-failed delete-account-data account-kiff account-sign-in consent time-zone time-zone-use language alerts calendar calendar-week calendar-compact account sidebar-sample sample-coach sidebar-others sidebar-setting-up sidebar-trial discard-setup sidebar-unreachable sidebar-new-version sidebar-plan view-only view-only-paired recipes recipe-sheet gallery-strip gallery new-taf coach-hand halt-all halt-all-halted halt-all-held halt-all-sheet halt-one halt-resume record-search record-export record-receipt record-on delete-account pin-sheet pin-sheet-add app-event coach coach-attach coach-wider coach-stream coach-stream-healed coach-ask-taf coach-asks coach-read-back coach-improve coach-improve-files coach-chats coach-delete coach-watch coach-watch-day coach-empty coach-recipes coach-start coach-talks-first coach-tools-elsewhere coach-draft coach-draft-refused coach-draft-kinds coach-draft-lines coach-tools coach-full coach-drive taf-chat taf-chat-photos taf-chat-photo-open taf-chat-turns taf-chat-results taf-chat-loop taf-chat-outcomes taf-chat-knocks taf-chat-handling taf-handling taf-chat-attach taf-versions taf-versions-try taf-versions-trial taf-trial taf-chat-working taf-chat-talk taf-chat-talk-long taf-talk-consent taf-talk-call taf-talk-call-muted taf-call-small taf-call-muted taf-talk-call-ended taf-chat-stream taf-head taf-folded taf-report brief brief-answer brief-clear overview-labels overview-label mission-log; do
  case $screen in
    welcome) opts=(--page welcome) ;;
    # The welcome's tick (K5): ticked, Continue on; and as KIFF leaves it when the terms changed.
    welcome-ticked) opts=(--page welcome-ticked) ;;
    welcome-terms-changed) opts=(--page welcome-terms-changed) ;;
    # The three cards on how tafs works, over Home, and How tafs works from Account.
    first-taf) opts=(--home shared/contracts/home.json --page first:taf) ;;
    first-card) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-card.json --coach-drafts crates/tafs-app/fixtures/coach-drafts-lines.json --page coach-first-card) ;;
    first-yes) opts=(--home shared/contracts/home.json --page first:yes) ;;
    first-coach) opts=(--home shared/contracts/home.json --page first:coach_page) ;;
    how-it-works) opts=(--home shared/contracts/home.json --page how-it-works) ;;
    # Where planque offers Chrome and KIFF offers code sign-in: How tafs works' two sections.
    how-it-works-help) opts=(--home shared/contracts/home.json --chromes crates/tafs-app/fixtures/chromes.json --account-reads crates/tafs-app/fixtures/account-reads.json --page how-it-works) ;;
    # Continue pressed: the wait for the browser, the phone's code put aside; and a narrow window's halves, stacked.
    welcome-waiting) opts=(--page welcome-waiting) ;;
    welcome-narrow) opts=(--size 700x900 --page welcome-ticked) ;;
    pair) opts=(--page pair) ;;
    overview) opts=(--sample --signed-in) ;;
    overview-home) opts=(--home shared/contracts/home.json) ;;
    # A taf with a door open and a knock waiting: the amber rim round its avatar, here and in the sidebar.
    overview-rim) opts=(--home "$home_rim") ;;
    # No taf and no recipes listed: the Overview's "No tafs yet", under board 2.
    overview-empty) opts=(--home crates/tafs-app/fixtures/home-empty.json) ;;
    # The first Home: no taf, for someone who may use Coach (Ask Coach, How tafs works).
    first-home) opts=(--home crates/tafs-app/fixtures/home-empty.json --me crates/tafs-app/fixtures/me-manager.json) ;;
    # Home couldn't be read yet: the mascot and "Couldn't load your tafs.", the Unreachable line.
    overview-unread) opts=(--view-only --unreachable network) ;;
    needs-you) opts=(--sample --signed-in --page needs-you) ;;
    # A held call from KIFF, as this computer answers it: Answer in KIFF.
    needs-you-kiff) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --held "$held" --page needs-you) ;;
    # Alerts off on a computer holding the session's device key: Needs you offers them first.
    needs-you-alerts) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --held "$held" --page needs-you-alerts) ;;
    # A held call from KIFF on a computer paired with a security key: Approve once here, signed
    # in the answer (kiff.answer.v1), above "answer it in KIFF". Nothing is signed.
    needs-you-key) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --held "$held" --page needs-you-key) ;;
    # Over a total, for someone who manages Cards, with the security key: Extra room (change-card),
    # signed in the answer, and why. Nothing is signed.
    needs-you-key-room) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --held "$held_total" --page needs-you-key-room) ;;
    # Nothing waiting: board 6 over its words.
    needs-you-empty) opts=(--home shared/contracts/home.json --page needs-you) ;;
    needs-you-waits) opts=(--home crates/tafs-app/fixtures/home-waits.json --page needs-you) ;;
    # "Set all aside" tapped: tafs cloud's one ask, its yes and no. A Card unit request's Dismiss
    # tapped: it's signed like a refusal, so the can't-approve line under it, nothing sent.
    needs-you-set-all-aside) opts=(--home crates/tafs-app/fixtures/home-waits.json --page needs-you-set-all-aside) ;;
    # A hold's notification clicked: Needs you with that request brought to the top.
    needs-you-hold) opts=(--home crates/tafs-app/fixtures/home-waits.json --page needs-you-hold:exc-example) ;;
    needs-you-dismiss) opts=(--home crates/tafs-app/fixtures/home-waits.json --page needs-you-dismiss) ;;
    # A fill and click refused because it's closed on its Card, for someone who may use Coach.
    needs-you-refusal) opts=(--home "$home_refusal" --me crates/tafs-app/fixtures/me-manager.json --page needs-you) ;;
    needs-you-hands) opts=(--home "$home_hands" --me crates/tafs-app/fixtures/me-manager.json --page needs-you) ;;
    needs-you-happened) opts=(--home shared/contracts/home.json --unproven crates/tafs-app/fixtures/unproven.json --page needs-you) ;;
    account) opts=(--sample --signed-in --page account) ;;
    calendar) opts=(--sample --signed-in --page calendar) ;;
    calendar-week) opts=(--sample --signed-in --page calendar-week) ;;
    # An upright iPad's size: the compact layout, as the reference set's calendar.png.
    calendar-compact) opts=(--sample --signed-in --page calendar --size 1032x1376) ;;
    devices) opts=(--sample --signed-in --page devices) ;;
    devices-sign-out) opts=(--sample --signed-in --page devices-sign-out) ;;
    account-kiff) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --account-reads crates/tafs-app/fixtures/account-reads.json --balance crates/tafs-app/fixtures/balance-home-line.json --page account) ;;
    # Account signed in, scrolled to Sign-in's email-code setting (tafs#1711): Off, Turn on,
    # and that it opens KIFF's sign-in page. Read from a file; nothing is sent.
    account-sign-in) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --account-reads crates/tafs-app/fixtures/account-reads.json --balance crates/tafs-app/fixtures/balance-home-line.json --page account-sign-in) ;;
    consent) opts=(--home shared/contracts/home.json --account-reads crates/tafs-app/fixtures/account-reads-not-given.json --page consent) ;;
    kiff-account) opts=(--home shared/contracts/home.json --people crates/tafs-app/fixtures/people-kiff.json --page kiff-account) ;;
    # Download my data in Export my chats' place, in each state tafs cloud answers (design
    # download-my-data-mockup); then Delete account's sheet, which says to download first.
    account-data-none|account-data-preparing|account-data-ready|account-data-failed) opts=(--home shared/contracts/home.json --people crates/tafs-app/fixtures/people-kiff.json --data-export "crates/tafs-app/fixtures/data-export-${screen#account-data-}.json" --page kiff-account) ;;
    delete-account-data) opts=(--home shared/contracts/home.json --people crates/tafs-app/fixtures/people-kiff.json --data-export crates/tafs-app/fixtures/data-export-ready.json --page delete-account) ;;
    time-zone) opts=(--home shared/contracts/home.json --people crates/tafs-app/fixtures/people-kiff.json --page time-zone) ;;
    time-zone-use) opts=(--home shared/contracts/home.json --people crates/tafs-app/fixtures/people-kiff.json --page time-zone-use) ;;
    people) opts=(--home shared/contracts/home.json --people crates/tafs-app/fixtures/people-kiff.json --page people) ;;
    # Files from tafs cloud's contracts: the account's, and its first file open.
    files) opts=(--home shared/contracts/home.json --files shared/contracts/files-list.json --page files) ;;
    # A narrow window: the list alone, and a file's sheet over it. On a wide one (`files`), the file is beside the list.
    files-file) opts=(--size 900x900 --home shared/contracts/home.json --files shared/contracts/files-list.json --page files-file) ;;
    # Account › Chrome: the Chromes planque lists (a fixture), Unpair, and Pair a Chrome (the phone's).
    chrome) opts=(--home shared/contracts/home.json --chromes crates/tafs-app/fixtures/chromes.json --page chrome) ;;
    # Unpair's question for a Chrome with connections: the sites it ends ("Your Chrome" 3).
    chrome-unpair) opts=(--home shared/contracts/home.json --chromes crates/tafs-app/fixtures/chromes.json --page chrome-unpair) ;;
    # Renaming a group with Save tapped: this computer can't approve, and sends nothing.
    people-rename) opts=(--home shared/contracts/home.json --people crates/tafs-app/fixtures/people-kiff.json --page people-rename) ;;
    people-add) opts=(--home shared/contracts/home.json --people crates/tafs-app/fixtures/people-kiff.json --page people-add) ;;
    connect-apps-narrow) opts=(--sample --signed-in --size 900x800 --page connect-apps) ;;
    connect-apps) opts=(--sample --signed-in --page connect-apps) ;;
    # The reference set's connections: Stripe's, one connection's detail, and its Remove access.
    connect-app) opts=(--sample --signed-in --page connect-app) ;;
    connect-connection) opts=(--sample --signed-in --page connect-connection) ;;
    connect-remove) opts=(--sample --signed-in --page connect-remove) ;;
    # Browsers: the two ways, and the sites a cloud browser connection signed in to under the cloud browser (tafs cloud's contract).
    connect-browsers) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect shared/contracts/connect-apps-saved-sign-ins.json --page connect-sites) ;;
    # As drawn on 28 December: an app by taf beside the list, the same in a narrow window, and the cloud browser's sites.
    connect-by-taf) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect crates/tafs-app/fixtures/connect-by-taf.json --page connect-app) ;;
    connect-by-taf-narrow) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect crates/tafs-app/fixtures/connect-by-taf.json --size 900x800 --page connect-app) ;;
    connect-chrome) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect crates/tafs-app/fixtures/connect-by-taf.json --chromes crates/tafs-app/fixtures/chromes.json --page connect-chrome) ;;
    # Connecting an app that has three ways, and one tapped for a taf (this computer can't approve).
    connect-ways) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect crates/tafs-app/fixtures/connect-by-taf.json --page connect-which-taf) ;;
    connect-ways-tapped) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect crates/tafs-app/fixtures/connect-by-taf.json --page connect-approve) ;;
    connect-sites) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect crates/tafs-app/fixtures/connect-by-taf.json --page connect-sites) ;;
    # Signed in with KIFF, read from a fixture: Connect, "Which taf?", and a taf picked (can't approve here).
    connect-kiff) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect crates/tafs-app/fixtures/connect-kiff.json --page connect-apps) ;;
    connect-which-taf) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect crates/tafs-app/fixtures/connect-kiff.json --page connect-which-taf) ;;
    connect-approve) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --connect crates/tafs-app/fixtures/connect-kiff.json --page connect-approve) ;;
    usage) opts=(--sample --signed-in --page usage) ;;
    usage-kiff) opts=(--home shared/contracts/home.json --usage crates/tafs-app/fixtures/usage-kiff.json --page usage) ;;
    # Solo, offered credit packs: on a computer, where to buy them, and Company on kiff.dev.
    usage-kiff-solo) opts=(--home shared/contracts/home.json --usage crates/tafs-app/fixtures/usage-kiff-solo.json --page usage) ;;
    usage-kiff-member) opts=(--home shared/contracts/home.json --usage crates/tafs-app/fixtures/usage-kiff-member.json --page usage) ;;
    usage-ask) opts=(--home shared/contracts/home.json --usage crates/tafs-app/fixtures/usage-kiff-member.json --page usage-ask) ;;
    # Declining a request with Decline tapped: this computer can't approve, and sends nothing.
    usage-decline) opts=(--home shared/contracts/home.json --usage crates/tafs-app/fixtures/usage-kiff.json --page usage-decline) ;;
    record) opts=(--sample --signed-in --page record) ;;
    taf) opts=(--sample --signed-in --page taf) ;;
    # The sample's Coach: its intro, Start only signed in with KIFF.
    sample-coach) opts=(--sample --signed-in --page coach) ;;
    # The sample's Setup: its job, its notes, Pause.
    taf-sample-setup) opts=(--sample --signed-in --page taf-setup:support) ;;
    # The sample's chat (`sampleReply`): Support replies' hello, question and answer.
    taf-sample-chat) opts=(--sample --signed-in --page taf-sample-chat) ;;
    taf-home) opts=(--home shared/contracts/home.json --page taf:taf-aaaa0000000000000000) ;;
    # What it made: the first three of tafs cloud's item fixtures, one generic card each.
    taf-items) opts=(--home shared/contracts/home.json --items shared/contracts/items-fixtures.json --page taf:taf-aaaa0000000000000000) ;;
    # The typed items mockup's frames 2 and 3: cards laid out by the fields each item fills (a case
    # waiting on the person, outlined; a purchase's headline and its steps as a bar; a week's table),
    # and an invoice opened, all of it.
    taf-items-typed) opts=(--home shared/contracts/home.json --items crates/tafs-app/fixtures/items-typed.json --page taf:taf-aaaa0000000000000000) ;;
    taf-item-opened) opts=(--home shared/contracts/home.json --items crates/tafs-app/fixtures/items-typed-opened.json --page taf-item:taf-aaaa0000000000000000:invoice:INV-2026-118) ;;
    # A products item (the product-cards mockup, frame 9): tafs cloud's example, its picks as light cards with no Buy button.
    taf-products) opts=(--home shared/contracts/home.json --items shared/contracts/items-products.json --page taf:taf-aaaa0000000000000000) ;;
    taf-work) opts=(--home shared/contracts/home.json --work crates/tafs-app/fixtures/taf-work.json --runs crates/tafs-app/fixtures/taf-runs-page.json --page taf:taf-aaaa0000000000000000) ;;
    # Its work for whoever manages it (Answer within, Send again), and its Card for a view-only
    # session's manager (Revoke's line). Nothing is sent.
    # A payment's receipt with "Report this payment", and its sheet (`taf-activity-report.json`).
    taf-receipt-report) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --taf-activity crates/tafs-app/fixtures/taf-activity-report.json --page taf-receipt:taf-aaaa0000000000000000:pay-1) ;;
    # A Record line's receipt with "See the page before this step" (planque's pictures, read with the
    # device key), its picture open over it: checked, WebP, kept 30 days (tafs#1725's viewer).
    taf-receipt-shot) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --taf-activity crates/tafs-app/fixtures/taf-activity-report.json --chrome-shots crates/tafs-app/fixtures/chrome-shots.json --page taf-receipt-shot:taf-aaaa0000000000000000:pay-1) ;;
    taf-report) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --taf-activity crates/tafs-app/fixtures/taf-activity-report.json --page taf-report:taf-aaaa0000000000000000:pay-1) ;;
    taf-next) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --taf-activity crates/tafs-app/fixtures/taf-activity-next.json --page taf:taf-aaaa0000000000000000) ;;
    taf-work-manage) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --work crates/tafs-app/fixtures/taf-work.json --runs crates/tafs-app/fixtures/taf-runs-page.json --page taf:taf-aaaa0000000000000000) ;;
    taf-card-manage) opts=(--home crates/tafs-app/fixtures/home-card-lines.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --page taf-card:taf-aaaa0000000000000000) ;;
    taf-setup) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --memory crates/tafs-app/fixtures/taf-memory.json --page taf-setup:taf-aaaa0000000000000000) ;;
    taf-knocks) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --doors crates/tafs-app/fixtures/taf-doors.json --page taf:taf-aaaa0000000000000000) ;;
    # A door's mail threads above the knocks (`door_cases`), and one thread open: the contract's case,
    # the taf's reason and draft, Close, and Send's place said for another device. Nothing is sent.
    taf-cases) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --doors crates/tafs-app/fixtures/taf-doors-cases.json --page taf:taf-aaaa0000000000000000) ;;
    taf-case) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --doors crates/tafs-app/fixtures/taf-doors-case-open.json --page taf:taf-aaaa0000000000000000) ;;
    # Activity as the record: its Cases and Unknown senders sections as tafs cloud serves them, rows
    # under the served day titles, no buttons. Nothing is sent.
    taf-record) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --doors crates/tafs-app/fixtures/taf-doors-cases.json --sections crates/tafs-app/fixtures/taf-sections.json --page taf:taf-aaaa0000000000000000) ;;
    # A taf's doors (`DoorsView`): the doors' own dial over the door at the top, and one door's
    # screen with its keys and knocks. Read from a file (no contract at the pin); nothing is sent.
    doors) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --doors crates/tafs-app/fixtures/taf-doors-dial.json --page doors:taf-aaaa0000000000000000) ;;
    # The taf's dial in the doors' own dial's place, over its doors (synthetic: the iPad's
    # `Screenshots.knob` with four services). Nothing is sent.
    taf-dial) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --doors crates/tafs-app/fixtures/taf-doors-dial.json --knob crates/tafs-app/fixtures/taf-knob-dial.json --work crates/tafs-app/fixtures/taf-work.json --page doors:taf-aaaa0000000000000000) ;;
    # A door "From another application" (tafs cloud's contract): today against its limit, the last
    # request in tafs cloud's words, its keys (never a key). Paused with one key, New key tapped:
    # signed, so this computer says it can't, with "Approve on your phone instead". And its API
    # instructions.
    doors-api) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --doors crates/tafs-app/fixtures/taf-doors-api.json --page doors:taf-aaaa0000000000000000:door_ord7) ;;
    doors-api-new-key) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --doors crates/tafs-app/fixtures/taf-doors-api-paused.json --size 1280x1000 --page doors:taf-aaaa0000000000000000:door_ord7:door.api.new_key) ;;
    doors-api-instructions) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --doors crates/tafs-app/fixtures/taf-doors-api.json --page doors:taf-aaaa0000000000000000:door_ord7:door.api.instructions) ;;
    doors-door) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --doors crates/tafs-app/fixtures/taf-doors-dial.json --page doors:taf-aaaa0000000000000000:door_email) ;;
    doors-answers) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --doors crates/tafs-app/fixtures/taf-doors-answers.json --page doors:taf-aaaa0000000000000000:door_email) ;;
    doors-answers-sheet) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --doors crates/tafs-app/fixtures/taf-doors-answers.json --page doors:taf-aaaa0000000000000000:door_email:door.sheet.proven_senders) ;;
    # Pair someone's ⓘ sheet, open over the same door.
    doors-pair-sheet) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --doors crates/tafs-app/fixtures/taf-doors-answers.json --page doors:taf-aaaa0000000000000000:door_email:door.sheet.pair) ;;
    # Setup with its own Connect again and a connected app on the ring (tafs cloud's contract);
    # Starts when and Results go to over its dial from a file (synthetic, the iPad's
    # `Screenshots.setupKnob` with a version waiting). Nothing is sent.
    taf-setup-apps) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --setup shared/contracts/taf-setup-reconnect.json --knob crates/tafs-app/fixtures/taf-knob-setup.json --page taf-setup:taf-aaaa0000000000000000) ;;
    # Taller than the rest, so the app events' card shows whole, Approve's note under it included.
    taf-starts) opts=(--size 1280x1000 --home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --knob crates/tafs-app/fixtures/taf-knob-setup.json --doors crates/tafs-app/fixtures/taf-doors-dial.json --page starts:taf-aaaa0000000000000000) ;;
    # Pause every start's ⓘ sheet, open over Starts when (`taf-knob-pause-sheet.json`: the dial as tafs cloud serves it with the sheet).
    taf-starts-pause-sheet) opts=(--size 1280x1000 --home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --knob crates/tafs-app/fixtures/taf-knob-pause-sheet.json --doors crates/tafs-app/fixtures/taf-doors-dial.json --page starts:taf-aaaa0000000000000000:setup.sheet.pause) ;;
    taf-results) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --knob crates/tafs-app/fixtures/taf-knob-setup.json --work crates/tafs-app/fixtures/taf-work.json --page results:taf-aaaa0000000000000000) ;;
    # A taf's chat from a file (synthetic: no contract for a taf's own thread at the pin): at rest, and at work.
    # Files attached in a chat's box (synthetic): one ready, one going up, one that didn't go, each
    # with its remove control; they go with the next message.
    taf-chat-attach) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat.json --attach crates/tafs-app/fixtures/attach-tray.json --page taf:taf-aaaa0000000000000000) ;;
    # A taf's versions (synthetic): newest first, the live one marked, an ended trial's line; and
    # with a trial open, Resume; then the trial itself, its bar, guide and chat. What the phone
    # signs is drawn up to the signature.
    taf-versions) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat.json --versions crates/tafs-app/fixtures/versions.json --page versions:taf-aaaa0000000000000000) ;;
    # Try it on a version: what trying means, then its Card, KIFF's draft from a file (synthetic).
    taf-versions-try) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat.json --versions crates/tafs-app/fixtures/versions.json --trial-draft crates/tafs-app/fixtures/trial-draft.json --page try:taf-aaaa0000000000000000) ;;
    taf-versions-trial) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat.json --versions crates/tafs-app/fixtures/versions.json --trial crates/tafs-app/fixtures/trial.json --page versions:taf-aaaa0000000000000000) ;;
    taf-trial) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-working.json --versions crates/tafs-app/fixtures/versions.json --trial crates/tafs-app/fixtures/trial.json --page trial:taf-aaaa0000000000000000) ;;
    # What it's handling (the running list): its line above the thread, and the whole list opened in
    # the thread's place, both as tafs cloud serves them. Nothing is sent.
    taf-chat-handling) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --doors crates/tafs-app/fixtures/taf-doors-cases.json --runs crates/tafs-app/fixtures/taf-runs-page.json --chat crates/tafs-app/fixtures/taf-chat-handling.json --handling crates/tafs-app/fixtures/taf-handling.json --page taf:taf-aaaa0000000000000000) ;;
    taf-handling) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --doors crates/tafs-app/fixtures/taf-doors-cases.json --runs crates/tafs-app/fixtures/taf-runs-page.json --chat crates/tafs-app/fixtures/taf-chat-handling.json --handling crates/tafs-app/fixtures/taf-handling.json --open-handling --page taf:taf-aaaa0000000000000000) ;;
    # Photos in a taf's chat, two across with a file that isn't one; and one opened large, its buttons at the top.
    taf-chat-photos) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-photos.json --photos crates/tafs-app/fixtures/photos --page taf:taf-aaaa0000000000000000) ;;
    taf-chat-photo-open) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-photos.json --photos crates/tafs-app/fixtures/photos --page taf:taf-aaaa0000000000000000 --open-photo 1) ;;
    taf-chat) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat.json --page taf:taf-aaaa0000000000000000) ;;
    # A call's turns in the chat (design/voice-f-mockup, 11 Dec): the person's said words in their bubble under Said in a call, the voice's under The voice · Said in a call.
    taf-chat-turns) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-turns.json --page taf:taf-aaaa0000000000000000) ;;
    # What runs no chat started found, as cards in the taf's chat: a summary, a list, a table, a file, one being read.
    taf-chat-results) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-results.json --page taf:taf-aaaa0000000000000000) ;;
    # A run waiting on the loop card ("Still reading": Read on, Stop here), in tafs cloud's words.
    taf-chat-loop) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-loop.json --page taf:taf-aaaa0000000000000000) ;;
    # What became of its calls, from KIFF's activity (`OutcomeLine`): one approved by you and done,
    # where it was answered; one refused, when it was made.
    taf-chat-outcomes) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --activity crates/tafs-app/fixtures/taf-chat-activity.json --chat crates/tafs-app/fixtures/taf-chat.json --page taf:taf-aaaa0000000000000000) ;;
    # A door's knocks in its chat, at their times (`KnockCard`), from the doors' fixture.
    taf-chat-knocks) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --doors crates/tafs-app/fixtures/taf-doors.json --chat crates/tafs-app/fixtures/taf-chat.json --page taf:taf-aaaa0000000000000000) ;;
    taf-chat-working) opts=(--home shared/contracts/home.json --chat crates/tafs-app/fixtures/taf-chat-working.json --page taf:taf-aaaa0000000000000000) ;;
    # Talk above the box at its end side (voice F, design/voice-f-mockup): tafs cloud's per-taf
    # voice flag on (synthetic until the pin carries it), the taf at rest. Nothing is sent.
    taf-chat-talk) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-talk.json --voice shared/contracts/voice-call.json --page taf:taf-aaaa0000000000000000) ;;
    # Talk over a thread longer than the window (the same messages three times over, the copies
    # earlier), opened at its newest: the last message ends above Talk. Nothing is sent.
    taf-chat-talk-long) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-talk-long.json --voice shared/contracts/voice-call.json --page taf:taf-aaaa0000000000000000) ;;
    # Talk tapped with no yes yet: consent A as tafs cloud serves it (voice-call.json's
    # consent_read), word for word, with Allow and Not now. Allow sends nothing here.
    taf-talk-consent) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-talk.json --voice shared/contracts/voice-call.json --page taf-talk:taf-aaaa0000000000000000) ;;
    # The call over the chat (voice F): its start's minutes line, and the relay's messages played
    # from the socket's contract, open (all but its end) and ended. Nothing is sent or heard.
    taf-call-small) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-turns-call.json --voice shared/contracts/voice-call.json:consent_given --voice-call shared/contracts/voice-call-socket.json --call-small --page taf-talk:taf-aaaa0000000000000000) ;;
    taf-call-muted) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-turns-call.json --voice shared/contracts/voice-call.json:consent_given --voice-call shared/contracts/voice-call-socket.json --call-small=muted --page taf-talk:taf-aaaa0000000000000000) ;;
    taf-talk-call) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-talk.json --voice shared/contracts/voice-call.json:consent_given --voice-call shared/contracts/voice-call-socket.json --page taf-talk:taf-aaaa0000000000000000) ;;
    # The full call screen muted (voice F): Mute reads Muted, and the status says the taf can't hear you.
    taf-talk-call-muted) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-talk.json --voice shared/contracts/voice-call.json:consent_given --voice-call shared/contracts/voice-call-socket.json --call-muted --page taf-talk:taf-aaaa0000000000000000) ;;
    taf-talk-call-ended) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat-talk.json --voice shared/contracts/voice-call.json:consent_given --voice-call shared/contracts/voice-call-socket.json:9 --page taf-talk:taf-aaaa0000000000000000) ;;
    # A taf's page in a window taller than wide: under its name, its versions and the Card bar;
    # and as after scrolling its chat down, both folded away (the iPad's `folded`).
    taf-head) opts=(--size 1032x1376 --home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat.json --versions crates/tafs-app/fixtures/versions.json --page taf:taf-aaaa0000000000000000) ;;
    taf-folded) opts=(--size 1032x1376 --home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat.json --versions crates/tafs-app/fixtures/versions.json --page taf-folded:taf-aaaa0000000000000000) ;;
    taf-chat-stream) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --chat crates/tafs-app/fixtures/taf-chat.json --chat-stream crates/tafs-app/fixtures/taf-chat-stream.txt --page taf:taf-aaaa0000000000000000) ;;
    # Report this answer, open over the chat's last answer: its Send sends nothing.
    taf-report) opts=(--home shared/contracts/home.json --chat crates/tafs-app/fixtures/taf-chat.json --report --page taf:taf-aaaa0000000000000000) ;;
    taf-units) opts=(--home crates/tafs-app/fixtures/home-waits.json --page taf:taf-aaaa0000000000000000) ;;
    taf-run) opts=(--home shared/contracts/home.json --work crates/tafs-app/fixtures/taf-work.json --runs crates/tafs-app/fixtures/taf-runs-page.json --request crates/tafs-app/fixtures/taf-run-request.json --page run:taf-aaaa0000000000000000) ;;
    taf-card-lines) opts=(--home crates/tafs-app/fixtures/home-card-lines.json --page taf-card:taf-aaaa0000000000000000) ;;
    taf-card-band) opts=(--home crates/tafs-app/fixtures/home-card-lines.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --card-lines crates/tafs-app/fixtures/card-lines-limits.json --page taf-card:taf-aaaa0000000000000000) ;;
    taf-card-calm) opts=(--home crates/tafs-app/fixtures/home-card-lines.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --card-lines crates/tafs-app/fixtures/card-lines-nothing-asks.json --page taf-card:taf-aaaa0000000000000000) ;;
    taf-card-unread) opts=(--home crates/tafs-app/fixtures/home-card-lines.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --card-lines crates/tafs-app/fixtures/card-lines-unread.json --page taf-card:taf-aaaa0000000000000000) ;;
    taf-card) opts=(--sample --signed-in --page taf-card) ;;
    taf-home-card) opts=(--home shared/contracts/home.json --page taf-card:taf-aaaa0000000000000000) ;;
    sidebar-plan) opts=(--home shared/contracts/home.json --balance crates/tafs-app/fixtures/balance-home-line.json --page overview) ;;
    # Discard tapped on a taf being set up, then its yes: tafs cloud's ask, then the can't-approve
    # line under it (its yes is signed, as a removal is), nothing revoked or sent.
    discard-setup) opts=(--home crates/tafs-app/fixtures/home-setting-up.json --me crates/tafs-app/fixtures/me-manager.json --coach-setup crates/tafs-app/fixtures/setup-coach.json --page discard-setup) ;;
    sidebar-setting-up) opts=(--home crates/tafs-app/fixtures/home-setting-up.json --me crates/tafs-app/fixtures/me-manager.json --coach-setup crates/tafs-app/fixtures/setup-coach.json --page overview) ;;
    # A taf with an open trial, which this person manages: the trial's row under it ("Rae · v2").
    sidebar-trial) opts=(--home "$home_trial" --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json) ;;
    # Home couldn't be read: the Unreachable line at the foot, as the app tries again (nothing is read).
    sidebar-unreachable) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --unreachable network) ;;
    sidebar-new-version) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --new-version v1.0.2) ;;
    sidebar-others) opts=(--home crates/tafs-app/fixtures/home-others.json --page overview) ;;
    sidebar-sample) opts=(--sample) ;;
    view-only) opts=(--view-only) ;;
    view-only-paired) opts=(--view-only --paired) ;;
    recipes) opts=(--home crates/tafs-app/fixtures/home-empty.json --recipes crates/tafs-app/fixtures/recipes.json) ;;
    pin-sheet) opts=(--home shared/contracts/home.json --page pin-sheet) ;;
    # The same sheet when the computer is paired, adding the key ("Pair without" in Cancel's place).
    pin-sheet-add) opts=(--home shared/contracts/home.json --page pin-sheet-add) ;;
    # An app event's filters before signing (synthetic, the iPad's test's stop): Approve is the gate's line.
    app-event) opts=(--home shared/contracts/home.json --app-event crates/tafs-app/fixtures/app-event.json) ;;
    delete-account) opts=(--home shared/contracts/home.json --people crates/tafs-app/fixtures/people-kiff.json --page delete-account) ;;
    record-export) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access.json --record-search crates/tafs-app/fixtures/record-search.json --receipts crates/tafs-app/fixtures/receipts.json --page record-export) ;;
    alerts) opts=(--home shared/contracts/home.json --page alerts) ;;
    language) opts=(--sample --signed-in --page language) ;;
    record-receipt) opts=(--home shared/contracts/home.json --activity crates/tafs-app/fixtures/activity.json --receipt crates/tafs-app/fixtures/receipt.json --page receipt:prop_receipt_1) ;;
    record-on) opts=(--home shared/contracts/home.json --activity crates/tafs-app/fixtures/activity.json --calls crates/tafs-app/fixtures/calls.json --page record) ;;
    record-search) opts=(--home shared/contracts/home.json --record-search crates/tafs-app/fixtures/record-search.json --page record-search:1042) ;;
    halt-all) opts=(--home shared/contracts/home.json --halt crates/tafs-app/fixtures/halt-halting.json --page halt-all) ;;
    # Halt all once every part holds it: board 4 over the screen.
    halt-all-halted) opts=(--home shared/contracts/home.json --halt crates/tafs-app/fixtures/halt-halted.json --page halt-all) ;;
    # Halt all with tafs cloud's sheet and Resume's line (3 messages kept meanwhile), then its ⓘ sheet open.
    halt-all-held) opts=(--home shared/contracts/home.json --halt crates/tafs-app/fixtures/halt-all-held.json --page halt-all) ;;
    halt-all-sheet) opts=(--home shared/contracts/home.json --halt crates/tafs-app/fixtures/halt-all-held.json --page halt-all:halt.sheet) ;;
    # Resume tapped on a halted taf: resuming is confirmed and signed by the device, so the
    # can't-approve line under it, nothing sent.
    halt-resume) opts=(--home shared/contracts/home.json --halt crates/tafs-app/fixtures/halt-halted.json --page halt-resume:taf-aaaa0000000000000000) ;;
    halt-one) opts=(--home shared/contracts/home.json --halt crates/tafs-app/fixtures/halt-halted.json --page halt:taf-aaaa0000000000000000) ;;
    gallery-strip) opts=(--home shared/contracts/home.json --gallery crates/tafs-app/fixtures/gallery.json) ;;
    gallery) opts=(--home shared/contracts/home.json --gallery crates/tafs-app/fixtures/gallery.json --recipes crates/tafs-app/fixtures/recipes.json --page gallery) ;;
    # Coach's conversation from tafs cloud's contract, and one with an approval waiting under its wider line.
    coach-attach) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/coach-conversation.json --attach crates/tafs-app/fixtures/attach-tray.json --page coach) ;;
    coach) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/coach-conversation.json --page coach) ;;
    coach-wider) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/coach-wider.json --page coach) ;;
    coach-stream) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/coach-conversation.json --coach-stream crates/tafs-app/fixtures/coach-stream.txt --page coach) ;;
    # An answer cut off mid-Markdown (an open bold, a link without its address yet): what it's in
    # the middle of closed, so no symbol shows while it streams (SteadyMarkdown).
    coach-stream-healed) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/coach-conversation.json --coach-stream crates/tafs-app/fixtures/coach-stream-healed.txt --page coach) ;;
    coach-ask-taf) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-ask-taf.json --page coach) ;;
    # A new conversation on a taf (`improveTaf`): New taf or Improve Rae, and three first messages.
    coach-improve) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-empty.json --page coach-improve:taf-aaaa0000000000000000) ;;
    # The same, with files picked before: they wait for the next message, and the box says so.
    coach-improve-files) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-empty.json --attach crates/tafs-app/fixtures/attach-tray.json --page coach-improve:taf-aaaa0000000000000000) ;;
    # The same, read back to its top: ↓ to the latest over the conversation.
    coach-read-back) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-asks.json --page coach-read-back) ;;
    coach-asks) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-asks.json --page coach) ;;
    coach-chats) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/coach-conversation.json --coach-chats shared/contracts/coach-chats.json --page coach) ;;
    # W11, From your watch, under Previous conversations (the fixture's two days).
    coach-delete) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/coach-conversation.json --coach-chats shared/contracts/coach-chats.json --page coach-delete) ;;
    coach-watch) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/coach-conversation.json --coach-chats shared/contracts/coach-chats.json --watch-days crates/tafs-app/fixtures/watch-days.json --page coach) ;;
    coach-watch-day) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/coach-conversation.json --coach-chats shared/contracts/coach-chats.json --watch-days crates/tafs-app/fixtures/watch-days.json --page coach-watch-day) ;;
    coach-empty) opts=(--home crates/tafs-app/fixtures/home-empty.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-empty.json --page coach) ;;
    # The same empty chat with tafs cloud's recipes under it: a tap puts its words in the box.
    coach-recipes) opts=(--home crates/tafs-app/fixtures/home-empty.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-empty.json --recipes crates/tafs-app/fixtures/recipes.json --page coach) ;;
    # An approval naming KIFF's draft, read from a file (--coach-drafts, nothing is read): the Card drawn, and KIFF's refusal with Try again.
    coach-draft) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-card.json --coach-drafts crates/tafs-app/fixtures/coach-drafts.json --page coach) ;;
    coach-draft-refused) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-card.json --coach-drafts crates/tafs-app/fixtures/coach-drafts-refused.json --page coach) ;;
    # The Card's tools by kind with every row's shape: a name alone, a tool KIFF doesn't know with "It only reads",
    # and one the person already signed as a read; each name on its own line, its mark and offer under it.
    coach-draft-kinds) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-card.json --coach-drafts crates/tafs-app/fixtures/coach-drafts-kinds.json --page coach) ;;
    # The Card being approved, with KIFF's lines by category (design/card-lines-apple-mockup, frame 6), synthetic.
    coach-draft-lines) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-card.json --coach-drafts crates/tafs-app/fixtures/coach-drafts-lines.json --page coach) ;;
    # Coach's tools still to give (tafs cloud's contract): the row over the conversation, and the step open, the gate's line in Give's place.
    coach-tools) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-asks.json --coach-setup shared/contracts/setup-coach.json --page coach-tools) ;;
    # Coach mode full screen: the conversation and, beside it, what it has made so far, with KIFF's draft of the Card.
    coach-full) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-card.json --coach-drafts crates/tafs-app/fixtures/coach-drafts.json --page coach-full) ;;
    # Coach asks to drive the app (approving it is the phone's), after a drive that ended: what it did and why it ended.
    coach-drive) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-drive.json --page coach-full) ;;
    coach-start) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach shared/contracts/setup-start.json --page coach) ;;
    # Coach talks first (design/coach-talks-first-mockup, frame 2): no Coach yet, and tafs cloud's
    # start is its agent alone, so the box is there from the start and no wall; a file sends nothing.
    coach-talks-first) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/setup-talks-first.json --page coach) ;;
    # Coach's tools given on another device (`tools.approves_here: false`, a session that approves
    # nothing): the row is the app's own line, which opens nothing.
    coach-tools-elsewhere) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --coach crates/tafs-app/fixtures/coach-asks.json --coach-setup "$setup_elsewhere" --page coach) ;;
    # Your brief in Needs you's place, from tafs cloud's answer in a file (nothing is sent): with a
    # signed answer tapped (ApprovalGate's words), and with nothing to decide (board 3).
    brief) opts=(--home crates/tafs-app/fixtures/home-missions.json --me crates/tafs-app/fixtures/me-manager.json --brief crates/tafs-app/fixtures/brief.json --page needs-you) ;;
    brief-answer) opts=(--home crates/tafs-app/fixtures/home-missions.json --me crates/tafs-app/fixtures/me-manager.json --brief crates/tafs-app/fixtures/brief.json --size 1280x1500 --page brief-answer:hold:ce_pay) ;;
    brief-clear) opts=(--home crates/tafs-app/fixtures/home-missions.json --brief crates/tafs-app/fixtures/brief-clear.json --page needs-you) ;;
    # A mission's log, opened from Done's Evidence over the brief.
    mission-log) opts=(--home crates/tafs-app/fixtures/home-missions.json --me crates/tafs-app/fixtures/me-manager.json --brief crates/tafs-app/fixtures/brief.json --mission-log crates/tafs-app/fixtures/mission-log.json --page mission-log:m_money) ;;
    # Home's labels as chips over the Overview's grid and on each taf's line, and filtered to one.
    overview-labels) opts=(--home crates/tafs-app/fixtures/home-missions.json) ;;
    overview-label) opts=(--home crates/tafs-app/fixtures/home-missions.json --page overview-label:l_clients) ;;
    # + New's gallery: "Say it in your own words" with board 8 beside it, then every job.
    new-taf) opts=(--home shared/contracts/home.json --me crates/tafs-app/fixtures/me-manager.json --gallery crates/tafs-app/fixtures/gallery.json --recipes crates/tafs-app/fixtures/recipes.json --page new-taf) ;;
    # A job handed to Coach from its sheet: a new conversation, the job's words in the box, nothing sent.
    coach-hand) opts=(--home crates/tafs-app/fixtures/home-empty.json --me crates/tafs-app/fixtures/me-manager.json --recipes crates/tafs-app/fixtures/recipes.json --coach crates/tafs-app/fixtures/coach-empty.json --page coach-hand:refunds) ;;
    # Share on a taf's page and its sheet's two steps (from --people's grants), Share tapped on the
    # second: the can't-approve line, nothing sent.
    share) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --people crates/tafs-app/fixtures/people-kiff.json --page share:taf-aaaa0000000000000000) ;;
    share-step2) opts=(--home shared/contracts/home.json --access crates/tafs-app/fixtures/access-manage.json --people crates/tafs-app/fixtures/people-kiff.json --page share-step2:taf-aaaa0000000000000000) ;;
    recipe-sheet) opts=(--home crates/tafs-app/fixtures/home-empty.json --recipes crates/tafs-app/fixtures/recipes.json --page recipe:refunds) ;;
  esac
  for lang in ${TAFS_LANGS:-en fr ar ja}; do
    for theme in light dark; do
      out="screenshots/$screen-$lang-$theme.png"
      rm -f "$out"
      expected+=("$out")
      printf '%q ' "$out" "${opts[@]}" --lang "$lang" --theme "$theme" >> "$joblist"
      echo >> "$joblist"
    done
  done
done
for ((i = 0; i < shot_jobs; i++)); do worker "$i" & done
wait
for out in "${expected[@]}"; do
  if [ ! -s "$out" ]; then echo "missing: $out"; missing=$((missing + 1)); fi
done
echo "$(ls screenshots/*.png | wc -l) screenshots, $missing missing"
[ "$missing" -eq 0 ]
