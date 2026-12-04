"""Check the SDK test runner's completed cases against the destination rows of tests.tsv."""
import csv
import re
import sys
from collections import Counter
from pathlib import Path

listing, transcript = map(Path, sys.argv[1:])
expected = Counter()
for row in csv.reader(listing.read_text().splitlines(), delimiter="\t"):
    if len(row) != 6 or "idiomatic-sh-ryo-sdk/" not in row[3] or row[4] == "dropped":
        continue
    expected[row[2]] += 1

observed = Counter()
for line in transcript.read_text().splitlines():
    if re.search(r"\b[1-9]\d* (failed|ignored|filtered out)\b", line):
        sys.exit(f"incomplete SDK tests: {line}")
    result = re.fullmatch(r"test (.*?) \.\.\. ok", line)
    if not result:
        continue
    case = result[1]
    if "src/resources/linter/lint/types.rs" in case and "compile fail" in case:
        observed["linter_has_no_prepare_method"] += 1
    else:
        observed[case.split("::")[-1]] += 1

missing = expected - observed
if sum(expected.values()) != 34 or missing:
    sys.exit(f"SDK requires 34 carried cases; missing {dict(missing)}")
