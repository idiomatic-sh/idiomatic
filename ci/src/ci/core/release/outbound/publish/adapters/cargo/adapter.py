"""The `publish` step done through Cargo, crates.io's publish."""

from __future__ import annotations

import json
import os
import re
import subprocess
import tempfile
import time
import typing
from datetime import UTC, datetime
from email.utils import parsedate_to_datetime
from pathlib import Path

from ci.core.release.domain.publish.service import publishable_to_registry
from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.publish.adapters.cargo._validate import (
    MAX_CRATE_TARBALL_BYTES,
    MAX_CRATE_UNPACKED_BYTES,
    MAX_UPLOAD_METADATA_BYTES,
    estimate_upload_metadata_bytes,
    is_stripped_dev_dep,
    validate_publish_metadata,
    verify_tarball,
)
from ci.core.release.outbound.publish.interface import PublishOutboundPort as Publish

if typing.TYPE_CHECKING:
    from ci.core.release.outbound.registry.interface import RegistryOutboundPort

RATE_LIMITED = re.compile(r"429|Too Many Requests")
TRY_AGAIN_AFTER = re.compile(r"try again after (.+? GMT)")
DEFAULT_WAIT_SECONDS, ATTEMPTS = 600, 40

__all__ = [
    "DEFAULT_WAIT_SECONDS",
    "MAX_CRATE_TARBALL_BYTES",
    "MAX_CRATE_UNPACKED_BYTES",
    "MAX_UPLOAD_METADATA_BYTES",
    "CargoAdapter",
    "cargo_metadata",
    "cargo_publish",
    "estimate_upload_metadata_bytes",
    "needed_external_dependencies",
    "owned",
    "patches",
    "publication_order",
    "rate_limit_wait",
    "validate_publish_metadata",
    "verify_tarball",
]


def _workspace_member_ids(metadata: dict) -> set[str]:
    raw_members = metadata.get("workspace_members")
    if not isinstance(raw_members, list) or not raw_members:
        raise RuntimeError("cargo metadata omitted or returned empty 'workspace_members'")
    packages_by_id = {each["id"]: each for each in metadata.get("packages", ())}
    unresolved = [mid for mid in raw_members if mid not in packages_by_id]
    if unresolved:
        raise RuntimeError(f"cargo metadata workspace_members unresolved in packages: {', '.join(unresolved)}")
    return set(raw_members)


def _resolve_nodes(metadata: dict) -> dict[str, dict]:
    resolve = metadata.get("resolve")
    if not isinstance(resolve, dict) or not isinstance(resolve.get("nodes"), list):
        raise TypeError("cargo metadata omitted 'resolve.nodes'")
    return {node["id"]: node for node in resolve["nodes"]}


LIB_TARGET_KINDS = frozenset({"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"})


def _lib_target_name(pkg: dict) -> str:
    """Resolve the dependency package's normalized Rust library target name, failing loudly if absent."""
    targets = pkg.get("targets")
    if not isinstance(targets, list):
        raise TypeError(f"{pkg['name']}: cargo metadata omitted 'targets' needed to resolve library identity")
    for target in targets:
        kinds = target.get("kind") or ()
        if isinstance(target.get("name"), str) and any(kind in LIB_TARGET_KINDS for kind in kinds):
            return target["name"].replace("-", "_")
    raise RuntimeError(f"{pkg['name']}: cargo metadata has no library target needed to resolve dev-dependency identity")


def _dev_edge_retained(
    pkg: dict,
    target_id: str,
    edge: dict,
    pkg_dir: Path,
    local_by_id: dict[str, dict],
    local_by_dir: dict[Path, str],
) -> bool:
    """Whether a dev-only resolve edge corresponds to a non-stripped declared dev-dependency by exact identity."""
    edge_extern = edge.get("name")
    edge_targets = {k.get("target") for k in (edge.get("dep_kinds") or ()) if k.get("kind") == "dev"}
    target_pkg = local_by_id[target_id]
    target_name = target_pkg["name"]
    for dep in pkg.get("dependencies", ()):
        if dep.get("kind") != "dev" or is_stripped_dev_dep(dep):
            continue
        raw_path = dep.get("path")
        if isinstance(raw_path, str) and raw_path:
            cand = Path(raw_path)
            dep_id = local_by_dir.get(cand.resolve() if cand.is_absolute() else (pkg_dir / cand).resolve())
            if dep_id == target_id:
                return True
        else:
            rename = dep.get("rename")
            dep_extern = rename.replace("-", "_") if isinstance(rename, str) else _lib_target_name(target_pkg)
            if dep["name"] == target_name and dep_extern == edge_extern and dep.get("target") in edge_targets:
                return True
    return False


def local_dependency_ids(metadata: dict, pkg_id: str, local_by_id: dict[str, dict]) -> set[str]:
    """Authoritative package IDs of local checkout dependencies required by `pkg_id` (by Cargo ID and canonical path)."""
    nodes = _resolve_nodes(metadata)
    if pkg_id not in nodes:
        raise RuntimeError(f"cargo metadata resolve.nodes missing package {pkg_id!r}")
    pkg = local_by_id[pkg_id]
    pkg_dir = Path(pkg["manifest_path"]).parent
    local_by_dir = {Path(each["manifest_path"]).parent.resolve(): pid for pid, each in local_by_id.items()}
    needed: set[str] = set()
    for edge in nodes[pkg_id].get("deps", ()):
        target_id = edge["pkg"]
        if target_id == pkg_id or target_id not in local_by_id:
            continue
        dep_kinds = edge.get("dep_kinds") or ()
        if any(k.get("kind") != "dev" for k in dep_kinds) or _dev_edge_retained(
            pkg, target_id, edge, pkg_dir, local_by_id, local_by_dir
        ):
            needed.add(target_id)
    for dep in pkg.get("dependencies", ()):
        if is_stripped_dev_dep(dep):
            continue
        if isinstance(raw_path := dep.get("path"), str) and raw_path:
            cand = Path(raw_path)
            dep_id = local_by_dir.get(cand.resolve() if cand.is_absolute() else (pkg_dir / cand).resolve())
            if dep_id is None:
                raise RuntimeError(f"{pkg['name']}: path dep {dep['name']!r} ({raw_path!r}) missing from metadata")
            if dep_id != pkg_id:
                needed.add(dep_id)
    return needed


def workspace_roots(metadata: dict, local_by_id: dict[str, dict], package: str) -> tuple[str, list[str]]:
    members = _workspace_member_ids(metadata)
    entry_matches = [pid for pid in members if pid in local_by_id and local_by_id[pid]["name"] == package]
    if len(entry_matches) != 1:
        raise RuntimeError(f"expected exactly 1 workspace member named {package!r}, found {len(entry_matches)}")
    entry_id = entry_matches[0]
    siblings = [
        pid
        for pid in members
        if pid != entry_id
        and pid in local_by_id
        and publishable_to_registry(local_by_id[pid].get("publish"), "crates-io")
    ]
    return entry_id, [entry_id, *sorted(siblings, key=lambda pid: (local_by_id[pid]["name"], pid))]


def publication_order(metadata: dict, package: str) -> list[dict]:
    """Every publishable crate in the workspace plus every local dependency they reach, ordered by package ID."""
    local_by_id = {each["id"]: each for each in metadata["packages"] if each["source"] is None}
    entry_id, roots = workspace_roots(metadata, local_by_id, package)
    needs: dict[str, set[str]] = {}
    pending = list(roots)
    while pending:
        pkg_id = pending.pop()
        if pkg_id in needs:
            continue
        if not publishable_to_registry(local_by_id[pkg_id].get("publish"), "crates-io"):
            raise ValueError(f"{local_by_id[pkg_id]['name']} is needed by {package} and is not crates.io-publishable")
        needs[pkg_id] = local_dependency_ids(metadata, pkg_id, local_by_id)
        pending += needs[pkg_id]
    order: list[dict] = []
    done: set[str] = set()
    while len(done) < len(needs):
        ready = sorted(
            (pid for pid in needs if pid not in done and needs[pid] <= done),
            key=lambda pid: (pid == entry_id, local_by_id[pid]["name"], pid),
        )
        if not ready:
            cycle = sorted(local_by_id[p]["name"] for p in set(needs) - done)
            raise ValueError(f"{package} has a dependency cycle among {cycle}")
        done.add(ready[0])
        order.append(local_by_id[ready[0]])
    return order


def owned(metadata: dict, package: dict) -> bool:
    """Whether `package` is an authoritative workspace member of this product (by Cargo `workspace_members` ID)."""
    return package["id"] in _workspace_member_ids(metadata)


def needed_external_dependencies(metadata: dict, order: list[dict], pending: list[dict]) -> list[dict]:
    """Every non-pending dependency (foreign OR already-published owned) transitively required by `pending`, by ID."""
    local_by_id = {each["id"]: each for each in order}
    pending_ids = {pkg["id"] for pkg in pending}
    visited: set[str] = set()
    stack = list(pending_ids)
    while stack:
        current = stack.pop()
        if current not in visited:
            visited.add(current)
            stack += local_dependency_ids(metadata, current, local_by_id)
    return [each for each in order if each["id"] in visited and each["id"] not in pending_ids]


def rate_limit_wait(output: str, now: datetime) -> float | None:
    if not RATE_LIMITED.search(output):
        return None
    if (after := TRY_AGAIN_AFTER.search(output)) is None:
        return DEFAULT_WAIT_SECONDS
    return max((parsedate_to_datetime(after.group(1)) - now).total_seconds(), 0) + 15


def cargo_metadata(manifest: Path, cwd: Path | None = None) -> dict:
    """Resolve full workspace dependency graph including optional dependencies (`--all-features`)."""
    said = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--all-features", "--manifest-path", str(manifest)],
        cwd=manifest.parent if cwd is None else cwd,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    ).stdout
    return json.loads(said)


def patches(packages: list[dict]) -> str:
    """Cargo configuration resolving `packages` from their directories, failing loudly on duplicate crate names."""
    seen, lines = {}, ["[patch.crates-io]"]
    for each in packages:
        name, pid = each["name"], each["id"]
        if name in seen and seen[name] != pid:
            raise RuntimeError(f"cannot generate [patch.crates-io] for duplicate crate name {name!r}")
        seen[name] = pid
        lines.append(f"{json.dumps(name)} = {{ path = {json.dumps(str(Path(each['manifest_path']).parent))} }}")
    return "\n".join(lines) + "\n"


def cargo_publish(package: dict, dry_run: bool, config: Path | None = None) -> list[str]:
    """Explicitly target `--registry crates-io` in both preflight and upload phases."""
    argv = ["cargo", "publish", "--locked", "--registry", "crates-io", "--manifest-path", package["manifest_path"]]
    if dry_run:
        argv.append("--dry-run")
        if config is not None:
            argv += ["--config", str(config)]
    return argv


class CargoAdapter(Publish):
    """`publish` through Cargo with an atomic two-phase preflight keyed strictly by Cargo package ID and patch scope."""

    def __init__(self, registry: RegistryOutboundPort) -> None:
        self.dry_ran: set[tuple[str, frozenset[str]]] = set()
        self.published: set[str] = set()
        self._registry = registry

    def publish(self, product: Product, artifact: Artifact, dry_run: bool) -> None:
        if not product.publishable:
            print(f"{product.package}: crates.io is not yet possible: the manifest says publish = false", flush=True)
            return
        if not dry_run and not os.environ.get("CARGO_REGISTRY_TOKEN"):
            raise RuntimeError(f"{product.package}: no crates.io token: the workflow handed none")
        metadata = cargo_metadata(artifact.path / "Cargo.toml", cwd=artifact.path)
        order = publication_order(metadata, product.package)

        pending, blocked_owned = [], []
        for package in order:
            if not owned(metadata, package):
                print(f"{package['name']} {package['version']}: another product's crate", flush=True)
                continue
            if not dry_run:
                if package["id"] in self.published:
                    continue
                if self._registry.version_published(package["name"], package["version"]):
                    if not self._registry.version_available(package["name"], package["version"]):
                        blocked_owned.append(f"{package['name']} {package['version']}")
                    print(f"{package['name']} {package['version']}: already on crates.io", flush=True)
                    continue
            pending.append(package)

        if blocked_owned:
            raise RuntimeError(
                f"already occupied (yanked or conflicting build metadata) on crates.io ({', '.join(blocked_owned)}); "
                "bump version"
            )
        if not pending:
            return
        if problems := [issue for package in pending for issue in validate_publish_metadata(package)]:
            raise ValueError("crates.io publish preflight failed:\n" + "\n".join(f"  - {issue}" for issue in problems))
        if not dry_run:
            if missing := [pkg["name"] for pkg in pending if not self._registry.package_registered(pkg["name"])]:
                raise RuntimeError(
                    f"crates.io Trusted Publishing cannot create brand-new crates ({', '.join(missing)})"
                )
            if unavailable := [
                f"{dep['name']} {dep['version']}"
                for dep in needed_external_dependencies(metadata, order, pending)
                if not self._registry.version_available(dep["name"], dep["version"])
            ]:
                raise RuntimeError(
                    f"required registry dependencies are unavailable or yanked ({', '.join(unavailable)})"
                )

        patch_targets = order if dry_run else pending
        patch_scope = frozenset(each["id"] for each in patch_targets)
        with tempfile.TemporaryDirectory(prefix="publish-") as scratch:
            config = Path(scratch) / "patches.toml"
            config.write_text(patches(patch_targets))
            for package in pending:
                if (package["id"], patch_scope) in self.dry_ran:
                    continue
                print(f"{package['name']} {package['version']}: cargo publish --dry-run", flush=True)
                run(cargo_publish(package, True, config), artifact.path)
                verify_tarball(metadata, package)
                self.dry_ran.add((package["id"], patch_scope))
            if dry_run:
                return
            for package in pending:
                print(f"{package['name']} {package['version']}: cargo publish", flush=True)
                run(cargo_publish(package, False, config), artifact.path)
                self.published.add(package["id"])


def run(argv: list[str], cwd: Path) -> None:
    for _ in range(ATTEMPTS):
        said = subprocess.run(argv, cwd=cwd, capture_output=True, text=True, encoding="utf-8", check=False)
        print(said.stdout, end="", flush=True)
        print(said.stderr, end="", flush=True)
        if said.returncode == 0:
            return
        if (wait := rate_limit_wait(said.stdout + said.stderr, datetime.now(UTC))) is None:
            raise subprocess.CalledProcessError(said.returncode, argv, said.stdout, said.stderr)
        print(f"crates.io's rate limit: waiting {wait:.0f} s", flush=True)
        time.sleep(wait)
    raise RuntimeError(f"{argv}: still refused by crates.io's rate limit after {ATTEMPTS} attempts")
