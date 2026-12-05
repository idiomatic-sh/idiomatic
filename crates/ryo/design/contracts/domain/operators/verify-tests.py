"""Check operators' destination runners, source case names, feature scenarios and negative doctests."""
from collections import Counter, defaultdict
from pathlib import Path
import re
import sys

ledger, discovery = map(Path, sys.argv[1:3])
listed = set(re.findall(r"^(.+): test$", discovery.read_text(), re.M))
passed = Path(sys.argv[3]).read_text() if len(sys.argv) == 4 else ""
if len(sys.argv) == 4 and not passed.strip():
    sys.exit("empty test results")
if re.search(r"^test .* \.\.\. ignored|; [1-9]\d* ignored;", passed, re.M):
    sys.exit("ignored operator test")
codes = defaultdict(Counter)
scenarios = set()
for line in ledger.read_text().splitlines()[2:]:
    rev, source, name, destinations, fate, evidence = line.split("\t")
    if fate == "dropped":
        continue
    if "-test/" in destinations:
        continue  # the checks crate's rows are listed and run by their implementers
    mode, payload = re.search(r" \[verify (\w+) (.+)\]$", evidence).groups()
    expanded = destinations
    group = re.search(r"\{([^{}]+)\}", expanded)
    files = ([expanded.replace(group[0], part) for part in group[1].split(",")]
             if group else destinations.split(","))
    for file in map(Path, files):
        text = file.read_text()
        if mode == "codes":
            codes[file].update(payload.split(","))
        elif mode == "scenario":
            assert re.search(r"^\s*Scenario: " + re.escape(payload) + r"\s*$", text, re.M), (file, payload)
            scenarios.add(payload)
        else:
            module = file.as_posix().partition("/src/")[2].removesuffix(".rs").replace("/", "::")
            for runner in payload.split(","):
                qualified = f"{module}::{runner}" if module else runner
                assert qualified in listed, (file, qualified)
                if passed:
                    assert f"test {qualified} ... ok" in passed, (file, qualified, "not run")
    # Table case labels refer to assertion receipts from the destination's test-only case runner.
    for label in re.findall(r"\[case ([^\]]+)\]", evidence):
        if passed:
            assert f"OP_CASE\t{source}\t{label}\n" in passed, (source, label)

for file, expected in codes.items():
    actual = Counter(re.findall(r"```compile_fail,(E\d+)", file.read_text()))
    assert actual == expected, (file, actual, expected)
    for number, line in enumerate(file.read_text().splitlines(), 1):
        if passed and "```compile_fail," in line:
            short = "src/" + file.as_posix().split("/src/")[1]
            assert re.search(re.escape(short) + r".*\(line " + str(number) + r"\).*ok", passed), (file, number)
for scenario in scenarios:
    if passed:
        assert "OP_SCENARIO\t" + scenario + "\n" in passed, scenario
