"""The `diff` step done through git."""

from __future__ import annotations

import subprocess
from pathlib import Path

from ci.changes.diff.interface import Diff


def _base_ref(base: str) -> str:
    """The remote tracking ref for `base`, falling back to `origin/main` when empty."""
    target = base.strip() or "main"
    if target.startswith(("origin/", "refs/")):
        return target
    return f"origin/{target}"


class GitDiff(Diff):
    """`diff` through git: compares `origin/<base>...HEAD` (merge-base diff against the PR's base branch, falling back to
    `origin/main`) so stacked PRs targeting another feature branch select only the paths introduced by that PR alone.
    Renames count twice, as the path removed and the path added, so a file moved out of a product checks that product too."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def paths(self, base: str = "") -> tuple[str, ...]:
        listed = subprocess.run(
            ["git", "diff", "--no-renames", "--name-status", "-z", f"{_base_ref(base)}...HEAD"],
            cwd=self.root,
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout
        fields = iter(listed.rstrip("\0").split("\0")) if listed else iter(())
        changes = list(zip(fields, fields, strict=True))
        added = {path for status, path in changes if status == "A"}
        reclassified = any(path == "ci/changes/use_case.py" for _, path in changes)
        # Git reports the product-root migration as a deletion and an addition. Classify that product under its
        # new path once. When a PR retires a top-level file alongside removing it from `ci/changes/use_case.py`,
        # the updated classification file is itself shared and already in the diff; omit the deleted top-level name
        # so `place()` does not reject a file the PR just retired.
        return tuple(
            path
            for status, path in changes
            if not (status == "D" and path.startswith("crates/") and "projects/" + path.removeprefix("crates/") in added)
            and not (status == "D" and reclassified and "/" not in path)
        )
