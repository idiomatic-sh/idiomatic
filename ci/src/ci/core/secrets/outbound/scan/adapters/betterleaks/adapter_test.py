"""Exercise the same Betterleaks commands as the staged hook and the PR repository job."""

from __future__ import annotations

import hashlib
import shutil
import subprocess
from pathlib import Path

import pytest
import tomllib
from ci.core.secrets.outbound.scan.adapters.betterleaks import factory
from ci.core.secrets.outbound.scan.fixtures import contract

ROOT = Path(__file__).resolve().parents[9]
MANIFEST = tomllib.loads((ROOT / "asymptote.toml").read_text())
TOOLS = {tool["id"]: tool for tool in MANIFEST["tools"]}
RECORD = "projects/ryo/crates/languages/providers/adapters/python/benchmarks/linters/ruff/results/run/summary.json"
DIGEST = hashlib.sha256(b"planted").hexdigest()
TOKEN = "ghp_" + DIGEST[:36]


def git(path: Path, *args: str) -> None:
    subprocess.run(
        ["git", "-c", "user.name=t", "-c", "user.email=t@t", *args], cwd=path, check=True, capture_output=True
    )


@pytest.fixture
def repo(tmp_path: Path) -> Path:
    git(tmp_path, "init", "-q", "-b", "main")
    # The real hook selects both the root repository group and a member's lint group.
    for name in (".betterleaks.toml", "asymptote.toml", "projects/asymptote/asymptote.toml"):
        (tmp_path / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(ROOT / name, tmp_path / name)
    shutil.copytree(ROOT / "ci/src", tmp_path / "ci/src", ignore=shutil.ignore_patterns("__pycache__"))
    for name in ("pyproject.toml", "uv.lock"):
        shutil.copy(ROOT / "ci" / name, tmp_path / "ci" / name)
    git(tmp_path, "add", ".")
    git(tmp_path, "commit", "-qm", "chore: settings")
    return tmp_path


def scan(path: Path, identity: str = "betterleaks") -> int:
    command = list(TOOLS[identity]["run"])
    command[command.index("--project") + 1] = str(ROOT / "ci")
    return subprocess.run(command, cwd=path, check=False).returncode


def test_the_repository_passes_with_the_checked_in_config() -> None:
    assert scan(ROOT) == 0


@pytest.mark.parametrize(
    "key",
    [
        "jwt.secret",
        "api.token",
        "aws/secret_access_key",
        "stripe/api_key",
        "wallet.key",
        "vault/prod/secret",
        "vault/prod/jwt_secret",
        "stripe/live/api_key",
        "aws/prod/secret_access_key",
    ],
)
def test_a_planted_secret_is_found_even_in_a_record_folder(tmp_path: Path, key: str) -> None:
    shutil.copy(ROOT / ".betterleaks.toml", tmp_path)
    record = tmp_path / RECORD
    record.parent.mkdir(parents=True)
    record.write_text(f'{{\n  "{key}": "{DIGEST}"\n}}\n')
    assert scan(tmp_path) == 1


def test_a_recorded_digest_is_let_through_only_in_a_record_folder(repo: Path) -> None:
    record = repo / RECORD
    record.parent.mkdir(parents=True)
    record.write_text(
        f'{{\n  "crates/core/src/key.rs": "{DIGEST}",\n  "python/ruff/sequence-index-accesses": "{DIGEST}"\n}}\n'
    )
    assert scan(repo) == 0
    record.rename(repo / "settings.json")
    assert scan(repo) == 1


@pytest.mark.parametrize("marker", ["# gitleaks:allow", "# betterleaks:allow"])
@pytest.mark.parametrize("identity", ["betterleaks", "betterleaks-commits"])
def test_inline_allow_markers_cannot_hide_a_secret(repo: Path, marker: str, identity: str) -> None:
    (repo / "settings").write_text(f"token={TOKEN} {marker}\n")
    git(repo, "add", "settings")
    git(repo, "commit", "-qm", "feat: add settings")
    assert scan(repo, identity) == 1


def test_pr_checks_detect_and_redact_a_secret_only_in_a_commit_message(
    repo: Path, capfd: pytest.CaptureFixture[str]
) -> None:
    git(repo, "commit", "--allow-empty", "-qm", "chore: update settings", "-m", f"token={TOKEN}")
    assert scan(repo) == 0
    assert scan(repo, "betterleaks-commits") == 1
    out, err = capfd.readouterr()
    assert "github-pat" in out + err and "REDACTED" in out + err
    assert TOKEN not in out + err


def test_pr_checks_find_a_secret_deleted_before_the_tip(repo: Path) -> None:
    assert TOOLS["betterleaks-commits"]["groups"] == ["repository-check"]
    assert scan(repo, "betterleaks-commits") == 0
    (repo / "settings").write_text(f"token={TOKEN}\n")
    git(repo, "add", "settings")
    git(repo, "commit", "-qm", "feat: add settings")
    git(repo, "rm", "settings")
    git(repo, "commit", "-qm", "fix: remove settings")
    assert scan(repo) == 0  # Loose objects in .git are not working-tree files.
    assert scan(repo, "betterleaks-commits") == 1


def test_a_shallow_checkout_cannot_pass_the_commit_scan(repo: Path) -> None:
    clone = repo / "shallow"
    git(repo, "clone", "--depth=1", repo.as_uri(), str(clone))
    assert scan(clone, "betterleaks-commits") == 2


def test_pre_commit_blocks_the_staged_secret_even_after_an_unstaged_fix(
    repo: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    # The hook installs the staged checkout. Keep its editable install out of the caller's environment.
    monkeypatch.delenv("UV_PROJECT_ENVIRONMENT", raising=False)
    assert TOOLS["betterleaks"]["groups"] == ["repository"]
    assert "repository" in MANIFEST["hooks"]["pre-commit"]
    settings = repo / "settings"
    settings.write_text(f"token={TOKEN}\n")
    git(repo, "add", "settings")
    settings.write_text("clean\n")
    command = ["asymptote", "check", "--hook", "pre-commit", "--tool", "betterleaks"]
    blocked = subprocess.run(command, cwd=repo, capture_output=True, text=True, check=False)
    assert "github-pat" in blocked.stderr and "REDACTED" in blocked.stderr
    assert blocked.returncode != 0
    assert TOKEN not in blocked.stdout + blocked.stderr
    git(repo, "add", "settings")
    subprocess.run(command, cwd=repo, check=True)


def test_contract(monkeypatch):
    import subprocess

    def run(args, **kwargs):
        if args[0] == "git":
            return subprocess.CompletedProcess(args, 0, "false")
        return subprocess.CompletedProcess(args, 37)

    monkeypatch.setattr(subprocess, "run", run)
    contract.check(factory.new())
