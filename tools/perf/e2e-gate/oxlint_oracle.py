"""Run the pinned oxlint on the gate's resolved TypeScript workload."""

import hashlib
import json
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path


def finding(diagnostic, files, rules):
    match = re.fullmatch(r"([^()]+)\(([^()]+)\)", diagnostic.get("code") or "")
    if not match:
        raise ValueError(f"oxlint returned an unclassified diagnostic: {diagnostic}")
    rule = ".".join(match.groups())
    file = diagnostic["filename"]
    if rule not in rules or file not in files:
        raise ValueError(
            f"oxlint reported a finding outside the workload: {file} {rule}"
        )
    # The first display label anchors the diagnostic. Subsequent labels provide context.
    span = diagnostic["labels"][0]["span"]
    start, length = span["offset"], span["length"]
    if start < 0 or length < 0:
        raise ValueError(f"invalid oxlint span: {span}")
    return {"rule": rule, "file": file, "start": start, "end": start + length}


def generate(pack, root, output, inventory, error_fixture=None):
    manifest = tomllib.loads((pack / "benchmark.toml").read_text())
    binary = shutil.which("oxlint")
    if (
        not binary
        or hashlib.sha256(Path(binary).read_bytes()).hexdigest()
        not in manifest["sha256"]
    ):
        raise ValueError(
            f"install oxlint {manifest['version']} pinned by {pack}/benchmark.toml"
        )
    (workload,) = inventory
    files, rules = set(workload["files"]), set(workload["rules"])
    if rules != set(manifest["defaults"]):
        raise ValueError(
            "resolved workload differs from the pinned oxlint rule inventory"
        )
    if (
        not files
        or not rules
        or len(files) != len(workload["files"])
        or len(rules) != len(workload["rules"])
    ):
        raise ValueError("expected a nonempty inventory with unique files and rules")

    config = output.with_suffix(".oxlintrc.json")
    config.write_text(
        json.dumps(
            {
                "categories": {"correctness": "off"},
                "rules": {
                    rule.removeprefix("eslint.").replace(".", "/", 1): "warn"
                    for rule in rules
                },
            }
        )
    )
    args = [
        binary,
        "-c",
        str(config.resolve()),
        "--disable-nested-config",
        "--no-ignore",
    ]
    settings = json.loads(subprocess.check_output([*args, "--print-config"], cwd=root))
    enabled = {
        key.replace("/", ".", 1) if "/" in key else f"eslint.{key}"
        for key, severity in settings["rules"].items()
        if severity != "off"
    }
    if enabled != rules:
        raise ValueError(
            f"oxlint enabled a different rule set: {sorted(enabled ^ rules)}"
        )
    paths = ["--", *sorted(files)]
    listed = subprocess.check_output(
        [*args, "--debug=files", *paths], cwd=root, text=True
    ).splitlines()
    if sorted(listed) != sorted(files):
        raise ValueError(
            f"oxlint selected different files: {sorted(set(listed) ^ files)[:10]}"
        )
    proc = subprocess.run(
        [*args, "--format=json", *paths], cwd=root, capture_output=True
    )
    if proc.returncode not in (0, 1):
        raise RuntimeError(f"oxlint failed ({proc.returncode}): {proc.stderr.decode()}")
    result = json.loads(proc.stdout)
    if (result["number_of_files"], result["number_of_rules"]) != (
        len(files),
        len(rules),
    ):
        raise ValueError("oxlint execution counts differ from the resolved workload")
    input_errors = []
    with output.open("w", encoding="utf-8") as stream:
        for diagnostic in result["diagnostics"]:
            if not diagnostic.get("code") and diagnostic["severity"] == "error":
                if diagnostic["filename"] not in files:
                    raise ValueError(
                        f"unexpected input error outside workload: {diagnostic}"
                    )
                spans = [label["span"] for label in diagnostic["labels"]]
                error = {
                    "file": diagnostic["filename"],
                    "message": diagnostic["message"],
                    "spans": [[span["offset"], span["length"]] for span in spans],
                }
                input_errors.append(
                    json.dumps(error, separators=(",", ":"), ensure_ascii=False)
                )
            else:
                row = finding(diagnostic, files, rules)
                print(
                    json.dumps(row, separators=(",", ":"), ensure_ascii=False),
                    file=stream,
                )
    expected = error_fixture.read_text().splitlines() if error_fixture else []
    if sorted(input_errors) != sorted(expected):
        raise ValueError(
            f"oxlint input errors differ from the corpus fixture: {sorted(input_errors)}"
        )


if __name__ == "__main__":
    pack, root, output, *errors = map(Path, sys.argv[1:])
    generate(pack, root, output, json.load(sys.stdin), *errors)
