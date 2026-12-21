import subprocess
from pathlib import Path

import pytest

from ...errors import DiffError
from ...fixtures import contract
from . import adapter as affected
from . import factory


def test_base_ref_resolution_handles_stacked_prs_ci_pushes_and_local_runs() -> None:
    refs = {"origin/main", "origin/claude/wave-a", "main"}
    exists = refs.__contains__

    # Stacked PR in GitHub Actions: GITHUB_BASE_REF resolves to origin/<base>.
    assert (
        affected.resolve_base_ref(None, {"GITHUB_ACTIONS": "true", "GITHUB_BASE_REF": "claude/wave-a"}, exists)
        == "origin/claude/wave-a"
    )
    # Standard PR targeting main.
    assert (
        affected.resolve_base_ref(None, {"GITHUB_ACTIONS": "true", "GITHUB_BASE_REF": "main"}, exists) == "origin/main"
    )
    with pytest.raises(DiffError, match="--base"):
        affected.resolve_base_ref(None, {"GITHUB_ACTIONS": "true", "GITHUB_BASE_REF": ""}, exists)
    # Explicit --base overrides GITHUB_BASE_REF.
    assert affected.resolve_base_ref("claude/wave-a", {"GITHUB_BASE_REF": "main"}, exists) == "origin/claude/wave-a"
    assert affected.resolve_base_ref("origin/main", {"GITHUB_BASE_REF": "claude/wave-a"}, exists) == "origin/main"
    # Local dev without CI env defaults to origin/main, or main if no origin.
    assert affected.resolve_base_ref(None, {}, exists) == "origin/main"
    assert affected.resolve_base_ref(None, {}, lambda r: r == "main") == "main"


def test_real_git_branch_and_uncommitted_edit_detected_by_dry_run(tmp_path: Path, monkeypatch) -> None:
    """Verify git merge-base diff catches both committed branch edits and local working-tree edits."""
    env = {
        "GIT_AUTHOR_NAME": "test",
        "GIT_AUTHOR_EMAIL": "test@example.com",
        "GIT_COMMITTER_NAME": "test",
        "GIT_COMMITTER_EMAIL": "test@example.com",
        "PATH": subprocess.os.environ.get("PATH", ""),
    }

    def git(*args: str) -> None:
        subprocess.run(["git", *args], cwd=tmp_path, env=env, check=True, capture_output=True, text=True)

    git("init", "-b", "main")
    (tmp_path / "README.md").write_text("base\n", encoding="utf-8")
    (tmp_path / "crates/a/src").mkdir(parents=True)
    (tmp_path / "crates/a/src/lib.rs").write_text("pub fn a() {}\n", encoding="utf-8")
    git("add", ".")
    git("commit", "-m", "init")

    monkeypatch.chdir(tmp_path)
    assert factory.new().changes("main", None).paths == ()
    git("checkout", "-b", "feature")
    (tmp_path / "README.md").write_text("branch edit\n", encoding="utf-8")
    git("add", "README.md")
    git("commit", "-m", "docs")
    # Uncommitted edit in crate a.
    (tmp_path / "crates/a/src/lib.rs").write_text("pub fn a() { let _ = 1; }\n", encoding="utf-8")

    (tmp_path / "new file").touch()
    contract.check(factory.new(), tmp_path)
    with pytest.raises(DiffError, match="merge-base"):
        factory.new().changes("missing-base", None)


@pytest.mark.parametrize("failure", ["merge-base", "diff", "ls-files"])
def test_comparison_failures_never_produce_empty_changes(monkeypatch, failure):
    def git(root, command, *args):
        return subprocess.CompletedProcess(
            args, int(command == failure), "base" if command == "merge-base" else "", "failed"
        )

    monkeypatch.setattr(affected, "_git", git)
    with pytest.raises(DiffError, match=failure):
        affected._git_changed_paths(Path.cwd(), "main")
