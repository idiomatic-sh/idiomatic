#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# dependencies = []
# ///
"""Run `pytest` or `cargo nextest` and emit its JUnit XML report on stdout for Asymptote `output = "junit"`."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from collections.abc import Sequence
from pathlib import Path

EMPTY_JUNIT_XML = '<?xml version="1.0" encoding="UTF-8"?>\n<testsuites name="nextest-run" tests="0" skipped="0" failures="0" errors="0"/>\n'


def _emit_xml(path: Path) -> None:
    # Write raw UTF-8 XML bytes directly so Windows cp1252 stdout never raises UnicodeEncodeError.
    # Missing or empty XML intentionally emits nothing so Asymptote fails closed on exit 0.
    if path.is_file() and path.stat().st_size > 0:
        sys.stdout.buffer.write(path.read_bytes())
        sys.stdout.buffer.flush()


def run_pytest(args: Sequence[str], *, cwd: Path | None = None) -> int:
    """Run pytest into a temporary JUnit XML file, emit it on stdout, and forward the exit code."""
    with tempfile.TemporaryDirectory(prefix="asymptote-pytest-") as tmp:
        xml = Path(tmp) / "junit.xml"
        cmd = ["pytest", "-o", "junit_family=xunit1", f"--junitxml={xml}", *args]
        completed = subprocess.run(cmd, cwd=cwd, stdout=sys.stderr, check=False)
        _emit_xml(xml)
        return completed.returncode


def run_nextest(args: Sequence[str], *, cwd: Path | None = None) -> int:
    """Run `cargo nextest run` with a temporary JUnit tool-config, emit the XML on stdout, and forward the exit code."""
    with tempfile.TemporaryDirectory(prefix="asymptote-nextest-") as tmp:
        root = Path(tmp)
        store = root / "store"
        cfg = root / "junit.toml"
        cfg.write_text(f'[store]\ndir = {json.dumps(str(store))}\n\n[profile.default.junit]\npath = "junit.xml"\n', encoding="utf-8")
        parts = list(args)
        split = parts.index("--") if "--" in parts else len(parts)
        cmd = ["cargo", "nextest", "run", *parts[:split], "--tool-config-file", f"asymptote:{cfg}", *parts[split:]]
        completed = subprocess.run(cmd, cwd=cwd, stdout=sys.stderr, check=False)
        xml = next((p for p in sorted(store.rglob("junit.xml")) if p.is_file() and p.stat().st_size > 0), None)
        if xml is not None:
            _emit_xml(xml)
        return completed.returncode


def main(argv: Sequence[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    if not args or args[0] not in ("pytest", "nextest"):
        print("usage: junit_run.py <pytest|nextest> [args...]", file=sys.stderr)
        return 2
    return run_pytest(args[1:]) if args[0] == "pytest" else run_nextest(args[1:])


if __name__ == "__main__":
    raise SystemExit(main())
