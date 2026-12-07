"""Read both sides of path moves from the Git commit range supplied by the event."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path

from ci.changes.diff.interface import Diff


class GitDiff(Diff):
    """Read a PR from its merge base or a push between its original tips."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def paths(self, base: str, head: str, *, merge_base: bool) -> tuple[str, ...]:
        options = ["--merge-base"] if merge_base else []
        listed = subprocess.run(
            ["git", "diff", "--name-only", "--no-renames", "-z", *options, "--end-of-options", base, head, "--"],
            cwd=self.root,
            check=True,
            stdout=subprocess.PIPE,
        ).stdout
        return tuple(os.fsdecode(path) for path in listed.split(b"\0") if path)
