"""What the pypi adapter of `build` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

import pytest
from ci.core.release.domain.publish.errors import Refused
from ci.core.release.domain.publish.types import SHARED, Artifact, Product
from ci.core.release.outbound.build.adapters.pypi import factory as build_factory
from ci.core.release.outbound.build.fixtures import contract

TARGET = "x86_64-unknown-linux-gnu"
PRODUCT = Product("demo", "idiomatic-sh-demo", "0.1.0", "MIT", "", False, "demo", (TARGET,))


def test_a_target_s_wheel_is_the_one_its_build_machine_made(tmp_path) -> None:
    (tmp_path / "projects/demo/distribution/pypi").mkdir(parents=True)
    wheel = tmp_path / "dist" / TARGET / "idiomatic_sh_demo-0.1.0-py3-none-manylinux_2_17_x86_64.whl"
    wheel.parent.mkdir(parents=True)
    wheel.write_text("wheel")
    (wheel.parent / "idiomatic_sh_other-0.1.0-py3-none-any.whl").write_text("another product's")
    assert contract.check(build_factory.new(tmp_path, tmp_path / "dist"), PRODUCT, TARGET, tmp_path / "out", "pypi") == [
        Artifact("pypi", wheel, TARGET)
    ]


def test_nothing_is_shared_by_every_target(tmp_path) -> None:
    (tmp_path / "projects/demo/distribution/pypi").mkdir(parents=True)
    assert build_factory.new(tmp_path, tmp_path / "dist").build(PRODUCT, SHARED, tmp_path) == []


def test_a_product_with_no_pypi_registry_has_no_wheel(tmp_path) -> None:
    assert build_factory.new(tmp_path, tmp_path / "dist").build(PRODUCT, TARGET, tmp_path) == []


def test_a_target_without_its_wheel_is_refused_naming_the_wheel(tmp_path) -> None:
    (tmp_path / "projects/demo/distribution/pypi").mkdir(parents=True)
    with pytest.raises(Refused, match=r"no wheel .*idiomatic_sh_demo-\*\.whl"):
        build_factory.new(tmp_path, tmp_path / "dist").build(PRODUCT, TARGET, tmp_path)
