"""What the file adapter of `builds` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

from ci.changes.builds.adapters.file.adapter import FileBuilds
from ci.changes.builds.interface_test import conforms


def test_the_file_adapter_implements_the_port() -> None:
    """It is a `builds` adapter."""
    conforms(FileBuilds)


def test_a_product_builds_on_the_products_its_patches_point_into(tmp_path) -> None:
    manifest = tmp_path / "projects" / "tastemaker" / "Cargo.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text(
        '[workspace]\nmembers = ["cli"]\n\n[patch.crates-io]\n'
        'idiomatic-sh-ryo-sdk = { path = "../ryo/crates/sdk" }\n'
        'idiomatic-sh-ryo-python = { path = "../ryo/languages/python" }\n'
        'own = { path = "crates/own" }\n'
        'outside = { path = "../../vendor/outside" }\n'
        'upstream = { git = "https://example.invalid/upstream" }\n'
    )
    assert FileBuilds(tmp_path).built_on("tastemaker") == frozenset({"ryo"})


def test_a_product_without_patches_builds_on_none(tmp_path) -> None:
    manifest = tmp_path / "projects" / "ryo" / "Cargo.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text('[workspace]\nmembers = ["cli"]\n')
    assert FileBuilds(tmp_path).built_on("ryo") == frozenset()


def test_crate_graph_reads_workspace_members_and_reverse_dependencies(tmp_path) -> None:
    ws = tmp_path / "projects" / "ryo"
    (ws / "crates" / "base").mkdir(parents=True)
    (ws / "crates" / "app").mkdir(parents=True)
    (tmp_path / "tools" / "shared").mkdir(parents=True)
    (ws / "Cargo.toml").write_text('[workspace]\nmembers = ["crates/base", "crates/app"]\n')
    (tmp_path / "tools" / "shared" / "Cargo.toml").write_text('[package]\nname = "shared"\nversion = "0.1.0"\n')
    (ws / "crates" / "base" / "Cargo.toml").write_text(
        '[package]\nname = "ryo-base"\nversion = "0.1.0"\n\n[dependencies]\nshared = { path = "../../../../tools/shared" }\n'
    )
    (ws / "crates" / "app" / "Cargo.toml").write_text(
        '[package]\nname = "ryo-app"\nversion = "0.1.0"\n\n[dependencies]\nryo-base = { path = "../base" }\n'
    )
    graph = FileBuilds(tmp_path).crate_graph("ryo")
    assert graph.members == {
        "ryo-base": "projects/ryo/crates/base",
        "ryo-app": "projects/ryo/crates/app",
    }
    assert graph.rdeps == {
        "ryo-base": frozenset({"ryo-app"}),
        "ryo-app": frozenset(),
    }
    assert graph.external_rdeps == {"tools/shared": frozenset({"ryo-base"})}
