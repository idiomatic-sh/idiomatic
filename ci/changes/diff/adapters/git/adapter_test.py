"""What the git adapter of `diff` promises beside the port's contract, proven
against real event histories."""

from __future__ import annotations

import subprocess
from pathlib import Path

import pytest

from ci.changes.diff.adapters.git.adapter import GitDiff
from ci.changes.diff.interface_test import conforms


def test_the_git_adapter_implements_the_port() -> None:
    """It is a `diff` adapter."""
    conforms(GitDiff)


def test_merge_base_push_range_deletion_and_rename(tmp_path: Path) -> None:
    def git(*args):
        return subprocess.check_output(["git", *args], cwd=tmp_path, text=True).strip()

    git("init", "-q", "-b", "main")
    git("config", "user.name", "Test")
    git("config", "user.email", "test@example.com")
    original = tmp_path / "projects/asymptote/old file"
    original.parent.mkdir(parents=True)
    original.write_text("payload")
    git("add", ".")
    git("commit", "-qm", "base")
    base = git("rev-parse", "HEAD")
    git("checkout", "-qb", "topic")
    new = tmp_path / "projects/tastemaker/file"
    new.parent.mkdir()
    original.rename(new)
    git("add", "-A")
    git("commit", "-qm", "move")
    new.unlink()
    (tmp_path / "docs").write_text("later change")
    git("add", "-A")
    git("commit", "-qm", "delete")
    head = git("rev-parse", "HEAD")
    git("checkout", "-q", "main")
    (tmp_path / "unrelated").write_text("only on main")
    git("add", ".")
    git("commit", "-qm", "advance")
    diff = GitDiff(tmp_path)
    assert set(diff.paths(base, "topic~1", merge_base=False)) == {"projects/asymptote/old file", "projects/tastemaker/file"}
    assert set(diff.paths(base, head, merge_base=False)) == {"projects/asymptote/old file", "docs"}
    assert set(diff.paths("main", head, merge_base=True)) == {"projects/asymptote/old file", "docs"}
    assert set(diff.paths("main", head, merge_base=False)) == {"unrelated", "projects/asymptote/old file", "docs"}
    assert diff.paths(head, head, merge_base=False) == ()
    with pytest.raises(subprocess.CalledProcessError):
        diff.paths("0" * 40, head, merge_base=False)
