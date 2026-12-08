"""Check operators' destination runners, source case names, feature scenarios and negative doctests."""
from collections import Counter, defaultdict
from pathlib import Path
from subprocess import check_output
import re
import sys

ledger, discovery = map(Path, sys.argv[1:3])
listed = set(re.findall(r"^(.+): test$", discovery.read_text(), re.M))
passed = Path(sys.argv[3]).read_text() if len(sys.argv) == 4 else ""
if len(sys.argv) == 4 and not passed.strip():
    sys.exit("empty test results")
if re.search(r"^test .* \.\.\. ignored|; [1-9]\d* ignored;", passed, re.M):
    sys.exit("ignored operator test")
if re.search(r"^test result: FAILED", passed, re.M):
    sys.exit("failed operator test target")
# OP_CASE writes directly to stdout, including between libtest's test name and its verdict.
# --show-output also lists exact successful test names once the target's workers have joined.
successful = set(re.findall(r"^test ([\w:]+) \.\.\. ok$", passed, re.M))
for entries, count in re.findall(
    r"^successes:\n((?:    [^\n]+\n)+)\ntest result: ok\. (\d+) passed; 0 failed;", passed, re.M
):
    names = [line.strip() for line in entries.splitlines()]
    if len(set(names)) != int(count) or len(names) != int(count):
        sys.exit("incomplete successful operator test list")
    successful.update(names)
codes = defaultdict(Counter)
scenarios = set()
for line in ledger.read_text().splitlines()[2:]:
    rev, source, name, destinations, fate, evidence = line.split("\t")[:6]
    if fate == "dropped":
        continue
    mode, payload = re.search(r" \[verify (\w+) (.+)\]$", evidence).groups()
    expanded = destinations
    group = re.search(r"\{([^{}]+)\}", expanded)
    files = ([expanded.replace(group[0], part) for part in group[1].split(",")]
             if group else destinations.split(","))
    for file in map(Path, files):
        text = file.read_text()
        if mode == "rejection":
            # Former runtime family checks now fail at the caller's type or visibility boundary.
            # Every row names the exact rejected expression and the one rustdoc fence proving it.
            selector, code, witness = payload.split("|", 2)
            old_case = re.search(r"\[case ([^\]]+)\]", evidence)
            assert old_case and old_case[1].startswith("a_test_of_another_family_is_refused"), (source, payload)
            original = check_output(["git", "show", f"{rev}:{source}"], text=True)
            block = original.split(f'CaseName("{old_case[1]}")', 1)[1].split("expect:", 1)[0]
            assert re.search(r"\bTest::" + re.escape(selector) + r"\b", block), (source, selector)
            if selector in ("Equal", "LessThan"):
                current = "Less" if selector == "LessThan" else "Equal"
                assert code == "E0308" and f"compare.bind(Comparator::{current}," in witness
            else:
                assert selector == "GlobAny" and code == "E0603" and "starts_with::item::StartsWithItem" in witness
            assert re.fullmatch(r"E\d{4}", code) and evidence.count("[case ") == 1, (source, payload)
            prefix = "/// ```compile_fail," + code
            lines = text.splitlines()
            fences = []
            for offset, entry in enumerate(lines):
                if entry.strip() != prefix:
                    continue
                body = [line.strip().removeprefix("/// ") for line in lines[offset + 1:]]
                end = body.index("```")
                if witness in body[:end]:
                    fences.append(offset + 1)
            assert len(fences) == 1, (file, code, witness, fences)
            if passed:
                short = "src/" + file.as_posix().partition("/src/")[2]
                assert re.search(re.escape(short) + r".*\(line " + str(fences[0]) + r"\).*ok", passed), (file, witness)
        elif mode == "codes":
            codes[file].update(payload.split(","))
        elif mode == "scenario":
            assert re.search(r"^\s*Scenario: " + re.escape(payload) + r"\s*$", text, re.M), (file, payload)
            scenarios.add(payload)
        else:
            if "/tests/suites/" in file.as_posix():
                module = file.as_posix().partition("/tests/")[2].removesuffix(".rs").replace("/", "::")
            else:
                module = file.as_posix().partition("/src/")[2].removesuffix(".rs").replace("/", "::")
            for runner in payload.split(","):
                qualified = f"{module}::{runner}" if module else runner
                assert qualified in listed, (file, qualified)
                if passed:
                    assert qualified in successful, (file, qualified, "not run")
    # Table case labels refer to assertion receipts from the destination's test-only case runner.
    for label in re.findall(r"\[case ([^\]]+)\]", evidence):
        if passed and mode != "rejection":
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
