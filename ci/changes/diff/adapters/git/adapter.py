"""The `diff` step done through git."""

from __future__ import annotations

import subprocess
from pathlib import Path

from ci.changes.diff.interface import Diff
from ci.tag.manifest.adapters.git.adapter import GitManifest
from ci.tag.use_case import PRODUCTS, tag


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

    def paths(self, base: str = "", *, push: bool = False) -> tuple[str, ...]:
        listed = subprocess.run(
            ["git", "diff", "--no-renames", "--name-status", "-z", f"{base}..HEAD" if push else f"{_base_ref(base)}...HEAD"],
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

    def pending_versions(self) -> frozenset[str]:
        """Full-history checkout includes tags. A later green push can release an earlier pending bump."""
        tags = subprocess.run(
            ["git", "tag", "--list"], cwd=self.root, check=True, capture_output=True, text=True
        ).stdout.splitlines()
        manifest = GitManifest(self.root)
        return frozenset(
            product for product in PRODUCTS
            if (version := manifest.version(product, "HEAD")) is None or tag(product, version) not in tags
        )
