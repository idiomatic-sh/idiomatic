import json
import subprocess
from pathlib import Path

from ci.core.unit_test.domain.selection.types import Package, Workspace

from ...errors import WorkspaceMetadataError
from ...interface import WorkspaceMetadataOutboundPort


def _runnable(package: dict) -> bool:
    return any(
        target["test"] and "bench" not in target["kind"] and target["name"] not in {"bdd", "distribution"}
        for target in package["targets"]
    )


def parse(data: dict) -> Workspace:
    members = set(data["workspace_members"])
    local = {p["id"]: p for p in data["packages"] if p.get("source") is None or p["id"] in members}
    directories = {key: Path(p["manifest_path"]).resolve().parent for key, p in local.items()}
    resolved = {node["id"]: node for node in data["resolve"]["nodes"]}
    packages = []
    for key, package in local.items():
        node = resolved[key]
        dependencies = set(node["dependencies"])
        dependencies.update(dep["pkg"] for dep in node.get("deps", []))
        paths = {directories[dep] for dep in dependencies if dep in local}
        # Optional dependencies can be absent from the resolved graph.
        paths.update(Path(dep["path"]).resolve() for dep in package["dependencies"] if dep.get("path"))
        packages.append(
            Package(
                directories[key], package["name"] if key in members else None, tuple(sorted(paths)), _runnable(package)
            )
        )
    return Workspace(Path(data["workspace_root"]).resolve(), tuple(packages))


class CargoAdapter(WorkspaceMetadataOutboundPort):
    def read(self) -> Workspace:
        done = subprocess.run(
            ["cargo", "metadata", "--locked", "--format-version", "1"], capture_output=True, text=True, check=False
        )
        if done.returncode:
            raise WorkspaceMetadataError(f"cargo metadata failed: {done.stderr.strip()}")
        return parse(json.loads(done.stdout))
