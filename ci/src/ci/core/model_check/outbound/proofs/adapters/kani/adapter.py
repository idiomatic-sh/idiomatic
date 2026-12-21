"""Run Kani for the current product's workspace members with tests/kani/main.rs."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from pathlib import Path

from ci.core.model_check.domain.requests.types import Evidence, Proofs

from ...errors import ProofsError
from ...interface import ProofsOutboundPort

VERIFIED = re.compile(r"^Complete - [1-9][0-9]* successfully verified harness(?:es)?\b", re.MULTILINE)


def packages(metadata: dict) -> list[str]:
    members = set(metadata["workspace_members"])
    selected = []
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        source = Path(package["manifest_path"]).parent / "tests/kani/main.rs"
        if any(
            target["name"] == "kani" and "test" in target["kind"] and Path(target["src_path"]) == source
            for target in package["targets"]
        ):
            selected.append(package["name"])
    return selected


class KaniAdapter(ProofsOutboundPort):
    def subjects(self, request: Proofs) -> tuple[int, tuple[str, ...]]:
        try:
            metadata = subprocess.run(
                ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
                stdout=subprocess.PIPE,
                check=False,
            )
            if metadata.returncode:
                return metadata.returncode, ()
            selected = packages(json.loads(metadata.stdout))
            if not selected:
                print("kani: no workspace test target at tests/kani/main.rs", file=sys.stderr)
            return 0, tuple(selected)
        except OSError as error:
            raise ProofsError("Could not run proofs") from error

    def verify(self, subject: str) -> Evidence:
        try:
            # sccache does not preserve Kani's symbol tables and metadata.
            env = {**os.environ, "RUSTC_WRAPPER": "", "CARGO_BUILD_RUSTC_WRAPPER": ""}
            if home := os.environ.get("MODEL_CHECK_HOME"):
                env["KANI_HOME"] = os.path.expanduser(home)
            print(f"Checking Kani proofs in {subject}", file=sys.stderr, flush=True)
            result = subprocess.run(
                ["cargo", "kani", "--locked", "--test", "kani", "-p", subject],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            print(result.stdout, end="", flush=True)
            print(result.stderr, end="", file=sys.stderr, flush=True)
            verified = bool(VERIFIED.search(result.stdout) or VERIFIED.search(result.stderr))
            if result.returncode:
                print(f"kani: {subject} exited with {result.returncode}", file=sys.stderr)
            elif not verified:
                print(f"kani: {subject} verified no harnesses or reported no verification summary", file=sys.stderr)
            return Evidence(result.returncode, verified)
        except OSError as error:
            raise ProofsError("Could not run proofs") from error
