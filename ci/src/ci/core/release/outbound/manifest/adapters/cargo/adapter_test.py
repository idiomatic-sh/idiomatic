"""What the cargo adapter of `manifest` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

import json
import subprocess

import pytest
from ci.core.release.outbound.manifest.adapters.cargo import factory as manifest_factory
from ci.core.release.outbound.manifest.adapters.cargo.adapter import (
    PLATFORMS,
    SHIPPED,
    cli_package,
)
from ci.core.release.outbound.manifest.fixtures import contract


def package(name: str, targets: list[tuple[str, str]], publish: list[str] | None) -> dict:
    return {
        "name": name,
        "version": "0.1.0",
        "license": "MIT",
        "repository": "https://example.invalid/repo",
        "publish": publish,
        "targets": [{"name": target, "kind": [kind]} for target, kind in targets],
    }


METADATA = {
    "packages": [
        package("demo-core", [("demo_core", "lib")], []),
        package("demo-cli", [("demo", "bin"), ("demo_cli", "lib"), ("smoke", "test")], []),
    ]
}


def test_the_command_line_package_is_the_one_with_the_smoke_test_target() -> None:
    assert cli_package(METADATA)["name"] == "demo-cli"
    with pytest.raises(ValueError, match="found 0"):
        cli_package({"packages": [METADATA["packages"][0]]})


def platforms(product, targets) -> None:
    """Makes `product`'s npm platform packages, one directory per target."""
    for target in targets:
        (product / PLATFORMS / target).mkdir(parents=True)


def test_a_product_reads_from_cargo_metadata_and_npm_s_platform_packages(tmp_path, monkeypatch) -> None:
    platforms(tmp_path / "projects/demo", ["x86_64-unknown-linux-gnu", "aarch64-apple-darwin"])
    (tmp_path / "projects/demo" / SHIPPED).parent.mkdir(parents=True)
    (tmp_path / "projects/demo" / SHIPPED).write_text("")
    sdk = tmp_path / "projects/demo/crates/sdk/Cargo.toml"
    sdk.parent.mkdir(parents=True)
    sdk.touch()
    (tmp_path / "projects/other").mkdir()

    def fake(argv, **_):
        assert argv[:2] == ["cargo", "metadata"]
        return subprocess.CompletedProcess(argv, 0, json.dumps(METADATA), "")

    monkeypatch.setattr(subprocess, "run", fake)
    manifest = manifest_factory.new(tmp_path)
    contract.check(manifest, "demo", "demo-cli")
    assert manifest.shipped() == ("demo",)
    product = manifest.read("demo")
    assert (product.package, product.command, product.version) == ("demo-cli", "demo", "0.1.0")
    assert product.targets == ("aarch64-apple-darwin", "x86_64-unknown-linux-gnu")
    assert not product.publishable, "`publish = false` is `publish: []` in Cargo's metadata"


def test_sdk_ships_without_a_binary_or_platforms(tmp_path, monkeypatch) -> None:
    sdk = tmp_path / "projects/demo/crates/sdk/Cargo.toml"
    sdk.parent.mkdir(parents=True)
    sdk.touch()
    platforms(tmp_path / "projects/other", ["x86_64-unknown-linux-gnu"])
    library = package("demo-sdk", [("demo", "lib")], None)
    metadata = {"packages": [dict(library, manifest_path=str(sdk))]}
    monkeypatch.setattr(
        subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 0, json.dumps(metadata), "")
    )
    manifest = manifest_factory.new(tmp_path)
    assert manifest.shipped() == ("demo",)
    product = manifest.read("demo")
    assert product.package == "demo-sdk" and product.publishable
    assert product.command is None and product.targets == ()

    private_only = {"packages": [dict(package("demo-sdk", [("demo", "lib")], ["private"]), manifest_path=str(sdk))]}
    monkeypatch.setattr(
        subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 0, json.dumps(private_only), "")
    )
    assert not manifest.read("demo").publishable

    explicit = {"packages": [dict(package("demo-sdk", [("demo", "lib")], ["crates-io"]), manifest_path=str(sdk))]}
    monkeypatch.setattr(
        subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 0, json.dumps(explicit), "")
    )
    assert manifest.read("demo").publishable


@pytest.mark.parametrize("exists", [False, True])
def test_missing_cli_platforms_cannot_inherit_another_products_targets(tmp_path, monkeypatch, exists) -> None:
    if exists:
        (tmp_path / "projects/demo" / PLATFORMS).mkdir(parents=True)
    platforms(tmp_path / "projects/other", ["x86_64-unknown-linux-gnu"])
    monkeypatch.setattr(
        subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 0, json.dumps(METADATA), "")
    )
    with pytest.raises(ValueError, match="no distribution targets"):
        manifest_factory.new(tmp_path).read("demo")


def test_the_host_is_rustc_s(monkeypatch, tmp_path) -> None:
    said = "rustc 1.97.1\nbinary: rustc\nhost: aarch64-unknown-linux-gnu\nrelease: 1.97.1\n"
    monkeypatch.setattr(subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 0, said, ""))
    assert manifest_factory.new(tmp_path).host() == "aarch64-unknown-linux-gnu"


def test_standalone_instrumentation_crate_ships_from_its_own_manifest(tmp_path, monkeypatch) -> None:
    manifest_file = tmp_path / "tools/perf/instrumentation/interface/Cargo.toml"
    manifest_file.parent.mkdir(parents=True)
    manifest_file.touch()
    crate = package("idiomatic-instrumentation", [("instrumentation", "lib")], None)
    metadata = {"packages": [dict(crate, version="0.1.1", manifest_path=str(manifest_file.resolve()))]}
    monkeypatch.setattr(
        subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 0, json.dumps(metadata), "")
    )
    manifest = manifest_factory.new(tmp_path)
    assert manifest.shipped() == ("instrumentation",)
    product = manifest.read("instrumentation")
    assert product.package == "idiomatic-instrumentation" and product.version == "0.1.1"
    assert product.publishable and product.command is None and product.targets == ()
