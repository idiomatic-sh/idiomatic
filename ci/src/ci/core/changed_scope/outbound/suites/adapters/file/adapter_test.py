"""What the file adapter of `manifest` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

from ci.core.changed_scope.outbound.suites.adapters.file import (
    factory as suites_factory,
)
from ci.core.changed_scope.outbound.suites.fixtures import contract


def test_the_groups_are_the_ones_the_product_s_tools_declare(tmp_path) -> None:
    manifest = tmp_path / "projects" / "ryo" / "asymptote.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text(
        '[[tools]]\nid = "fmt"\ngroups = ["lint", "pr"]\n\n'
        '[[tools]]\nid = "taplo"\ngroups = ["lint"]\n\n'
        '[[tools]]\nid = "heap"\ngroups = ["memory"]\n'
    )
    product = suites_factory.new(tmp_path)
    assert product.groups("ryo") == frozenset({"lint", "pr", "memory"})
    contract.check(product, "ryo", "lint", ("fmt", "taplo"))
    assert product.tools("ryo", "pr") == ("fmt",)
    assert product.tools("ryo", "missing") == ()


def test_a_product_without_the_manifest_has_none(tmp_path) -> None:
    assert suites_factory.new(tmp_path).groups("ryo") is None


def test_api_package_checks_workspace_metadata_api_package(tmp_path) -> None:
    ryo = tmp_path / "projects" / "ryo" / "Cargo.toml"
    ryo.parent.mkdir(parents=True)
    ryo.write_text('[workspace.metadata.api]\nnightly = "nightly-2026-08-01"\n')
    assert suites_factory.new(tmp_path).api_package("ryo") is None

    sdk = tmp_path / "projects" / "sdk" / "Cargo.toml"
    sdk.parent.mkdir(parents=True)
    sdk.write_text('[workspace.metadata.api]\npackage = "idiomatic-sh-sdk"\nnightly = "nightly-2026-08-01"\n')
    assert suites_factory.new(tmp_path).api_package("sdk") == "idiomatic-sh-sdk"
    assert suites_factory.new(tmp_path).api_package("missing") is None


def test_suite_names_and_mutation_targets_are_concepts(tmp_path):
    manifest = tmp_path / "projects/demo/asymptote.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text(
        '[[tools]]\nid = "mutants/core"\ngroups = ["mutants"]\n'
        '[[tools]]\nid = "lint"\ngroups = ["clippy", "clippy-all", "dylint", "hack"]\n'
    )
    suites = suites_factory.new(tmp_path)
    assert suites.groups("demo") == {
        "mutations",
        "diagnostics",
        "diagnostics-all",
        "architecture-rules",
        "feature-matrix",
    }
    assert suites.tools("demo", "mutations") == ("mutations/core",)
