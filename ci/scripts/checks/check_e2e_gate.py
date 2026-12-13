"""Compile-check `tools/perf/e2e-gate/runner` and syntax-check `e2e-gate.py` when any watched input changes.

Watches `tools/perf/e2e-gate/**`, every direct and transitive local Cargo path dependency of
`tools/perf/e2e-gate/runner/Cargo.toml`, shared CI/toolchain triggers, and unmatched Ryo workspace
configuration files. Runs `cargo check --all-targets --offline` inside a scratch directory seeded with
`projects/ryo/Cargo.lock` so the working tree is never dirtied and no unpinned crates are fetched.
"""

from __future__ import annotations

import argparse
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import tomllib
from collections import deque
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path

if not __package__:
    sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from ci.scripts.checks import affected_nextest

GATE_REL_DIR = Path("tools/perf/e2e-gate")
RUNNER_REL_MANIFEST = GATE_REL_DIR / "runner/Cargo.toml"
GATE_REL_SCRIPT = GATE_REL_DIR / "e2e-gate.py"
PATH_ATTR_RE = re.compile(r'path\s*=\s*"([^"]+)"')


@dataclass(frozen=True)
class GateDecision:
    """Whether to run the E2E gate checks and why."""

    should_run: bool
    reason: str


def runner_direct_path_deps(manifest_path: Path) -> frozenset[Path]:
    """Return every resolved local path dependency declared in `tools/perf/e2e-gate/runner/Cargo.toml`."""
    data = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
    runner_dir = manifest_path.resolve().parent
    found: set[Path] = set()
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        table = data.get(section)
        if not isinstance(table, Mapping):
            continue
        for spec in table.values():
            if isinstance(spec, Mapping) and isinstance(spec.get("path"), str):
                found.add((runner_dir / spec["path"]).resolve())
    return frozenset(found)


def transitive_local_dep_dirs(
    metadata: Mapping[str, object],
    direct_dep_dirs: Iterable[Path],
) -> frozenset[Path]:
    """Expand `direct_dep_dirs` across `metadata` to every direct and transitive local (`source is None`) crate dir."""
    member_ids = {str(mid) for mid in metadata.get("workspace_members") or []}  # type: ignore[union-attr]
    all_packages: Sequence[Mapping[str, object]] = metadata.get("packages") or []  # type: ignore[assignment]

    local_dir_by_id: dict[str, Path] = {}
    dir_to_local_id: dict[Path, str] = {}
    local_packages: list[Mapping[str, object]] = []
    for pkg in all_packages:
        pkg_id = str(pkg["id"])
        if pkg_id not in member_ids and pkg.get("source") is not None:
            continue
        pkg_dir = Path(str(pkg["manifest_path"])).resolve().parent
        local_dir_by_id[pkg_id] = pkg_dir
        dir_to_local_id[pkg_dir] = pkg_id
        local_packages.append(pkg)

    forward_deps: dict[str, set[str]] = {pkg_id: set() for pkg_id in local_dir_by_id}
    resolve = metadata.get("resolve")
    if isinstance(resolve, Mapping):
        for node in resolve.get("nodes") or []:
            if not isinstance(node, Mapping):
                continue
            node_id = str(node["id"])
            if node_id not in forward_deps:
                continue
            for dep_id in node.get("dependencies") or []:
                dep_str = str(dep_id)
                if dep_str in forward_deps:
                    forward_deps[node_id].add(dep_str)
            for dep_entry in node.get("deps") or []:
                if isinstance(dep_entry, Mapping) and "pkg" in dep_entry:
                    dep_str = str(dep_entry["pkg"])
                    if dep_str in forward_deps:
                        forward_deps[node_id].add(dep_str)

    for pkg in local_packages:
        pkg_id = str(pkg["id"])
        for dep in pkg.get("dependencies") or []:
            if not isinstance(dep, Mapping):
                continue
            dep_path = dep.get("path")
            if dep_path:
                target_id = dir_to_local_id.get(Path(str(dep_path)).resolve())
                if target_id is not None:
                    forward_deps[pkg_id].add(target_id)

    watched_dirs: set[Path] = {path.resolve() for path in direct_dep_dirs}
    queue: deque[str] = deque()
    visited: set[str] = set()
    for dep_dir in list(watched_dirs):
        pkg_id = dir_to_local_id.get(dep_dir)
        if pkg_id is not None and pkg_id not in visited:
            visited.add(pkg_id)
            queue.append(pkg_id)

    while queue:
        current = queue.popleft()
        watched_dirs.add(local_dir_by_id[current])
        for dep_id in forward_deps.get(current, ()):
            if dep_id not in visited:
                visited.add(dep_id)
                queue.append(dep_id)

    return frozenset(watched_dirs)


def decide(
    repo_root: Path,
    workspace_root: Path,
    member_dirs: Iterable[Path],
    watched_dep_dirs: Iterable[Path],
    changed_paths: Iterable[str],
) -> GateDecision:
    """Decide whether `changed_paths` can affect `tools/perf/e2e-gate/` or its runner."""
    resolved_repo = repo_root.resolve()
    resolved_ws = workspace_root.resolve()
    gate_dir = (resolved_repo / GATE_REL_DIR).resolve()
    watched = tuple(sorted({path.resolve() for path in watched_dep_dirs}, key=lambda p: len(p.parts), reverse=True))
    members = tuple(sorted({path.resolve() for path in member_dirs}, key=lambda p: len(p.parts), reverse=True))

    for raw in changed_paths:
        cleaned = raw.strip()
        if not cleaned:
            continue
        path = Path(cleaned)
        abs_path = path.resolve() if path.is_absolute() else (resolved_repo / path).resolve()

        if abs_path.is_relative_to(resolved_repo):
            repo_rel = abs_path.relative_to(resolved_repo).as_posix()
            if affected_nextest.is_repo_workspace_trigger(repo_rel):
                return GateDecision(True, f"shared CI/toolchain config changed: {repo_rel}")

        if abs_path == gate_dir or abs_path.is_relative_to(gate_dir):
            rel = abs_path.relative_to(resolved_repo).as_posix() if abs_path.is_relative_to(resolved_repo) else str(abs_path)
            return GateDecision(True, f"e2e-gate changed: {rel}")

        for dep_dir in watched:
            if abs_path == dep_dir or abs_path.is_relative_to(dep_dir):
                rel = dep_dir.relative_to(resolved_repo).as_posix() if dep_dir.is_relative_to(resolved_repo) else str(dep_dir)
                return GateDecision(True, f"e2e-gate runner dependency changed: {rel}")

        if any(abs_path == member or abs_path.is_relative_to(member) for member in members):
            continue

        if abs_path.is_relative_to(resolved_ws):
            ws_rel = abs_path.relative_to(resolved_ws).as_posix()
            if affected_nextest.is_workspace_trigger(ws_rel):
                return GateDecision(True, f"workspace config changed: {ws_rel}")

    return GateDecision(False, "neither e2e-gate nor any crate it depends on changed")


def rewrite_manifest_for_scratch(manifest_text: str, runner_dir: Path) -> str:
    """Resolve every relative `path = "..."` in `runner/Cargo.toml` so it builds cleanly from a scratch directory."""
    resolved_runner = runner_dir.resolve()

    def _replace(match: re.Match[str]) -> str:
        raw_target = match.group(1)
        target_path = Path(raw_target)
        if target_path.is_absolute():
            return match.group(0)
        resolved = (resolved_runner / target_path).resolve().as_posix()
        return f'path = "{resolved}"'

    return PATH_ATTR_RE.sub(_replace, manifest_text)


def run_checks(repo_root: Path, workspace_root: Path) -> int:
    """Syntax-check `e2e-gate.py` and offline-check `e2e-gate/runner` in a scratch directory."""
    gate_script = (repo_root / GATE_REL_SCRIPT).resolve()
    compile(gate_script.read_text(encoding="utf-8"), str(gate_script), "exec")

    runner_manifest = (repo_root / RUNNER_REL_MANIFEST).resolve()
    runner_dir = runner_manifest.parent
    ryo_lock = (workspace_root / "Cargo.lock").resolve()
    target_dir = (repo_root / "target").resolve()

    with tempfile.TemporaryDirectory(prefix="e2e-gate-check-") as tmp:
        scratch = Path(tmp) / "runner"
        scratch.mkdir()
        rewritten = rewrite_manifest_for_scratch(runner_manifest.read_text(encoding="utf-8"), runner_dir)
        scratch_manifest = scratch / "Cargo.toml"
        scratch_manifest.write_text(rewritten, encoding="utf-8")
        for subdir in ("tests", "examples", "benches"):
            source = runner_dir / subdir
            if source.exists():
                (scratch / subdir).symlink_to(source)
        shutil.copy2(ryo_lock, scratch / "Cargo.lock")

        command = [
            "cargo",
            "check",
            "--manifest-path",
            str(scratch_manifest),
            "--all-targets",
            "--offline",
            "--target-dir",
            str(target_dir),
        ]
        print(f"check_e2e_gate: command={shlex.join(command)}")
        completed = subprocess.run(command, cwd=workspace_root, check=False)
        if completed.returncode:
            return completed.returncode
        # The profiling instrumentation is opt-in and invisible to the default check.
        test_command = ["cargo", "test", *command[2:], "--features", "profile"]
        print(f"check_e2e_gate: command={shlex.join(test_command)}")
        return subprocess.run(test_command, cwd=workspace_root, check=False).returncode


def parse_args(argv: Sequence[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        prog="check_e2e_gate.py",
        description="Compile-check tools/perf/e2e-gate/runner and syntax-check e2e-gate.py when watched inputs change.",
    )
    parser.add_argument("--base", default=None, help="Git base ref to diff against (defaults to GITHUB_BASE_REF or origin/main).")
    parser.add_argument("--all", action="store_true", help="Run checks unconditionally regardless of git diff.")
    parser.add_argument("--dry-run", action="store_true", help="Print the decision without executing cargo check.")
    parser.add_argument("--files", nargs="+", default=None, help="Simulate changed paths instead of reading git diff.")
    return parser.parse_args(list(argv))


def main(argv: Sequence[str] | None = None, *, cwd: Path | None = None, env: Mapping[str, str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    work_dir = (cwd or Path.cwd()).resolve()
    process_env = os.environ if env is None else env
    repo_root = affected_nextest._git_repo_root(work_dir)

    if args.all:
        decision = GateDecision(True, "--all requested")
    else:
        metadata = affected_nextest._load_cargo_metadata(work_dir)
        graph = affected_nextest.load_graph(metadata)
        direct_deps = runner_direct_path_deps(repo_root / RUNNER_REL_MANIFEST)
        watched_deps = transitive_local_dep_dirs(metadata, direct_deps)

        if args.files is not None:
            decision = decide(repo_root, graph.workspace_root, graph.members.values(), watched_deps, args.files)
        else:
            base_ref = affected_nextest.resolve_base_ref(
                args.base,
                process_env,
                lambda ref: affected_nextest._git_ref_exists(repo_root, ref),
            )
            if base_ref is None:
                decision = GateDecision(True, "no base ref (non-PR run); running e2e-gate check")
            else:
                changed = affected_nextest._git_changed_paths(repo_root, base_ref)
                if changed is None:
                    decision = GateDecision(True, f"git diff against {base_ref} unavailable; running e2e-gate check")
                else:
                    decision = decide(repo_root, graph.workspace_root, graph.members.values(), watched_deps, changed)

    if not decision.should_run:
        print(f"check_e2e_gate: {decision.reason}; skipping")
        return 0

    print(f"check_e2e_gate: {decision.reason}; running")
    if args.dry_run:
        return 0
    return run_checks(repo_root, work_dir)


if __name__ == "__main__":
    raise SystemExit(main())
