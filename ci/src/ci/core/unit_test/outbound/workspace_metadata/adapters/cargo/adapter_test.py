import json
import subprocess
from pathlib import Path

from ci.core.unit_test.domain.selection import service

from ...fixtures import contract
from . import adapter, factory


def test_contract(tmp_path, monkeypatch):
    data = {
        "workspace_root": str(tmp_path),
        "workspace_members": ["core"],
        "packages": [
            {
                "id": name,
                "manifest_path": str(tmp_path / name / "Cargo.toml"),
                "name": name,
                "targets": [{"test": True, "kind": ["lib"], "name": name if name == "core" else "bdd"}],
                "dependencies": [],
            }
            for name in ("core", "helper")
        ],
        "resolve": {"nodes": [{"id": "core", "dependencies": ["helper"]}, {"id": "helper", "dependencies": []}]},
    }

    def run(command, **kwargs):
        assert command == ["cargo", "metadata", "--locked", "--format-version", "1"]
        return subprocess.CompletedProcess(command, 0, json.dumps(data))

    monkeypatch.setattr(subprocess, "run", run)
    contract.check(factory.new(), tmp_path)


def _pkg(
    repo: Path,
    name: str,
    rel_dir: str,
    deps: list[dict[str, object]] | None = None,
    *,
    testable: bool = True,
) -> dict[str, object]:
    manifest = repo / rel_dir / "Cargo.toml"
    targets = (
        [{"name": name, "kind": ["lib"], "test": True}]
        if testable
        else [{"name": "npm", "kind": ["test"], "test": False}]
    )
    return {
        "id": f"path+file://{manifest.parent}#{name}@0.1.0",
        "name": name,
        "manifest_path": str(manifest),
        "dependencies": deps or [],
        "targets": targets,
    }


def test_transitive_non_member_local_path_dependency_is_tracked_via_resolve(tmp_path: Path) -> None:
    ws = tmp_path / "projects/demo"
    inst = _pkg(tmp_path, "inst-iface", "tools/perf/instrumentation/interface")
    inst["source"] = None
    helper = _pkg(
        tmp_path,
        "local-replay",
        "tools/perf/runners/replay",
        [{"name": "inst-iface", "kind": None, "path": str(tmp_path / "tools/perf/instrumentation/interface")}],
    )
    helper["source"] = None
    member_a = _pkg(
        tmp_path,
        "demo-core",
        "projects/demo/crates/core",
        [{"name": "local-replay", "kind": None, "path": str(tmp_path / "tools/perf/runners/replay")}],
    )
    member_a["source"] = None
    member_b = _pkg(tmp_path, "demo-cli", "projects/demo/crates/cli", [{"name": "demo-core", "kind": None}])
    member_b["source"] = None
    registry_pkg = {
        "id": "registry+https://github.com/rust-lang/crates.io-index#serde@1.0.0",
        "name": "serde",
        "source": "registry+https://github.com/rust-lang/crates.io-index",
        "manifest_path": "/cargo/registry/serde/Cargo.toml",
        "dependencies": [],
        "targets": [{"name": "serde", "kind": ["lib"], "test": True}],
    }
    metadata = {
        "workspace_root": str(ws),
        "workspace_members": [member_a["id"], member_b["id"]],
        "packages": [inst, helper, member_a, member_b, registry_pkg],
        "resolve": {
            "nodes": [
                {"id": inst["id"], "dependencies": [registry_pkg["id"]]},
                {"id": helper["id"], "dependencies": [inst["id"]]},
                {"id": member_a["id"], "dependencies": [helper["id"]]},
                {"id": member_b["id"], "dependencies": [member_a["id"]]},
                {"id": registry_pkg["id"], "dependencies": []},
            ]
        },
    }
    graph = adapter.parse(metadata)
    selection = service.select_targets(graph, tmp_path, ["tools/perf/instrumentation/interface/src/lib.rs"])
    assert selection.mode == "packages"
    assert selection.direct == ("demo-core",)
    assert selection.packages == ("demo-cli", "demo-core")
