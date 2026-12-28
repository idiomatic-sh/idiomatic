from pathlib import Path

import pytest

from . import service
from .types import Package, Workspace


def _ryo_like_graph(tmp_path: Path) -> Workspace:
    """Synthetic workspace mirroring Ryo's dependency layers and external path dependency."""
    ws = tmp_path / "projects/ryo"

    packages = []

    def member(name, location, *dependencies):
        packages.append(Package(ws / location, name, tuple(ws / d for d in dependencies)))

    table = "crates/kernel/table/interface"
    store = "crates/kernel/table/adapters/store"
    operators = "crates/kernel/operators"
    plan = "crates/kernel/plan"
    programs = "crates/kernel/programs"
    language = "crates/languages/providers/interface"
    engine = "crates/engine"
    query = "crates/workflows/query"
    validate = "crates/workflows/validate"
    member("ryo-table", table)
    member("ryo-store", store, table)
    member("ryo-operators", operators, table, tmp_path / "tools/perf/instrumentation/interface")
    member("ryo-plan", plan, operators)
    member("ryo-programs", programs, plan)
    member("ryo-language", language, table)
    member("ryo-python", "crates/languages/providers/adapters/python", language)
    member("ryo-rust", "crates/languages/providers/adapters/rust", language)
    member("ryo-engine", engine, programs, language)
    member("ryo-query", query, engine)
    member("ryo-validate", validate, plan)
    member("ryo-sdk", "crates/edges/sdk", query, validate, store)
    member("ryo-replay", tmp_path / "tools/perf/runners/replay", table)
    return Workspace(ws, tuple(packages))


def test_single_leaf_crate_edit_selects_only_crate_and_rdeps_once(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    selection = service.select_targets(graph, tmp_path, ["projects/ryo/crates/kernel/table/adapters/store/src/lib.rs"])
    assert selection.mode == "packages"
    assert selection.direct == ("ryo-store",)
    assert selection.packages == ("ryo-sdk", "ryo-store")


def test_multi_crate_edit_deduplicates_and_skips_unrelated_language_adapters(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    selection = service.select_targets(
        graph,
        tmp_path,
        [
            "projects/ryo/crates/kernel/operators/src/eval.rs",
            "projects/ryo/crates/engine/src/service.rs",
            "projects/ryo/crates/workflows/query/src/lib.rs",
        ],
    )
    assert selection.mode == "packages"
    assert selection.direct == ("ryo-engine", "ryo-operators", "ryo-query")
    assert selection.packages == (
        "ryo-engine",
        "ryo-operators",
        "ryo-plan",
        "ryo-programs",
        "ryo-query",
        "ryo-sdk",
        "ryo-validate",
    )
    assert "ryo-python" not in selection.packages
    assert "ryo-rust" not in selection.packages


def test_fixture_file_edit_inside_language_adapter_selects_adapter_and_rdeps(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    selection = service.select_targets(
        graph,
        tmp_path,
        ["projects/ryo/crates/languages/providers/adapters/python/tests/fixtures/suite/sample.py"],
    )
    assert selection.mode == "packages"
    assert selection.direct == ("ryo-python",)
    assert selection.packages == ("ryo-python",)


def test_external_path_dep_and_out_of_tree_workspace_member_map_accurately(tmp_path: Path) -> None:
    graph = _ryo_like_graph(tmp_path)
    ext = service.select_targets(graph, tmp_path, ["tools/perf/instrumentation/interface/src/lib.rs"])
    assert ext.mode == "packages"
    assert ext.direct == ("ryo-operators",)
    assert "ryo-engine" in ext.packages and "ryo-sdk" in ext.packages

    out_of_tree = service.select_targets(graph, tmp_path, ["tools/perf/runners/replay/src/lib.rs"])
    assert out_of_tree.mode == "packages"
    assert out_of_tree.direct == ("ryo-replay",)
    assert out_of_tree.packages == ("ryo-replay",)


def test_longest_prefix_match_prefers_nested_crate(tmp_path):
    outer = tmp_path / "outer"
    inner = outer / "inner"
    graph = Workspace(tmp_path, (Package(outer, "outer"), Package(inner, "inner")))
    assert service.select_targets(graph, tmp_path, ["outer/inner/test.rs"]).packages == ("inner",)


def test_non_testable_package_only_edit_skips(tmp_path):
    graph = Workspace(tmp_path, (Package(tmp_path / "bundle", "bundle", (), False),))
    selection = service.select_targets(graph, tmp_path, ["bundle/test.rs"])
    assert selection.mode == "skip"
    assert selection.direct == ("bundle",)
    assert "no runnable targets" in selection.reason


def test_unmatched_files_inside_workspace_are_shared(tmp_path):
    graph = _ryo_like_graph(tmp_path)
    for path in ("settings.toml", ".config/custom.toml", "fixtures/shared.json", "src/unknown.rs"):
        assert service.select_targets(graph, tmp_path, ["projects/ryo/" + path]).mode == "workspace"
    for path in ("README.md", "docs/architecture.md", "LICENSE", "CHANGELOG.md", ".asymptote/operations/a.lock"):
        assert service.select_targets(graph, tmp_path, ["projects/ryo/" + path]).mode == "skip"


def test_cycles_terminate_and_reach_testable_dependents(tmp_path):
    a, b = tmp_path / "a", tmp_path / "b"
    workspace = Workspace(tmp_path, (Package(a, "a", (b,), False), Package(b, "b", (a,))))
    assert service.select_targets(workspace, tmp_path, ["a/file"]).packages == ("b",)


@pytest.mark.parametrize("manifest", ["Cargo.toml", "Cargo.lock"])
def test_explicit_workspace_manifest_selects_workspace(tmp_path, manifest):
    graph = _ryo_like_graph(tmp_path)
    result = service.select_targets(graph, tmp_path, [manifest], explicit=True)
    assert result.mode == "workspace"
    assert str(graph.root / manifest) in result.reason
