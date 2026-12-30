"""What the cargo adapter of `build` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

from ci.core.release.domain.publish.types import SHARED, Artifact, Product
from ci.core.release.outbound.build.adapters.cargo import factory as build_factory
from ci.core.release.outbound.build.fixtures import contract


def test_the_crate_is_one_package_every_target_shares(tmp_path) -> None:
    product = Product("demo", "demo-cli", "0.1.0", "MIT", "", False, "demo", ("x86_64-unknown-linux-gnu",))
    assert contract.check(build_factory.new(tmp_path), product, SHARED, tmp_path / "out", "cargo") == [
        Artifact("cargo", tmp_path / "projects/demo/cli", SHARED)
    ]
    assert build_factory.new(tmp_path).build(product, "x86_64-unknown-linux-gnu", tmp_path / "out") == []


def test_the_sdk_ships_from_the_workspace_manifest_without_a_target_build(tmp_path) -> None:
    product = Product("demo", "demo-sdk", "0.1.0", "MIT", "", True, None, ())
    build = build_factory.new(tmp_path)
    assert build.build(product, SHARED, tmp_path / "out") == [Artifact("cargo", tmp_path / "projects/demo", SHARED)]
    assert build.build(product, "x86_64-unknown-linux-gnu", tmp_path / "out") == []


def test_standalone_instrumentation_crate_ships_from_its_directory(tmp_path) -> None:
    product = Product("instrumentation", "idiomatic-instrumentation", "0.1.1", "MIT", "", True, None, ())
    build = build_factory.new(tmp_path)
    assert build.build(product, SHARED, tmp_path / "out") == [
        Artifact("cargo", tmp_path / "tools/perf/instrumentation/interface", SHARED)
    ]
