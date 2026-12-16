"""What the file adapter of `manifest` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

from ci.groups.manifest.adapters.file.adapter import FileManifest
from ci.groups.manifest.interface_test import conforms


def test_the_file_adapter_implements_the_port() -> None:
    """It is a `manifest` adapter."""
    conforms(FileManifest)


def test_the_groups_are_the_ones_the_product_s_tools_declare(tmp_path) -> None:
    manifest = tmp_path / "projects" / "ryo" / "asymptote.toml"
    manifest.parent.mkdir(parents=True)
    manifest.write_text(
        '[[tools]]\nid = "fmt"\ngroups = ["lint", "pr"]\n\n'
        '[[tools]]\nid = "taplo"\ngroups = ["lint"]\n\n'
        '[[tools]]\nid = "heap"\ngroups = ["memory"]\n'
    )
    product = FileManifest(tmp_path)
    assert product.groups("ryo") == frozenset({"lint", "pr", "memory"})
    assert product.tools("ryo", "lint") == ("fmt", "taplo")
    assert product.tools("ryo", "pr") == ("fmt",)
    assert product.tools("ryo", "missing") == ()


def test_a_product_without_the_manifest_has_none(tmp_path) -> None:
    assert FileManifest(tmp_path).groups("ryo") is None


def test_has_api_package_checks_workspace_metadata_api_package(tmp_path) -> None:
    ryo = tmp_path / "projects" / "ryo" / "Cargo.toml"
    ryo.parent.mkdir(parents=True)
    ryo.write_text('[workspace.metadata.api]\nnightly = "nightly-2026-08-01"\n')
    assert FileManifest(tmp_path).has_api_package("ryo") is False

    sdk = tmp_path / "projects" / "sdk" / "Cargo.toml"
    sdk.parent.mkdir(parents=True)
    sdk.write_text('[workspace.metadata.api]\npackage = "idiomatic-sh-sdk"\nnightly = "nightly-2026-08-01"\n')
    assert FileManifest(tmp_path).has_api_package("sdk") is True
    assert FileManifest(tmp_path).has_api_package("missing") is False
