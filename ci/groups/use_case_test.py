"""What the `groups` job's use case promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.groups.manifest.interface import Manifest
from ci.groups.use_case import NIGHTLY_LINUX_GROUPS, RELEASE_ROWS, Refused, Request, UseCase


class FakeManifest(Manifest):
    """Each product's declared groups and SDK API presence; a product missing from `declared` has no manifest."""

    def __init__(self, declared: dict[str, set[str]], api_products: set[str] | None = None) -> None:
        self.declared = declared
        self.api_products = set() if api_products is None else api_products

    def groups(self, product: str) -> frozenset[str] | None:
        return frozenset(self.declared[product]) if product in self.declared else None

    def tools(self, product: str, group: str) -> tuple[str, ...]:
        if group not in self.declared[product]:
            return ()
        if group == "nightly-mutants":
            return ("mutants/core", "mutants/cli")
        return ("test-default", "smoke")

    def has_api_package(self, product: str) -> bool:
        return product in self.api_products


# ryo and Tastemaker declare `memory`; asymptote does not.
DECLARED = {"ryo": {"lint", "check", "memory"}, "tastemaker": {"lint", "check", "memory"}, "asymptote": {"lint", "check"}}


def kept(product: str, *asked: str, declared: dict[str, set[str]] = DECLARED) -> tuple[str, ...]:
    return UseCase(FakeManifest(declared)).run(Request(product, asked))


def test_a_product_is_asked_only_the_groups_it_declares_in_the_order_asked() -> None:
    assert kept("asymptote", "memory", "check", "lint") == ("check", "lint")
    assert kept("ryo", "memory", "check", "lint") == ("memory", "check", "lint")


def test_a_group_no_product_declares_is_refused_not_dropped() -> None:
    with pytest.raises(Refused, match="^no product declares nightly$"):
        kept("ryo", "lint", "nightly")


def test_a_product_left_with_no_group_is_refused() -> None:
    with pytest.raises(Refused, match="^asymptote declares none of memory$"):
        kept("asymptote", "memory")


def test_a_product_without_its_manifest_is_refused() -> None:
    with pytest.raises(Refused, match="^tastemaker has no projects/tastemaker/asymptote.toml$"):
        kept("tastemaker", "lint", declared={"ryo": {"lint"}, "asymptote": {"lint"}})


def test_a_name_that_is_no_product_is_refused() -> None:
    with pytest.raises(Refused, match="^nope is not a product: ryo, tastemaker, asymptote$"):
        kept("nope", "lint")


def test_a_product_s_release_rows_filter_undeclared_groups_and_api_without_package() -> None:
    every = {group for product in DECLARED.values() for group in product} | {
        row["group"] for row in RELEASE_ROWS if "root" not in row
    }
    manifest = FakeManifest(
        {"ryo": every, "tastemaker": every - {"bench", "python-release"}, "asymptote": every - {"bench", "memory", "python-release"}},
        api_products={"ryo"},
    )
    rows = UseCase(manifest).rows
    expected = []
    for row in RELEASE_ROWS:
        if row["group"] == "release-tests":
            expected.append(dict(row, tool="test-default"))
            if row["runner"] == "ubuntu-26.04":
                expected.append(dict(row, tool="smoke"))
        else:
            expected.append(row)
    assert list(rows("ryo")) == expected
    assert [row["group"] for row in expected if row not in rows("asymptote")] == ["api", "python-release", "memory"]
    assert [row["group"] for row in expected if row not in rows("tastemaker")] == ["api", "python-release"]
    assert rows("asymptote")[0] == {"runner": "ubuntu-26.04", "group": "repository", "root": "."}


def test_nightly_rows_include_root_nightly_and_filter_api_to_sdk_products() -> None:
    every = (
        {row["group"] for row in RELEASE_ROWS if "root" not in row}
        | set(NIGHTLY_LINUX_GROUPS)
        | {"bench", "cpu-instructions", "nightly-mutants"}
    )
    manifest = FakeManifest(
        {
            "ryo": every,
            "tastemaker": every - {"bench", "cpu-instructions", "python-release", "nightly-32bit"},
            "asymptote": every - {"bench", "cpu-instructions", "memory", "python-release", "nightly-32bit"},
        },
        api_products=set(),
    )
    nightly = UseCase(manifest).nightly_rows()
    assert nightly[0] == {
        "label": "root",
        "product": "root",
        "runner": "ubuntu-26.04",
        "group": "repository,repository-check,repository-nightly",
        "root": ".",
    }
    assert not any(row["group"] == "api" for row in nightly)
    assert any(row["product"] == "ryo" and row["group"] == "bench" for row in nightly)
    assert any(row["product"] == "ryo" and row["group"] == "cpu-instructions" and row["runner"] == "ubuntu-26.04-arm" for row in nightly)
    assert any(row["product"] == "ryo" and row["group"] == "python-release" for row in nightly)
    assert any(row["label"] == "ryo-linux" and "nightly-32bit" in row["group"].split(",") for row in nightly)
    for prod in ("ryo", "tastemaker", "asymptote"):
        mutant_tools = [row["tool"] for row in nightly if row["product"] == prod and row["group"] == "nightly-mutants"]
        assert mutant_tools == ["mutants/core", "mutants/cli"]
    assert not any(row["product"] in ("tastemaker", "asymptote") and "nightly-32bit" in row["group"].split(",") for row in nightly)
    assert not any(row["product"] == "asymptote" and "memory" in row["group"] for row in nightly)

    with_api = UseCase(FakeManifest({"ryo": every, "tastemaker": every, "asymptote": every}, api_products={"ryo"})).nightly_rows("ryo")
    assert any(row["product"] == "ryo" and row["group"] == "api" and row["runner"] == "macos-26" for row in with_api)
    assert all(row["product"] in ("root", "ryo") for row in with_api)


def test_a_release_row_whose_group_no_product_declares_is_refused() -> None:
    with pytest.raises(Refused, match="^no product declares "):
        UseCase(FakeManifest(DECLARED)).rows("ryo")


def test_a_nightly_extra_row_whose_group_no_product_declares_is_refused() -> None:
    with pytest.raises(Refused, match="^no product declares "):
        UseCase(FakeManifest(DECLARED)).nightly_rows("ryo")
