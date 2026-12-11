"""Run `cargo nextest` once on the exact cargo-metadata reverse-dependency closure of changed files.

In a Rust workspace, editing one crate only needs tests for that crate and its transitive reverse dependents
(across normal, dev, and build dependencies, including transitive non-member local path dependencies). Shared CI
test-defining inputs and any unmatched file inside the workspace root fail closed to `--workspace`, except an
explicit allowlist of non-code files (`*.md`, `LICENSE`, `CHANGELOG.md`, `.asymptote/operations/*.lock`).
"""

from __future__ import annotations

import argparse
import json
import os
import shlex
import subprocess
import sys
from collections import deque
from collections.abc import Callable, Iterable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

if not __package__:
    _REPO_ROOT = str(Path(__file__).resolve().parents[3])
    if _REPO_ROOT not in sys.path:
        sys.path.insert(0, _REPO_ROOT)

from ci.scripts.checks.junit_run import EMPTY_JUNIT_XML, run_nextest  # noqa: E402

REPO_WORKSPACE_TRIGGERS = frozenset(
    {
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "tools/install.py",
        ".github/workflows/check.yml",
    }
)
REPO_WORKSPACE_TRIGGER_PREFIXES = ("ci/scripts/checks/", ".cargo/")
WORKSPACE_NON_CODE_FILENAMES = frozenset({"LICENSE", "CHANGELOG.md"})
EXCLUDED_NEXTEST_BINARIES = frozenset({"bdd", "distribution"})


@dataclass(frozen=True)
class WorkspaceGraph:
    """Workspace members, reverse-dependency edges, external path dependencies, and nextest-runnable packages."""

    workspace_root: Path
    members: dict[str, Path]
    rdeps: dict[str, frozenset[str]]
    external_path_rdeps: dict[Path, frozenset[str]]
    testable: frozenset[str]


@dataclass(frozen=True)
class Selection:
    """Decision for one invocation: run `--workspace`, run specific `-p` packages once, or skip."""

    mode: str
    packages: tuple[str, ...]
    direct: tuple[str, ...]
    reason: str


def has_nextest_targets(package: Mapping[str, object]) -> bool:
    """Whether `package` declares at least one target that `cargo nextest` lists and runs."""
    targets = package.get("targets")
    if targets is None:
        return True
    if not isinstance(targets, list):
        return False
    for target in targets:
        if not isinstance(target, Mapping):
            continue
        kinds = target.get("kind") or []
        if "bench" in kinds:
            continue
        if target.get("name") in EXCLUDED_NEXTEST_BINARIES:
            continue
        if target.get("test") is True:
            return True
    return False


def load_graph(metadata: Mapping[str, object]) -> WorkspaceGraph:
    """Build the workspace package directory map and exact reverse-dependency graph from `cargo metadata`.

    Traverses every local (`source is None`) package in `metadata["packages"]` and `metadata["resolve"]` so
    transitive non-member path dependencies (such as a local helper crate depending on `instrumentation/interface`)
    are never missed.
    """
    workspace_root = Path(str(metadata["workspace_root"])).resolve()
    member_ids = {str(mid) for mid in metadata["workspace_members"]}  # type: ignore[union-attr]
    all_packages: Sequence[Mapping[str, object]] = metadata["packages"]  # type: ignore[assignment]

    members: dict[str, Path] = {}
    id_to_member: dict[str, str] = {}
    member_name_to_id: dict[str, str] = {}
    local_dir_by_id: dict[str, Path] = {}
    dir_to_local_id: dict[Path, str] = {}
    testable: set[str] = set()

    local_packages: list[Mapping[str, object]] = []
    for pkg in all_packages:
        pkg_id = str(pkg["id"])
        is_member = pkg_id in member_ids
        if not is_member and pkg.get("source") is not None:
            continue
        local_packages.append(pkg)
        pkg_dir = Path(str(pkg["manifest_path"])).resolve().parent
        local_dir_by_id[pkg_id] = pkg_dir
        dir_to_local_id[pkg_dir] = pkg_id
        if is_member:
            name = str(pkg["name"])
            members[name] = pkg_dir
            id_to_member[pkg_id] = name
            member_name_to_id[name] = pkg_id
            if has_nextest_targets(pkg):
                testable.add(name)

    local_rdeps: dict[str, set[str]] = {pkg_id: set() for pkg_id in local_dir_by_id}
    unresolved_external: dict[Path, set[str]] = {}

    resolve = metadata.get("resolve")
    if isinstance(resolve, Mapping):
        for node in resolve.get("nodes") or []:
            if not isinstance(node, Mapping):
                continue
            dependent_id = str(node["id"])
            if dependent_id not in local_rdeps:
                continue
            dep_ids: set[str] = {str(dep_id) for dep_id in node.get("dependencies") or []}
            for dep_entry in node.get("deps") or []:
                if isinstance(dep_entry, Mapping) and "pkg" in dep_entry:
                    dep_ids.add(str(dep_entry["pkg"]))
            for dep_id in dep_ids:
                if dep_id in local_rdeps:
                    local_rdeps[dep_id].add(dependent_id)

    for pkg in local_packages:
        dependent_id = str(pkg["id"])
        for dep in pkg.get("dependencies") or []:
            if not isinstance(dep, Mapping):
                continue
            dep_path = dep.get("path")
            if dep_path:
                resolved = Path(str(dep_path)).resolve()
                target_id = dir_to_local_id.get(resolved)
                if target_id is not None:
                    local_rdeps[target_id].add(dependent_id)
                else:
                    unresolved_external.setdefault(resolved, set()).add(dependent_id)
                continue
            if not isinstance(resolve, Mapping):
                dep_name = str(dep["name"])
                target_id = member_name_to_id.get(dep_name)
                if target_id is not None:
                    local_rdeps[target_id].add(dependent_id)

    def _nearest_members(start_ids: Iterable[str], *, include_self: bool) -> frozenset[str]:
        found: set[str] = set()
        queue: deque[str] = deque()
        seen: set[str] = set()
        for start in start_ids:
            if include_self:
                if start not in seen:
                    seen.add(start)
                    queue.append(start)
            else:
                for nxt in local_rdeps.get(start, ()):
                    if nxt not in seen:
                        seen.add(nxt)
                        queue.append(nxt)
        while queue:
            cur = queue.popleft()
            if cur in id_to_member:
                found.add(id_to_member[cur])
                continue
            for nxt in local_rdeps.get(cur, ()):
                if nxt not in seen:
                    seen.add(nxt)
                    queue.append(nxt)
        return frozenset(found)

    rdeps: dict[str, frozenset[str]] = {}
    for name, m_id in member_name_to_id.items():
        rdeps[name] = _nearest_members((m_id,), include_self=False) - {name}

    external_mut: dict[Path, set[str]] = {}
    for pkg_id, pkg_dir in local_dir_by_id.items():
        if pkg_id in id_to_member:
            continue
        owners = _nearest_members((pkg_id,), include_self=False)
        if owners:
            external_mut.setdefault(pkg_dir, set()).update(owners)
    for ext_dir, dep_ids in unresolved_external.items():
        owners = _nearest_members(dep_ids, include_self=True)
        if owners:
            external_mut.setdefault(ext_dir, set()).update(owners)

    return WorkspaceGraph(
        workspace_root=workspace_root,
        members=members,
        rdeps=rdeps,
        external_path_rdeps={path: frozenset(deps) for path, deps in external_mut.items()},
        testable=frozenset(testable),
    )


def reverse_closure(starts: Iterable[str], rdeps: Mapping[str, frozenset[str]]) -> tuple[str, ...]:
    """Return `starts` union all transitive reverse dependents, sorted deterministically."""
    visited: set[str] = set(starts)
    queue: deque[str] = deque(visited)
    while queue:
        current = queue.popleft()
        for dependent in rdeps.get(current, ()):
            if dependent not in visited:
                visited.add(dependent)
                queue.append(dependent)
    return tuple(sorted(visited))


def is_repo_workspace_trigger(repo_rel_posix: str) -> bool:
    """Whether a repository-level shared test-defining file requires a safe `--workspace` run."""
    return repo_rel_posix in REPO_WORKSPACE_TRIGGERS or repo_rel_posix.startswith(REPO_WORKSPACE_TRIGGER_PREFIXES)


def is_non_code_workspace_file(ws_rel_posix: str) -> bool:
    """Explicit allowlist of non-code files inside a product workspace root that never affect Rust tests."""
    path = PurePosixPath(ws_rel_posix)
    if path.suffix.lower() == ".md":
        return True
    if path.name in WORKSPACE_NON_CODE_FILENAMES:
        return True
    return ws_rel_posix.startswith(".asymptote/operations/") and ws_rel_posix.endswith(".lock")


def is_workspace_trigger(ws_rel_posix: str) -> bool:
    """Whether a non-member file inside the workspace root requires a safe `--workspace` fallback (fail closed)."""
    return not is_non_code_workspace_file(ws_rel_posix)


def _match_prefix(abs_path: Path, candidates: Sequence[tuple[Path, tuple[str, ...]]]) -> tuple[str, ...] | None:
    for directory, owners in candidates:
        if abs_path == directory or abs_path.is_relative_to(directory):
            return owners
    return None


def _resolve_changed_path(
    raw_path: str,
    repo_root: Path,
    workspace_root: Path,
    candidates: Sequence[tuple[Path, tuple[str, ...]]],
    *,
    allow_workspace_relative: bool,
) -> Path:
    path = Path(raw_path)
    if path.is_absolute():
        return path.resolve()
    repo_candidate = (repo_root / path).resolve()
    if not allow_workspace_relative or workspace_root == repo_root:
        return repo_candidate
    if _match_prefix(repo_candidate, candidates) is not None:
        return repo_candidate
    if repo_candidate.is_relative_to(workspace_root):
        return repo_candidate
    repo_rel = repo_candidate.relative_to(repo_root).as_posix() if repo_candidate.is_relative_to(repo_root) else ""
    if is_repo_workspace_trigger(repo_rel) or repo_candidate.exists():
        return repo_candidate
    ws_candidate = (workspace_root / path).resolve()
    if _match_prefix(ws_candidate, candidates) is not None or ws_candidate.exists():
        return ws_candidate
    return repo_candidate


def select_targets(
    graph: WorkspaceGraph,
    repo_root: Path,
    changed_paths: Iterable[str],
    *,
    allow_workspace_relative: bool = False,
) -> Selection:
    """Map changed paths to `--workspace`, an exact reverse-dependency package list, or `skip`."""
    resolved_repo = repo_root.resolve()
    # Longest directory prefix first so nested workspace crates or path dependencies win unambiguously.
    candidates: list[tuple[Path, tuple[str, ...]]] = [
        *((directory, (name,)) for name, directory in graph.members.items()),
        *((directory, tuple(sorted(owners))) for directory, owners in graph.external_path_rdeps.items()),
    ]
    candidates.sort(key=lambda item: len(item[0].parts), reverse=True)

    direct: set[str] = set()
    for raw in changed_paths:
        cleaned = raw.strip()
        if not cleaned:
            continue
        abs_path = _resolve_changed_path(
            cleaned,
            resolved_repo,
            graph.workspace_root,
            candidates,
            allow_workspace_relative=allow_workspace_relative,
        )
        if abs_path.is_relative_to(resolved_repo):
            repo_rel = abs_path.relative_to(resolved_repo).as_posix()
            if is_repo_workspace_trigger(repo_rel):
                return Selection(mode="workspace", packages=(), direct=(), reason=f"shared CI/toolchain config changed: {repo_rel}")

        matched = _match_prefix(abs_path, candidates)
        if matched is not None:
            direct.update(matched)
            continue

        if abs_path.is_relative_to(graph.workspace_root):
            ws_rel = abs_path.relative_to(graph.workspace_root).as_posix()
            if is_workspace_trigger(ws_rel):
                return Selection(mode="workspace", packages=(), direct=(), reason=f"workspace config changed: {ws_rel}")

    if not direct:
        return Selection(mode="skip", packages=(), direct=(), reason="no workspace Rust packages changed")

    closure = reverse_closure(direct, graph.rdeps)
    runnable = tuple(pkg for pkg in closure if pkg in graph.testable)
    direct_sorted = tuple(sorted(direct))
    if not runnable:
        return Selection(
            mode="skip",
            packages=(),
            direct=direct_sorted,
            reason=f"changed packages ({', '.join(direct_sorted)}) have no runnable nextest targets",
        )
    return Selection(
        mode="packages",
        packages=runnable,
        direct=direct_sorted,
        reason=f"{len(direct_sorted)} directly changed -> {len(runnable)} affected workspace packages",
    )


def resolve_base_ref(
    explicit_base: str | None,
    env: Mapping[str, str],
    ref_exists: Callable[[str], bool],
) -> str | None:
    """Resolve the git base ref to diff against, or None when `--workspace` should run instead."""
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
        return None

    for default in ("origin/main", "main"):
        if ref_exists(default):
            return default
    return None


def build_nextest_command(selection: Selection, extra_args: Sequence[str] = ()) -> list[str] | None:
    """Build the single `cargo nextest run` invocation for `selection`, or None when skipping."""
    if selection.mode == "skip":
        return None
    if selection.mode == "workspace":
        return ["cargo", "nextest", "run", "--workspace", "--locked", "--all-features", "--no-tests=fail", *extra_args]
    command = ["cargo", "nextest", "run", "--locked", "--all-features", "--no-tests=pass"]
    for package in selection.packages:
        command.extend(["-p", package])
    command.extend(extra_args)
    return command


def _git(repo_dir: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(["git", *args], cwd=repo_dir, capture_output=True, text=True, check=False)


def _git_repo_root(cwd: Path) -> Path:
    done = _git(cwd, "rev-parse", "--show-toplevel")
    if done.returncode != 0:
        raise RuntimeError(f"git rev-parse --show-toplevel failed: {done.stderr.strip()}")
    return Path(done.stdout.strip()).resolve()


def _git_ref_exists(repo_root: Path, ref: str) -> bool:
    return _git(repo_root, "rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}").returncode == 0


def _git_changed_paths(repo_root: Path, base_ref: str) -> list[str] | None:
    merge_base = _git(repo_root, "merge-base", base_ref, "HEAD")
    if merge_base.returncode != 0:
        return None
    base_commit = merge_base.stdout.strip()
    if not base_commit:
        return None
    diff = _git(repo_root, "diff", "--name-only", "--no-renames", "-z", base_commit)
    if diff.returncode != 0:
        return None
    paths = [entry for entry in diff.stdout.split("\0") if entry]
    untracked = _git(repo_root, "ls-files", "--others", "--exclude-standard", "-z")
    if untracked.returncode == 0:
        paths.extend(entry for entry in untracked.stdout.split("\0") if entry)
    return sorted(set(paths))


def _load_cargo_metadata(cwd: Path) -> dict[str, object]:
    done = subprocess.run(
        ["cargo", "metadata", "--locked", "--format-version", "1"],
        cwd=cwd,
        capture_output=True,
        text=True,
        check=False,
    )
    if done.returncode != 0:
        raise RuntimeError(f"cargo metadata failed: {done.stderr.strip()}")
    return json.loads(done.stdout)


def parse_args(argv: Sequence[str]) -> tuple[argparse.Namespace, tuple[str, ...]]:
    """Split optional `-- extra nextest args` and parse runner options."""
    if "--" in argv:
        split = argv.index("--")
        own_argv = list(argv[:split])
        extra = tuple(argv[split + 1 :])
    else:
        own_argv = list(argv)
        extra = ()
    parser = argparse.ArgumentParser(
        prog="affected_nextest.py",
        description="Run cargo nextest once on only the workspace crates affected by git changes.",
    )
    parser.add_argument("--base", default=None, help="Git base ref to diff against (defaults to GITHUB_BASE_REF or origin/main).")
    parser.add_argument("--all", action="store_true", help="Run nextest across the entire workspace (--workspace).")
    parser.add_argument("--dry-run", action="store_true", help="Print the selected packages and nextest command without executing.")
    parser.add_argument(
        "--junit",
        action="store_true",
        help='Emit JUnit XML on stdout and send runner logs to stderr (for Asymptote `output = "junit"`).',
    )
    parser.add_argument(
        "--files",
        nargs="+",
        default=None,
        help="Simulate changed paths instead of reading git diff (useful with --dry-run).",
    )
    return parser.parse_args(own_argv), extra


def main(argv: Sequence[str] | None = None, *, cwd: Path | None = None, env: Mapping[str, str] | None = None) -> int:
    """Resolve affected crates for the current product workspace and run `cargo nextest` once."""
    args, extra_args = parse_args(sys.argv[1:] if argv is None else list(argv))
    work_dir = (cwd or Path.cwd()).resolve()
    process_env = os.environ if env is None else env

    if args.all:
        selection = Selection(mode="workspace", packages=(), direct=(), reason="--all requested")
    else:
        repo_root = _git_repo_root(work_dir)
        graph = load_graph(_load_cargo_metadata(work_dir))
        if args.files is not None:
            selection = select_targets(graph, repo_root, args.files, allow_workspace_relative=True)
        else:
            base_ref = resolve_base_ref(args.base, process_env, lambda ref: _git_ref_exists(repo_root, ref))
            if base_ref is None:
                selection = Selection(mode="workspace", packages=(), direct=(), reason="no base ref (non-PR run); falling back to --workspace")
            else:
                changed = _git_changed_paths(repo_root, base_ref)
                if changed is None:
                    print(
                        f"affected_nextest: could not compute git diff against {base_ref!r}; falling back to --workspace",
                        file=sys.stderr,
                    )
                    selection = Selection(mode="workspace", packages=(), direct=(), reason=f"git diff against {base_ref} unavailable")
                else:
                    selection = select_targets(graph, repo_root, changed)

    log_stream = sys.stderr if args.junit else sys.stdout
    command = build_nextest_command(selection, extra_args)
    if command is None:
        print(f"affected_nextest: {selection.reason}; skipping nextest", file=log_stream)
        if args.junit:
            sys.stdout.write(EMPTY_JUNIT_XML)
            sys.stdout.flush()
        return 0

    if selection.mode == "packages":
        print(f"affected_nextest: {selection.reason}", file=log_stream)
        print(f"affected_nextest: direct=[{', '.join(selection.direct)}]", file=log_stream)
        print(f"affected_nextest: affected=[{', '.join(selection.packages)}]", file=log_stream)
    else:
        print(f"affected_nextest: {selection.reason}; running --workspace", file=log_stream)
    print(f"affected_nextest: command={shlex.join(command)}", file=log_stream)

    if args.dry_run:
        if args.junit:
            sys.stdout.write(EMPTY_JUNIT_XML)
            sys.stdout.flush()
        return 0

    if args.junit:
        if command[:3] != ["cargo", "nextest", "run"]:
            raise RuntimeError(f"unexpected nextest command prefix: {command[:3]!r}")
        return run_nextest(command[3:], cwd=work_dir)
    completed = subprocess.run(command, cwd=work_dir, check=False)
    return completed.returncode


if __name__ == "__main__":
    raise SystemExit(main())
