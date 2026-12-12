#!/usr/bin/env bash
# This repository is public: its code, docs and tests say each rule as itself, never where it came
# from. So no coordination thread, no PM, no dated rule, no coding session's link, and no team's own name for its lanes.
# Those names are matched by the first 16 hex digits of their SHA-256, so this script doesn't name
# them either, nor the reviewer logins outside CODEOWNERS, where GitHub reads them. Fails with where.
# Every run first proves the check on planted lines ("planted-lane" is a name kept for that), so a
# copy that lost a character fails here rather than passing on everything.
# --text checks what's on stdin instead: a pull request's title, body or review.
set -euo pipefail
cd "$(dirname "$0")/.."
# The script itself comes in on python's stdin, so the text to check goes in through the environment.
if [[ "${1:-}" == --text ]]; then
	PUBLIC_TEXT_IN="$(cat)"
	export PUBLIC_TEXT_IN
fi
python3 - "$@" <<'PY'
import hashlib, os, re, subprocess, sys, time

# The shared list, the same in every public repository: 29 names, then one checked in a pull request's text only
# elsewhere (an infrastructure id there) and everywhere here, since no file here uses it.
NAMES = set("""
018a7f9527b114ab 0344d07edb285217 20cca48ece26c362 21f4f8f2bc86bc89 2ad06b22b301f873 3726111e555e250c
3c00d0a9d4c2eb08 3c32e58c6fc3cf62 4a25962615e31ac6 50077b782480811e 53dd1be914bd441c 6ce2da740ecd217f
94c6cdf43ac3f929 a74b534355e685fc ab63a9b276c86bec afb42e3f1a4bce7e b19bcb7210dc28b5 bd184cdc7aea9ef8
be896ac583d76627 cb722454717333e5 d184eb5cf606a3eb d1cac6ef5a9ddbd1 d419916f176e52d3 ea0edce134693c74
f5068c4b858ead38 f66e74c6b8883a1f f7e70b38b6f58885 fd4341df4c430ac6 fe9c6bd7a66301f4
""".split())
TEXT_NAMES = set("6661e32e60209123".split())
# Pinned: the SHA-256 of the sorted list, one per line, so a name dropped or changed in one repository fails its check.
SHARED = {"names": "9d1998ed546a9365", "text": "6661e32e60209123"}
# Reviewer logins: named only where GitHub reads them, in CODEOWNERS.
LOGINS = set("53dd1be914bd441c f66e74c6b8883a1f 3726111e555e250c".split())
MONTH = r"(Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*"
SAID = re.compile(
    r"kiff/work\b|\b(?i:the) P[M]\b|\bPM's\b|\(PM[ ,)]|\bPM,? [0-9]{1,2}:[0-9]{2}"
    # The credit before a colon, never a clock time's ("4:30 ...:").
    r"|(?<![0-9] )\bPM:"
    r"|\b(review|probe|ask|point|negatives|read) (on|of)(?: (?:[\w.-]+/[\w.-]+)?#[0-9]+)?\)"
    rf"|\bowner(?:'s|,) [0-9]{{1,2}} {MONTH}\b"
    # A status line's own words: the all-caps hand-off word with an arrow, or a board's line.
    r"|\bREADY\s*(?:→|->)|\bBOARD:"
    # A coding session's own link: private, and it names the session that wrote the change.
    r"|claude\.ai/code/session_"
)
WORD = re.compile(r"(?:^|(?<=[^\w-]))[a-z0-9]+(?:-[a-z0-9]+)*(?=[^\w-]|$)")
SELF, OWNERS = "tools/public-text.sh", ".github/CODEOWNERS"


# A name has at most this many "-"-joined parts, so runs are tried only that long: a word anyone can write, of
# thousands of parts, costs a few times its length, never its square (a check held red past its timeout).
MAX_PARTS = 8


def named(path, line):
    if SAID.search(line):
        return True
    # Every run of a word's "-"-joined parts counts: a name inside a longer hyphenated word ("<name>-like",
    # "pre-<name>") is still that name, as the merge's own check and tafs' public_text.py read it.
    for w in WORD.finditer(line.lower()):
        parts = w.group().split("-")
        for i in range(len(parts)):
            for j in range(i + 1, min(len(parts), i + MAX_PARTS) + 1):
                h = hashlib.sha256("-".join(parts[i:j]).encode()).hexdigest()[:16]
                if path != OWNERS and (h in NAMES or h in LOGINS or h in TEXT_NAMES):
                    return True
    return False


PLANTED = [  # (path, line, whether it must fail)
    ("a.rs", "// planted-lane's note on a review", True),
    ("a.rs", "// as (Planted-Lane) said", True),
    ("a.rs", "// thanks @planted-lane, cc @Planted-Lane", True),
    ("a.md", "the rule from kiff/work, item 3", True),
    ("a.md", "as the PM said", True),
    ("a.md", "the PM's ruling", True),
    ("a.md", "(PM, at noon)", True),
    ("a.md", "the owner's 22 Nov rule", True),
    ("a.md", "the owner, 3 December", True),
    ("a.md", "tafs cloud's words, read at 4:30 PM", False),
    ("a.md", "planted-laneway and replanted-lane are other words", False),
    ("a.md", "a planted-lane-like layout", True),
    ("a.md", "the pre-planted-lane table", True),
    ("a.md", "an x-planted-lane-y table", True),
    ("a.md", "a planted-app layout and a lane-like one", False),
    (OWNERS, "* @planted-lane", False),
    ("a.md", "as the PM 20:12 said", True),
    ("a.md", "(its read on #12)", True),
    ("a.md", "(its review of kiff/tafs#1858)", True),
    (OWNERS, "# one of the two (the owner, 22 Nov)", True),
    ("a.md", "The " "PM said so", True),  # split: older checks grep for the phrase
    ("a.md", "P" "M: merge it", True),
    ("a.md", "P" "M, 16:03 Paris", True),
    ("a.md", "doors open at 4:30 PM: bring a badge", False),
    ("a.md", "READY → merge", True),
    ("a.md", "BOARD: two open", True),
    ("a.md", "The page is ready to merge; a circuit BOARD; READY_STATE", False),
    ("", "🤖 Generated with [Claude Code](https://claude.com/claude-code)", False),
    ("", "https://claude.ai/code/" "session_0123abc", True),  # split, like the lines above
    ("a.md", "see <https://claude.ai/code/" "session_0123abc> for how", True),
    ("", "_Generated by [Claude Code](https://claude.ai/code)_", False),
    ("a.rs", "let session_id = 3;", False),
]
wrong = [p for p in PLANTED if named(p[0], p[1]) != p[2]]
pinned = hashlib.sha256("".join(n + "\n" for n in sorted(NAMES)).encode()).hexdigest()[:16]
if len(NAMES) != 29 or pinned != SHARED["names"] or TEXT_NAMES != {SHARED["text"]} or not LOGINS <= NAMES:
    print(f"The public-text names aren't the shared list: {len(NAMES)} names, digest {pinned}; copy the shared list as it is.")
    sys.exit(2)
# A name in TEXT_NAMES is matched too, not only listed: a made-up word, there alone, must fail.
made = hashlib.sha256(b"planted-text-name").hexdigest()[:16]
TEXT_NAMES.add(made)
caught = named("a.md", "as planted-text-name's table has it")
TEXT_NAMES.discard(made)
if not caught or named("a.md", "as planted-text-name's table has it"):
    print("The public-text check itself is broken: a name in TEXT_NAMES isn't matched.")
    sys.exit(2)
# A word of 20,000 parts, as anyone could write in a review, is read in well under a second, and a name deep in it
# is still found.
started = time.monotonic()
plain = named("a.md", "-".join(["a"] * 20000))
deep = named("a.md", "-".join(["a"] * 10000 + ["planted", "lane"] + ["a"] * 10000))
if plain or not deep or time.monotonic() - started > 2:
    print("The public-text check itself is broken: a long hyphenated word is read too slowly or wrongly.")
    sys.exit(2)
if wrong:
    print("The public-text check itself is broken: these planted lines came out wrong:")
    print("\n".join(f"{p}: {l} (should {'fail' if f else 'pass'})" for p, l, f in wrong))
    sys.exit(2)

if sys.argv[1:] == ["--text"]:
    found = [f"line {n}: {line.strip()[:160]}"
             for n, line in enumerate(os.environ.get("PUBLIC_TEXT_IN", "").splitlines(), 1) if named("", line)]
    if found:
        print("This pull request's text names a thread, a lane, a manager, a dated rule or a coding session's link; say what changed and why:")
        print("\n".join(found))
        sys.exit(1)
    print(f"Public text: clean ({len(PLANTED)} planted lines checked first)")
    sys.exit(0)

files = subprocess.run(["git", "ls-files", "-z"], capture_output=True, check=True).stdout
found = []
for path in files.decode().split("\0"):
    if not path or path == SELF:
        continue
    try:
        text = open(path, encoding="utf-8").read()
    except (UnicodeDecodeError, IsADirectoryError, FileNotFoundError):
        continue  # binary, a submodule or gone: no words to read
    found += [f"{path}:{n}: {line.strip()[:160]}"
              for n, line in enumerate(text.splitlines(), 1) if named(path, line)]
if found:
    print("Public text names a thread, a lane, the PM, a dated rule or a coding session's link; say the rule itself:")
    print("\n".join(found))
    sys.exit(1)
print(f"Public text: clean ({len(PLANTED)} planted lines checked first)")
PY
