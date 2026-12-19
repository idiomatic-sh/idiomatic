"""Extend a corpus's adjudicated oracle by the native Ruff selection delta."""

import json
import re
import shutil
import subprocess
import sys
from collections import Counter
from hashlib import sha256
from itertools import groupby
from operator import itemgetter
from pathlib import Path

import tomllib


def byte_offset(data, starts, location):
    row = location["row"] - 1
    start = starts[row]
    end = starts[row + 1] if row + 1 < len(starts) else len(data)
    line = data[start:end].decode("utf-8")
    return start + len(line[: location["column"] - 1].encode())


def native_findings(binary, root, file_list, rules, target):
    # Ruff reads one path per line. Keep large corpora below the OS argv limit.
    cmd = [
        binary,
        "check",
        "--isolated",
        "--no-cache",
        "--output-format",
        "json",
        "--target-version",
        target,
        "--select",
        ",".join(sorted(rules)),
        "--",
        f"@{file_list.resolve()}",
    ]
    proc = subprocess.run(cmd, cwd=root, capture_output=True, check=False)
    if proc.returncode not in (0, 1):
        raise RuntimeError(f"Ruff failed ({proc.returncode}): {proc.stderr.decode()}")
    findings = Counter()
    diagnostics = sorted(json.loads(proc.stdout), key=itemgetter("filename"))
    for filename, records in groupby(diagnostics, key=itemgetter("filename")):
        path = Path(filename)
        relative = str(path.relative_to(root))
        data = path.read_bytes()
        # Ruff columns count Unicode characters. Preserve the actual newline
        # lengths, including CRLF and bare CR, when mapping to byte offsets.
        starts = [0, *(m.end() for m in re.finditer(rb"\r\n|\r|\n", data))]
        if data.startswith(b"\xef\xbb\xbf"):
            starts[0] = 3

        for diag in records:
            row = {
                "rule": diag["code"],
                "file": relative,
                "start": byte_offset(data, starts, diag["location"]),
                "end": byte_offset(data, starts, diag["end_location"]),
            }
            findings[json.dumps(row, separators=(",", ":"), ensure_ascii=False)] += 1
    return findings


def extend(pack, request_path, root, file_list, legacy_path, output, dedup):
    manifest = tomllib.loads((pack / "benchmark.toml").read_text())
    binary = shutil.which("ruff")
    if (
        binary is None
        or sha256(Path(binary).read_bytes()).hexdigest() not in manifest["sha256"]
    ):
        raise RuntimeError(
            f"Install the Ruff {manifest['version']} binary pinned by {pack}/benchmark.toml"
        )
    request = json.loads(request_path.read_bytes())
    target = (
        request["parser_configuration"].removeprefix("python-target=").replace(".", "")
    )
    full = set(manifest["defaults"]) | set(manifest["supporting-rules"])
    discovered = {query.parent.name for query in pack.glob("rules/*/query.ryoql")}
    if full != discovered:
        raise ValueError(
            f"Pack manifest and query files disagree: {sorted(full ^ discovered)}"
        )
    defaults = set(request["selected_rules"])
    if not defaults <= full:
        raise ValueError(f"Missing corpus rules in pack: {sorted(defaults - full)}")

    old_native = native_findings(binary, root, file_list, defaults, f"py{target}")
    full_native = native_findings(binary, root, file_list, full, f"py{target}")
    archived = Counter(
        line for line in legacy_path.read_text().splitlines() if line.strip()
    )
    if dedup:
        archived = Counter(archived.keys())
        old_native = Counter(old_native.keys())
        full_native = Counter(full_native.keys())
    # Preserve historical adjudications for stable findings. Native Ruff is
    # authoritative for findings added or withdrawn by the expanded selection,
    # including diagnostics such as RUF100 whose code was selected in both.
    expanded = archived - (old_native - full_native)
    expanded.update(full_native - old_native)
    with output.open("w", encoding="utf-8") as dest:
        for line in sorted(expanded.elements()):
            print(line, file=dest)
    print(archived.total())


if __name__ == "__main__":
    extend(*(Path(arg) for arg in sys.argv[1:7]), sys.argv[7] == "dedup")
