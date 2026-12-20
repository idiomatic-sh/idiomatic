"""What the git adapter of `diff` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

import subprocess
from pathlib import Path

from ci.changes.diff.adapters.git.adapter import GitDiff
from ci.changes.diff.interface_test import conforms


def test_the_git_adapter_implements_the_port() -> None:
    """It is a `diff` adapter."""
    conforms(GitDiff)


def test_the_paths_diff_against_origin_main_by_default_a_rename_as_both_paths(monkeypatch) -> None:
    calls = []

    def run(argv, **kwargs):
        calls.append((argv, kwargs["cwd"]))
        return subprocess.CompletedProcess(argv, 0, "A\0projects/ryo/README.md\0D\0README.md\0M\0docs/a b.md\0")

    monkeypatch.setattr(subprocess, "run", run)
    assert GitDiff(Path("/repo")).paths() == ("projects/ryo/README.md", "README.md", "docs/a b.md")
    assert calls == [(["git", "diff", "--no-renames", "--name-status", "-z", "origin/main...HEAD"], Path("/repo"))]


def test_a_stacked_pr_base_ref_diffs_against_origin_base_ref(monkeypatch) -> None:
    calls = []

    def run(argv, **kwargs):
        calls.append((argv, kwargs["cwd"]))
        return subprocess.CompletedProcess(argv, 0, "M\0projects/ryo/crates/engine/src/lib.rs\0")

    monkeypatch.setattr(subprocess, "run", run)
    assert GitDiff(Path("/repo")).paths("perf/wave-a-engine-cpu-rss") == ("projects/ryo/crates/engine/src/lib.rs",)
    assert GitDiff(Path("/repo")).paths("origin/perf/wave-a-engine-cpu-rss") == ("projects/ryo/crates/engine/src/lib.rs",)
    assert GitDiff(Path("/repo")).paths("refs/remotes/origin/main") == ("projects/ryo/crates/engine/src/lib.rs",)
    assert calls == [
        (["git", "diff", "--no-renames", "--name-status", "-z", "origin/perf/wave-a-engine-cpu-rss...HEAD"], Path("/repo")),
        (["git", "diff", "--no-renames", "--name-status", "-z", "origin/perf/wave-a-engine-cpu-rss...HEAD"], Path("/repo")),
        (["git", "diff", "--no-renames", "--name-status", "-z", "refs/remotes/origin/main...HEAD"], Path("/repo")),
    ]


def test_a_merge_that_changes_nothing_has_no_path(monkeypatch) -> None:
    monkeypatch.setattr(subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 0, ""))
    assert GitDiff(Path("/repo")).paths() == ()


def test_a_moved_product_is_classified_at_its_new_root_only_for_the_paired_deletion(monkeypatch) -> None:
    listed = "D\0crates/ryo/file.rs\0A\0projects/ryo/file.rs\0D\0crates/other/file.rs\0A\0crates/mystery/new.rs\0"
    monkeypatch.setattr(subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 0, listed))
    assert GitDiff(Path("/repo")).paths() == ("projects/ryo/file.rs", "crates/other/file.rs", "crates/mystery/new.rs")


def test_a_stacked_pr_selects_only_its_own_changed_paths_in_a_real_git_repo(tmp_path: Path) -> None:
    def git(cwd: Path, *args: str) -> None:
        subprocess.run(
            ["git", "-c", "user.name=t", "-c", "user.email=t@t", *args],
            cwd=cwd,
            check=True,
            capture_output=True,
        )

    origin, work, clone = tmp_path / "origin", tmp_path / "work", tmp_path / "clone"
    git(tmp_path, "init", "-q", "--bare", "-b", "main", str(origin))
    git(tmp_path, "clone", "-q", str(origin), str(work))
    (work / "README.md").write_text("root\n")
    git(work, "add", "-A")
    git(work, "commit", "-q", "-m", "chore: init")
    git(work, "push", "-q", "origin", "HEAD:main")

    # Parent PR branch touches tastemaker only.
    git(work, "switch", "-q", "-c", "perf/wave-a-engine-cpu-rss")
    (work / "projects/tastemaker/src").mkdir(parents=True)
    (work / "projects/tastemaker/src/lib.rs").write_text("parent\n")
    git(work, "add", "-A")
    git(work, "commit", "-q", "-m", "feat: parent")
    git(work, "push", "-q", "origin", "perf/wave-a-engine-cpu-rss")

    # Stacked child PR branch touches ryo only across multiple commits.
    git(work, "switch", "-q", "-c", "perf/wave-b-child")
    (work / "projects/ryo/src").mkdir(parents=True)
    (work / "projects/ryo/src/lib.rs").write_text("child 1\n")
    git(work, "add", "-A")
    git(work, "commit", "-q", "-m", "feat: child 1")
    (work / "projects/ryo/README.md").write_text("child 2\n")
    git(work, "add", "-A")
    git(work, "commit", "-q", "-m", "docs: child 2")
    git(work, "push", "-q", "origin", "perf/wave-b-child")

    # Full-history clone (matching actions/checkout with fetch-depth: 0).
    git(tmp_path, "clone", "-q", "--branch", "perf/wave-b-child", f"file://{origin}", str(clone))
    assert GitDiff(clone).paths("perf/wave-a-engine-cpu-rss") == ("projects/ryo/README.md", "projects/ryo/src/lib.rs")
    assert GitDiff(clone).paths("") == (
        "projects/ryo/README.md",
        "projects/ryo/src/lib.rs",
        "projects/tastemaker/src/lib.rs",
    )

    # Also verify on a GitHub-style synthetic merge commit into the stacked base branch.
    git(clone, "checkout", "-q", "--detach", "origin/perf/wave-a-engine-cpu-rss")
    git(clone, "merge", "-q", "--no-ff", "-m", "Merge child into parent", "origin/perf/wave-b-child")
    assert GitDiff(clone).paths("perf/wave-a-engine-cpu-rss") == ("projects/ryo/README.md", "projects/ryo/src/lib.rs")


def test_push_diffs_the_previous_tip_directly_and_includes_pending_versions(monkeypatch):
    def run(argv, **kwargs):
        if argv[1] == "diff":
            assert argv[-1] == "abc..HEAD"
            return subprocess.CompletedProcess(argv, 0, "M\0projects/ryo/Cargo.toml\0")
        if argv[1] == "tag":
            return subprocess.CompletedProcess(argv, 0, "idiomatic-sh-ryo-v1.0.0\n")
        assert argv[1] == "show"
        return subprocess.CompletedProcess(argv, 0, '[workspace.package]\nversion = "1.0.0"')

    monkeypatch.setattr(subprocess, "run", run)
    diff = GitDiff(Path("/repo"))
    assert diff.paths("abc", push=True) == ("projects/ryo/Cargo.toml",)
    assert diff.pending_versions() == frozenset({"asymptote", "tastemaker"})
