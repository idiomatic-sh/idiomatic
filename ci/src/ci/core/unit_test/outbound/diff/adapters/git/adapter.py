import os
import subprocess
from collections.abc import Callable, Mapping
from pathlib import Path

from ...errors import DiffError
from ...interface import DiffOutboundPort
from ...types import Changes


def resolve_base_ref(
    explicit_base: str | None,
    env: Mapping[str, str],
    ref_exists: Callable[[str], bool],
) -> str:
    """Resolve a comparison base or require an explicit selection."""
    if explicit_base:
        candidate = explicit_base.strip()
        if ref_exists(candidate):
            return candidate
        if not candidate.startswith("origin/") and ref_exists(f"origin/{candidate}"):
            return f"origin/{candidate}"
        return candidate

    gh_base = env.get("GITHUB_BASE_REF", "").strip()
    if gh_base:
        if not gh_base.startswith("origin/") and ref_exists(f"origin/{gh_base}"):
            return f"origin/{gh_base}"
        return gh_base

    if env.get("GITHUB_ACTIONS", "").lower() == "true":
        raise DiffError("Missing pull request base. Specify --base or --all.")

    for default in ("origin/main", "main"):
        if ref_exists(default):
            return default
    raise DiffError("No local comparison base. Specify --base or --all.")


def _git(repo_dir: Path, *args: str) -> subprocess.CompletedProcess[str]:
    try:
        return subprocess.run(["git", *args], cwd=repo_dir, capture_output=True, text=True, check=False)
    except OSError as error:
        raise DiffError(f"git {args[0]} failed: {error}") from error


def _git_repo_root(cwd: Path) -> Path:
    done = _git(cwd, "rev-parse", "--show-toplevel")
    if done.returncode != 0:
        raise DiffError(f"git rev-parse --show-toplevel failed: {done.stderr.strip()}")
    return Path(done.stdout.strip()).resolve()


def _git_ref_exists(repo_root: Path, ref: str) -> bool:
    result = _git(repo_root, "rev-parse", "--verify", "--quiet", "--end-of-options", f"{ref}^{{commit}}")
    if result.returncode not in (0, 1):
        raise DiffError(f"git rev-parse failed: {result.stderr.strip()}")
    return result.returncode == 0


def _output(root: Path, *args: str) -> str:
    done = _git(root, *args)
    if done.returncode:
        raise DiffError(f"git {args[0]} failed (exit {done.returncode}): {done.stderr.strip()}")
    return done.stdout


def _git_changed_paths(root: Path, base_ref: str) -> tuple[str, ...]:
    base = _output(root, "merge-base", "--", base_ref, "HEAD").strip()
    if not base:
        raise DiffError(f"git merge-base returned no commit for {base_ref}")
    diff = _output(root, "diff", "--name-only", "--no-renames", "-z", base)
    untracked = _output(root, "ls-files", "--others", "--exclude-standard", "-z")
    return tuple(sorted(set(diff.split("\0") + untracked.split("\0")) - {""}))


WORKSPACE_INPUTS = frozenset({".github/workflows/check.yml"})


class GitAdapter(DiffOutboundPort):
    def changes(self, base: str | None, files: tuple[str, ...] | None) -> Changes:
        root = _git_repo_root(Path.cwd())
        if files is not None:
            return Changes(root, files, WORKSPACE_INPUTS)
        if base and base.strip().startswith("-"):
            raise ValueError("A base revision must not start with a dash")
        ref = resolve_base_ref(base, os.environ, lambda value: _git_ref_exists(root, value))
        return Changes(root, _git_changed_paths(root, ref), WORKSPACE_INPUTS)
