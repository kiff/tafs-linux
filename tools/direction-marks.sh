#!/usr/bin/env bash
# A direction mark (U+202A to U+202E, U+2066 to U+2069) can make code read other than it runs, so in
# code each is written as an escape (\u{2068}), never as itself. Code is everything tracked under
# crates/ and tools/; words files, where the marks are the words' own, aren't code. Fails with where.
# Every run first proves the check on planted lines, so a copy that lost a range fails here rather
# than passing on everything. This script names the marks only by their numbers.
set -euo pipefail
cd "$(dirname "$0")/.."
python3 - <<'PY'
import subprocess, sys

MARKS = set(range(0x202A, 0x202F)) | set(range(0x2066, 0x206A))


def mark_at(line):
    for i, c in enumerate(line):
        if ord(c) in MARKS:
            return f"column {i + 1}: U+{ord(c):04X}"
    return None


PLANTED = [  # (line, whether it must fail)
    ('let s = "a' + chr(0x202E) + 'b";', True),
    (chr(0x2066) + "x", True),
    ("x" + chr(0x2069), True),
    (chr(0x202A), True),
    (chr(0x2068), True),
    ('let s = "a\\u{202E}b";', False),
    ("an LRM " + chr(0x200E) + " and an ALM " + chr(0x061C), False),
    (chr(0x2065) + chr(0x202F) + chr(0x2029), False),
    ("", False),
]
wrong = [p for p in PLANTED if (mark_at(p[0]) is not None) != p[1]]
if wrong:
    print("Direction marks: the check itself is broken; it misreads", wrong, file=sys.stderr)
    sys.exit(2)

files = subprocess.run(["git", "ls-files", "-z", "--", "crates", "tools"], capture_output=True, check=True).stdout
found = []
for path in filter(None, files.decode().split("\0")):
    try:
        with open(path, encoding="utf-8") as f:
            lines = f.read().splitlines()
    except (UnicodeDecodeError, IsADirectoryError, FileNotFoundError):
        continue
    for n, line in enumerate(lines, 1):
        if (where := mark_at(line)) is not None:
            found.append(f"{path}:{n}: {where}")
if found:
    print("Write each direction mark in code as an escape, such as \\u{2068}:", *found, sep="\n", file=sys.stderr)
    sys.exit(1)
print(f"Direction marks: none written as themselves in code ({len(PLANTED)} planted lines checked first)")
PY
