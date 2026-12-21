"""Run each fuzz/Cargo.toml binary from the product root, reusing fuzz/corpus/<target>."""

from __future__ import annotations

import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import tomllib
from ci.core.fuzz.domain.requests.types import Corpus, Outcome

from ...errors import CorpusError
from ...interface import CorpusOutboundPort


def nightly() -> str:
    root = Path(__file__).resolve().parents[9]
    manifest = tomllib.loads((root / "projects/ryo/Cargo.toml").read_text(encoding="utf-8"))
    return manifest["workspace"]["metadata"]["api"]["nightly"]


def targets(manifest: dict) -> list[str]:
    names = [binary["name"] for binary in manifest.get("bin", [])]
    if not names or any(not isinstance(name, str) or not name or name.startswith("-") for name in names):
        raise ValueError("expected nonempty [[bin]] target names")
    if len(names) != len(set(names)):
        raise ValueError("expected distinct [[bin]] target names")
    return names


def campaign(seconds: int) -> Outcome:
    manifest = Path("fuzz/Cargo.toml")
    try:
        names = targets(tomllib.loads(manifest.read_text(encoding="utf-8")))
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"{manifest}: {error}", file=sys.stderr)
        return Outcome((1,), ())

    toolchain = f"+{nightly()}"

    def run(target: str) -> int:
        # cargo-fuzz owns the default corpus and artifact directories for each target.
        print(f"Fuzzing {target} for {seconds}s", file=sys.stderr, flush=True)
        command = ["cargo", toolchain, "fuzz", "run", target, "--", f"-max_total_time={seconds}"]
        result = subprocess.run(command, check=False)
        if result.returncode:
            print(f"fuzz: {target} exited with {result.returncode}", file=sys.stderr)
        return result.returncode

    with ThreadPoolExecutor(max_workers=os.cpu_count() or 1) as pool:
        codes = tuple(pool.map(run, names))
    artifacts = tuple(path.as_posix() for path in sorted(Path("fuzz/artifacts").rglob("*")) if path.is_file())
    return Outcome(codes, artifacts)


class CargoAdapter(CorpusOutboundPort):
    def run(self, request: Corpus) -> Outcome:
        try:
            return campaign(request.seconds)
        except OSError as error:
            raise CorpusError("Could not run corpus") from error

    def report_crash(self, path: str) -> None:
        try:
            print(f"fuzz: crash artifact found at {path}", file=sys.stderr)
        except OSError as error:
            raise CorpusError("Could not run corpus") from error
