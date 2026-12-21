"""What the `groups` job's use case promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.groups.manifest.interface import Manifest
from ci.groups.use_case import NIGHTLY_ROWS, Refused, Request, UseCase


class FakeManifest(Manifest):
    """Each product's declared groups and SDK API presence; a product missing from `declared` has no manifest."""

    def __init__(self, declared: dict[str, set[str]], api_packages: dict[str, str] | None = None) -> None:
        self.declared = declared
        self.api_packages = api_packages or {}

    def groups(self, product: str) -> frozenset[str] | None:
        return frozenset(self.declared[product]) if product in self.declared else None

    def tools(self, product: str, group: str) -> tuple[str, ...]:
        if group not in self.declared[product]:
            return ()
        if group == "mutants":
            return ("mutants/core", "mutants/cli")
        return ("test-default", "smoke")

    def api_package(self, product: str) -> str | None:
        return self.api_packages.get(product)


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


ALL_GROUPS = {group for _, group, _ in NIGHTLY_ROWS}


def test_nightly_rows_include_only_nightly_exclusive_checks() -> None:
    every = ALL_GROUPS
    manifest = FakeManifest(
        {
            "ryo": every,
            "tastemaker": every - {"benchmarks", "cpu-instructions", "32bit"},
            "asymptote": every - {"benchmarks", "cpu-instructions", "32bit"},
        },
        api_packages={"ryo": "idiomatic-sh-ryo-engine"},
    )
    nightly = UseCase(manifest).nightly_rows()
    assert nightly[0] == {
        "label": "root",
        "product": "root",
        "runner": "ubuntu-26.04",
        "group": "tool-audit",
        "root": ".",
        "profile": "full",
        "selector": "--groups=tool-audit",
    }
    assert all(row["root"] == f"projects/{row['product']}" for row in nightly[1:])
    assert any(row["product"] == "ryo" and row["group"] == "benchmarks" for row in nightly)
    assert any(row["product"] == "ryo" and row["group"] == "cpu-instructions" and row["runner"] == "ubuntu-26.04-arm" for row in nightly)
    assert any(row["label"] == "ryo-32bit" and row["group"] == "32bit" for row in nightly)
    for prod in ("ryo", "tastemaker", "asymptote"):
        mutant_tools = [row["tool"] for row in nightly if row["product"] == prod and row["group"] == "mutants"]
        assert mutant_tools == ["mutants/core", "mutants/cli"]
    assert not any(row["product"] in ("tastemaker", "asymptote") and row["group"] == "32bit" for row in nightly)
    assert {g for row in nightly for g in row["group"].split(",")} == {
        "tool-audit",
        "32bit",
        "cpu-instructions",
        "benchmarks",
        "mutants",
        "model-check",
        "fuzz",
    }

    single = UseCase(FakeManifest({"ryo": every, "tastemaker": every, "asymptote": every})).nightly_rows("ryo")
    assert single[0] == nightly[0]
    assert all(row["product"] == "ryo" for row in single[1:])


def test_a_nightly_row_whose_group_no_product_declares_is_refused() -> None:
    with pytest.raises(Refused, match="^no product declares "):
        UseCase(FakeManifest(DECLARED)).nightly_rows("ryo")


def test_verification_is_independent_per_product_and_optional_everywhere() -> None:
    required = ALL_GROUPS - {"model-check", "fuzz"}
    declared = {"ryo": required, "tastemaker": {"mutants"}, "asymptote": {"mutants"}}
    planner = UseCase(FakeManifest(declared))
    assert {row["group"] for row in planner.nightly_rows()} == required | {"tool-audit"}
    declared.update(ryo=required | {"model-check"}, tastemaker={"fuzz"}, asymptote={"model-check", "fuzz"})
    rows = planner.nightly_rows()
    assert [(row["product"], row["group"]) for row in rows if row["group"] in {"model-check", "fuzz"}] == [
        ("ryo", "model-check"), ("tastemaker", "fuzz"), ("asymptote", "model-check"), ("asymptote", "fuzz"),
    ]
    for row in rows:
        group = row["group"]
        if group in {"model-check", "fuzz"}:
            assert row["label"] == f"{row['product']}-{group}"
            assert row["profile"] == group
            assert row["runner"] == "ubuntu-26.04"
        assert row["selector"] == (f"--tool={row['tool']}" if group == "mutants" else f"--groups={group}")
    assert [row["group"] for row in planner.nightly_rows("tastemaker")] == ["tool-audit", "fuzz"]
