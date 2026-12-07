"""The `diff` step done through git."""

from __future__ import annotations

import subprocess
from pathlib import Path

from ci.changes.diff.interface import Diff


class GitDiff(Diff):
    """`diff` through git: a pull request's checkout is the merge GitHub makes of it into its branch, so the paths it changes are
    the ones that merge changes against its first parent, the branch's newest commit. Renames count twice, as the path removed
    and the path added, so a file moved out of a product checks that product too."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def paths(self) -> tuple[str, ...]:
        listed = subprocess.run(
            ["git", "diff", "--no-renames", "--name-status", "-z", "HEAD^1", "HEAD"],
            cwd=self.root,
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout
        fields = iter(listed.rstrip("\0").split("\0")) if listed else iter(())
        changes = list(zip(fields, fields, strict=True))
        added = {path for status, path in changes if status == "A"}
        # Git reports the product-root migration as a deletion and an addition. Classify that product under its
        # new path once. Unpaired deletions and other moves still go through the normal path ownership checks.
        return tuple(
            path for status, path in changes
            if not (status == "D" and path.startswith("crates/") and "projects/" + path.removeprefix("crates/") in added)
        )
