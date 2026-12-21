"""The `diff` step done through git."""

from __future__ import annotations

from ci.core.changed_scope.outbound.diff.interface import DiffOutboundPort as Diff
from ci.kernel.diff.domain.types import DiffRange
from ci.kernel.diff.interface import DiffOutboundPort


def _base_ref(base: str) -> str:
    """The remote tracking ref for `base`, falling back to `origin/main` when empty."""
    target = base.strip() or "main"
    if target.startswith(("origin/", "refs/")):
        return target
    return f"origin/{target}"


class GitAdapter(Diff):
    """`diff` through git: compares `origin/<base>...HEAD` (merge-base diff against the PR's base branch, falling back to
    `origin/main`) so stacked PRs targeting another feature branch select only the paths introduced by that PR alone.
    Renames count twice, as the path removed and the path added, so a file moved out of a product checks that product too."""

    def __init__(self, diff: DiffOutboundPort) -> None:
        self.diff = diff

    def paths(self, base: str = "") -> tuple[str, ...]:
        changes = self.diff.branch_changes(DiffRange(_base_ref(base), "HEAD"))
        return tuple(path for _, path in changes)
