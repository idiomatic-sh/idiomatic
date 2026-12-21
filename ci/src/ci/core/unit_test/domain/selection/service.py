"""Compute test ownership and the transitive closure of affected members."""

from collections import defaultdict
from collections.abc import Iterable
from pathlib import Path

from .errors import InvalidWorkspace
from .types import Selection, Workspace


def is_repo_workspace_trigger(path: str) -> bool:
    if path.startswith("ci/") and path.endswith("_test.py"):
        return False
    if path.startswith(("ci/src/ci/cli/release/", "ci/src/ci/core/release/")):
        return False
    return path in {
        "ci/pyproject.toml",
        "ci/uv.lock",
        "rust-toolchain.toml",
        "tools/install.py",
    } or path.startswith(("ci/src/ci/", ".cargo/"))


def _documentation(path: Path) -> bool:
    return (
        path.suffix.lower() == ".md"
        or path.name == "LICENSE"
        or path.parts[:2] == (".asymptote", "operations")
        and path.suffix == ".lock"
    )


def _members(
    starts: Iterable[Path],
    reverse: dict[Path, set[Path]],
    names: dict[Path, str],
    *,
    transitive: bool,
) -> set[str]:
    pending = list(starts)
    visited = set()
    members = set()
    while pending:
        current = pending.pop()
        if current in visited:
            continue
        visited.add(current)
        if current in names:
            members.add(names[current])
            if not transitive:
                continue
        pending.extend(reverse.get(current, ()))
    return members


def select_targets(
    workspace: Workspace,
    repo_root: Path,
    changed_paths: Iterable[str],
    *,
    explicit: bool = False,
    workspace_inputs: frozenset[str] = frozenset(),
) -> Selection:
    names = {pkg.directory: pkg.member for pkg in workspace.packages if pkg.member is not None}
    if not names:
        raise InvalidWorkspace("Cannot select tests without workspace members")

    # Preserve local dependencies outside the workspace, including unlisted path dependencies.
    reverse: dict[Path, set[Path]] = defaultdict(set)
    for package in workspace.packages:
        for dependency in package.dependencies:
            reverse[dependency].add(package.directory)
    directories = names.keys() | reverse.keys()

    changed = set()
    for raw in changed_paths:
        path = repo_root / raw
        if explicit and Path(raw) in (Path("Cargo.toml"), Path("Cargo.lock")):
            path = workspace.root / raw
        if path.parent == workspace.root and path.name in {"Cargo.toml", "Cargo.lock"}:
            return Selection("workspace", (), (), f"workspace configuration changed: {path}")
        if path.is_relative_to(repo_root):
            relative = path.relative_to(repo_root)
            if relative.as_posix() in workspace_inputs or is_repo_workspace_trigger(relative.as_posix()):
                return Selection("workspace", (), (), f"shared CI configuration changed: {relative}")

        # Match the nearest enclosing package first. Explicit files can also be workspace-relative.
        candidates = [path]
        if explicit and not path.is_relative_to(workspace.root):
            candidates.append(workspace.root / raw)
        for candidate in candidates:
            owner = next((p for p in (candidate, *candidate.parents) if p in directories), None)
            if owner:
                changed.add(owner)
                break
        else:
            if path.is_relative_to(workspace.root) and not _documentation(path.relative_to(workspace.root)):
                return Selection("workspace", (), (), f"workspace configuration changed: {path}")

    direct = tuple(sorted(_members(changed, reverse, names, transitive=False)))
    if not direct:
        return Selection("skip", (), (), "no workspace packages changed")
    closure = _members(changed, reverse, names, transitive=True)
    runnable = tuple(sorted(pkg.member for pkg in workspace.packages if pkg.member in closure and pkg.testable))
    if not runnable:
        return Selection("skip", (), direct, "changed packages have no runnable targets")
    return Selection(
        "packages", runnable, direct, f"{len(direct)} directly changed -> {len(runnable)} affected workspace packages"
    )
