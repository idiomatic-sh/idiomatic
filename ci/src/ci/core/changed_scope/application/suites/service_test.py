"""What the `groups` job's service promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.core.changed_scope.application.suites.service import Service
from ci.core.changed_scope.domain.suites.errors import Refused
from ci.core.changed_scope.domain.suites.service import SUITE_ROWS
from ci.core.changed_scope.domain.suites.types import Request
from ci.core.changed_scope.outbound.manifest.fixtures.fake import FakeManifest
from ci.core.changed_scope.outbound.suites.fixtures.fake import FakeManifest as FakeGroups

# ryo and Tastemaker declare `memory`; asymptote does not.
DECLARED = {
    "ryo": {"lint", "check", "memory"},
    "tastemaker": {"lint", "check", "memory"},
    "asymptote": {"lint", "check"},
}


def kept(product: str, *asked: str, declared: dict[str, set[str]] = DECLARED) -> tuple[str, ...]:
    return Service(FakeManifest(), FakeGroups(declared)).execute(Request(product, asked))


def test_a_product_is_asked_only_the_groups_it_declares_in_the_order_asked() -> None:
    assert kept("asymptote", "memory", "check", "lint") == ("check", "lint")
    assert kept("ryo", "memory", "check", "lint") == ("memory", "check", "lint")


def test_a_group_no_product_declares_is_refused_not_dropped() -> None:
    with pytest.raises(Refused, match="^no product declares scheduled$"):
        kept("ryo", "lint", "scheduled")


def test_a_product_left_with_no_group_is_refused() -> None:
    with pytest.raises(Refused, match="^asymptote declares none of memory$"):
        kept("asymptote", "memory")


def test_a_product_without_its_manifest_is_refused() -> None:
    with pytest.raises(Refused, match="^tastemaker has no suite manifest$"):
        kept("tastemaker", "lint", declared={"ryo": {"lint"}, "asymptote": {"lint"}})


def test_a_name_that_is_no_product_is_refused() -> None:
    with pytest.raises(Refused, match="^nope is not a product: ryo, tastemaker, asymptote$"):
        kept("nope", "lint")


ALL_GROUPS = {group for _, group, _ in SUITE_ROWS}


def test_suite_rows_include_only_scheduled_exclusive_checks() -> None:
    every = ALL_GROUPS
    groups = FakeGroups(
        {
            "ryo": every,
            "tastemaker": every - {"benchmarks", "cpu-instructions", "32bit"},
            "asymptote": every - {"benchmarks", "cpu-instructions", "32bit"},
        },
    )
    scheduled = Service(FakeManifest(), groups).suite_rows()
    assert scheduled[0] == {
        "label": "root",
        "feature": "security",
        "product": "root",
        "architecture": "x86_64",
        "group": "tool-audit",
        "root": ".",
        "profile": "full",
    }
    assert all(row["root"] == f"projects/{row['product']}" for row in scheduled[1:])
    assert any(row["product"] == "ryo" and row["group"] == "benchmarks" for row in scheduled)
    assert any(
        row["product"] == "ryo" and row["group"] == "cpu-instructions" and row["architecture"] == "arm64"
        for row in scheduled
    )
    assert any(row["label"] == "ryo-32bit" and row["group"] == "32bit" for row in scheduled)
    for prod in ("ryo", "tastemaker", "asymptote"):
        mutant_tools = [row["tool"] for row in scheduled if row["product"] == prod and row["group"] == "mutations"]
        assert mutant_tools == ["mutations/core", "mutations/cli"]
    assert not any(row["product"] in ("tastemaker", "asymptote") and row["group"] == "32bit" for row in scheduled)
    assert {g for row in scheduled for g in row["group"].split(",")} == {
        "tool-audit",
        "32bit",
        "cpu-instructions",
        "benchmarks",
        "mutations",
        "model-check",
        "fuzz",
    }

    single = Service(FakeManifest(), FakeGroups({"ryo": every, "tastemaker": every, "asymptote": every})).suite_rows(
        "ryo"
    )
    assert single[0] == scheduled[0]
    assert all(row["product"] == "ryo" for row in single[1:])


def test_a_scheduled_row_whose_group_no_product_declares_is_refused() -> None:
    with pytest.raises(Refused, match="^no product declares "):
        Service(FakeManifest(), FakeGroups(DECLARED)).suite_rows("ryo")


def test_verification_is_independent_per_product_and_optional_everywhere() -> None:
    required = ALL_GROUPS - {"model-check", "fuzz"}
    declared = {"ryo": required, "tastemaker": {"mutations"}, "asymptote": {"mutations"}}
    planner = Service(FakeManifest(), FakeGroups(declared))
    assert {row["group"] for row in planner.suite_rows()} == required | {"tool-audit"}
    declared.update(ryo=required | {"model-check"}, tastemaker={"fuzz"}, asymptote={"model-check", "fuzz"})
    rows = planner.suite_rows()
    assert [(row["product"], row["group"]) for row in rows if row["group"] in {"model-check", "fuzz"}] == [
        ("ryo", "model-check"),
        ("tastemaker", "fuzz"),
        ("asymptote", "model-check"),
        ("asymptote", "fuzz"),
    ]
    for row in rows:
        group = row["group"]
        if group in {"model-check", "fuzz"}:
            assert row["label"] == f"{row['product']}-{group}"
            assert row["profile"] == group
            assert row["architecture"] == "x86_64"
    assert [row["group"] for row in planner.suite_rows("tastemaker")] == ["tool-audit", "fuzz"]


@pytest.mark.parametrize("api", [None, "idiomatic-sh-ryo-engine", "idiomatic-sh-ryo-table"])
def test_cross_os_rows_select_api_and_write_each_cache_once(api):
    manifest = FakeManifest()
    groups = FakeGroups(DECLARED, api_packages={"ryo": api} if api else {})
    planner = Service(manifest, groups)
    rows = planner.cross_os_rows("ryo")
    assert [(row["crate"], row["package"]) for row in rows] == list(manifest.crates("ryo"))
    assert [row["first"] for row in rows] == [True, False, False]
    assert [row["groups"] for row in rows] == ["cross-os,api" if row["package"] == api else "cross-os" for row in rows]
    assert [row["writer"] for row in rows] == [True, api is not None, False]
    assert (
        planner.cross_os_rows("")
        == planner.cross_os_rows("all")
        == [row for product in DECLARED for row in planner.cross_os_rows(product)]
    )
