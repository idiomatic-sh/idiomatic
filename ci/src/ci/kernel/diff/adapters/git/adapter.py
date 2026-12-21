from __future__ import annotations

import os
import subprocess
from pathlib import Path

from ...domain.types import ChangedPath, DiffRange
from ...errors import DiffError
from ...interface import DiffOutboundPort
from ...types import DiffResult

_REPOSITORY_OVERRIDES = {
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
}


class GitAdapter(DiffOutboundPort):
    def __init__(self, repository: Path) -> None:
        self._repository = repository

    def _git(self, *args: str) -> bytes:
        env = os.environ.copy()
        for name in _REPOSITORY_OVERRIDES:
            env.pop(name, None)
        return subprocess.run(
            ["git", *args],
            cwd=self._repository,
            env=env,
            capture_output=True,
            check=True,
        ).stdout

    def _tree(self, revision: str) -> str:
        tree = self._git("rev-parse", "--verify", "--end-of-options", f"{revision}^{{tree}}")
        return tree.decode("ascii").strip()

    def diff(self, revisions: DiffRange) -> DiffResult:
        try:
            output = self._git(
                "diff",
                "--name-only",
                "-z",
                "--no-renames",
                "--no-ext-diff",
                "--no-relative",
                "--end-of-options",
                self._tree(revisions.base),
                self._tree(revisions.head),
                "--",
            )
        except (OSError, subprocess.CalledProcessError) as error:
            raise DiffError(f"Cannot compare {revisions.base} and {revisions.head}") from error

        names = output.split(b"\0")
        return DiffResult(tuple(ChangedPath(os.fsdecode(name)) for name in sorted(names) if name))

    def branch_changes(self, revisions: DiffRange) -> tuple[tuple[str, str], ...]:
        try:
            raw = self._git(
                "diff",
                "--no-renames",
                "--name-status",
                "-z",
                "--no-relative",
                "--no-ext-diff",
                "--end-of-options",
                f"{revisions.base}...{revisions.head}",
                "--",
            )
        except (OSError, subprocess.CalledProcessError) as error:
            raise DiffError(f"Cannot compare {revisions.base} and {revisions.head}") from error
        fields = iter(os.fsdecode(raw).removesuffix("\0").split("\0")) if raw else iter(())
        return tuple(zip(fields, fields, strict=True))
