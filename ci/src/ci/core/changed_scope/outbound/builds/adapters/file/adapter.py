"""The `builds` step done through file."""

from __future__ import annotations

import os
from collections import deque
from pathlib import Path

import tomllib
from ci.core.changed_scope.outbound.builds.interface import BuildsOutboundPort as Builds
from ci.core.changed_scope.outbound.builds.types import WorkspaceCrates
from ci.kernel.products.domain.types import PRODUCTS


def _dep_tables(doc: dict) -> list[dict]:
    tables = [doc.get(section) or {} for section in ("dependencies", "dev-dependencies", "build-dependencies")]
    for target in (doc.get("target") or {}).values():
        if isinstance(target, dict):
            tables.extend(
                target.get(section) or {} for section in ("dependencies", "dev-dependencies", "build-dependencies")
            )
    return [table for table in tables if isinstance(table, dict)]


def _path_dependencies(crate_dir: Path, doc: dict, ws_root: Path, ws_deps: dict) -> list[Path]:
    found: list[Path] = []
    for table in _dep_tables(doc):
        for dep_name, spec in table.items():
            if not isinstance(spec, dict):
                continue
            if "path" in spec:
                found.append((crate_dir / spec["path"]).resolve())
            elif spec.get("workspace"):
                wspec = ws_deps.get(dep_name)
                if isinstance(wspec, dict) and "path" in wspec:
                    found.append((ws_root / wspec["path"]).resolve())
    return found


def _nearest_members(
    start_dirs: list[Path], adj: dict[Path, set[Path]], dir_to_member: dict[Path, str]
) -> frozenset[str]:
    found: set[str] = set()
    queue: deque[Path] = deque()
    seen: set[Path] = set()
    for start in start_dirs:
        for nxt in adj.get(start, ()):
            if nxt not in seen:
                seen.add(nxt)
                queue.append(nxt)
    while queue:
        current = queue.popleft()
        if current in dir_to_member:
            found.add(dir_to_member[current])
            continue
        for nxt in adj.get(current, ()):
            if nxt not in seen:
                seen.add(nxt)
                queue.append(nxt)
    return frozenset(found)


class FileAdapter(Builds):
    """`builds` through file: reads `projects/<product>/Cargo.toml` and member manifests directly with `tomllib`."""

    def __init__(self, root: Path) -> None:
        self.root = root.resolve()

    def built_on(self, product: str) -> frozenset[str]:
        directory = self.root / "projects" / product
        manifest = tomllib.loads((directory / "Cargo.toml").read_text(encoding="utf-8"))
        found = set()
        for patch in manifest.get("patch", {}).get("crates-io", {}).values():
            if "path" not in patch:
                continue
            parts = Path(os.path.relpath(os.path.normpath(directory / patch["path"]), self.root)).parts
            if len(parts) > 1 and parts[0] == "projects" and parts[1] in PRODUCTS and parts[1] != product:
                found.add(parts[1])
        return frozenset(found)

    def crate_graph(self, product: str) -> WorkspaceCrates:
        ws_root = (self.root / "projects" / product).resolve()
        ws_doc = tomllib.loads((ws_root / "Cargo.toml").read_text(encoding="utf-8"))
        ws = ws_doc.get("workspace", {})
        ws_deps = ws.get("dependencies") or {}

        dir_to_member: dict[Path, str] = {}
        members: dict[str, str] = {}
        for pattern in ws.get("members", []):
            for candidate in sorted(ws_root.glob(pattern)):
                if not (candidate / "Cargo.toml").is_file():
                    continue
                resolved = candidate.resolve()
                pkg_name = (
                    tomllib.loads((resolved / "Cargo.toml").read_text(encoding="utf-8")).get("package", {}).get("name")
                )
                if not pkg_name:
                    continue
                dir_to_member[resolved] = pkg_name
                members[pkg_name] = resolved.relative_to(self.root).as_posix()

        adj: dict[Path, set[Path]] = {}
        queue = list(dir_to_member)
        seen: set[Path] = set(queue)
        while queue:
            current = queue.pop()
            doc = tomllib.loads((current / "Cargo.toml").read_text(encoding="utf-8"))
            for dep_dir in _path_dependencies(current, doc, ws_root, ws_deps):
                adj.setdefault(dep_dir, set()).add(current)
                if dep_dir not in seen and (dep_dir / "Cargo.toml").is_file():
                    seen.add(dep_dir)
                    queue.append(dep_dir)

        rdeps = {name: _nearest_members([mdir], adj, dir_to_member) - {name} for mdir, name in dir_to_member.items()}
        external_rdeps: dict[str, frozenset[str]] = {}
        for dep_dir in adj:
            if dep_dir in dir_to_member or not dep_dir.is_relative_to(self.root):
                continue
            owners = _nearest_members([dep_dir], adj, dir_to_member)
            if owners:
                external_rdeps[dep_dir.relative_to(self.root).as_posix()] = owners
        return WorkspaceCrates(members=members, rdeps=rdeps, external_rdeps=external_rdeps)

    def msrv(self, product: str) -> str:
        cargo = self.root / "projects" / product / "Cargo.toml"
        return tomllib.loads(cargo.read_text(encoding="utf-8"))["workspace"]["package"]["rust-version"]
