"""What the `changes` job's service promises, over fakes of every port."""

from __future__ import annotations

from dataclasses import replace

import pytest

from ci.core.changed_scope.application.changes.service import Service
from ci.core.changed_scope.domain.changes.errors import Refused
from ci.core.changed_scope.domain.changes.service import DECIDED
from ci.core.changed_scope.domain.changes.types import CrateTarget, Plan, Request
from ci.core.changed_scope.outbound.builds.fixtures.fake import (
    FakeBuilds,
)
from ci.core.changed_scope.outbound.diff.fixtures.fake import FakeDiff
from ci.core.changed_scope.outbound.manifest.fixtures.fake import (
    DEFAULT_CRATES,
    FakeManifest,
)
from ci.core.changed_scope.outbound.suites.fixtures.fake import (
    FakeManifest as FakeGroups,
)


def job(
    *paths: str,
    built: dict[str, set[str]] | None = None,
    named: dict[str, set[str]] | None = None,
) -> Service:
    return Service(FakeDiff(paths), FakeBuilds(built), FakeManifest(named), FakeGroups({}))


def pull_request(
    *paths: str,
    built: dict[str, set[str]] | None = None,
    named: dict[str, set[str]] | None = None,
):
    return job(*paths, built=built, named=named).execute(Request("pull_request", ""))


def test_a_change_to_root_only_documents_runs_no_products() -> None:
    plan = pull_request("README.md", "LICENSE", "_typos.toml")
    assert plan.products == ()
    assert plan.crates == ()
    assert plan.perf_products == ()
    assert plan.skips == DECIDED


@pytest.mark.parametrize(
    "path",
    [
        "ci/src/ci/core/release/inbound/use_cases/dispatch/use_case.py",
        "ci/src/ci/core/release/outbound/publish/adapters/cargo/adapter.py",
        "ci/src/ci/core/changed_scope/workflows_test.py",
        "ci/src/ci/cli/changed_scope/changes_test.py",
        "ci/tests/example.py",
        "ci/tastemaker/package.toml",
        "ci/src/ci/core/coverage/application/measurement/service_test.py",
        "tastemaker/benchmarks/CHANGELOG.md",
        "tastemaker/specs/ci/0.3.12/CHANGELOG.md",
        "tastemaker.lock",
        ".vale.ini",
        ".github/workflows/nightly.yml",
        ".github/workflows/release.yml",
    ],
)
def test_root_only_ci_paths_skip_product_jobs_and_preserve_crate_scope(path: str) -> None:
    assert pull_request(path) == Plan(products=(), affected_crates=(), perf_products=(), skips=DECIDED)
    cli = "projects/ryo/crates/sdk/src/lib.rs"
    assert pull_request(path, cli) == pull_request(cli)


def test_agent_instructions_are_root_documents_and_preserve_product_changes() -> None:
    instructions = ("AGENTS.md", "CLAUDE.md")
    assert pull_request(*instructions) == pull_request("README.md")
    product = "projects/ryo/crates/sdk/src/lib.rs"
    assert pull_request(*instructions, product) == pull_request(product)


def test_a_change_inside_ryo_closes_over_affected_crates_only() -> None:
    sdk_only = pull_request("projects/ryo/crates/sdk/src/lib.rs", "projects/ryo/CHANGELOG.md")
    assert sdk_only.products == ("ryo",)
    assert sdk_only.crates == (CrateTarget("ryo", "sdk"),)
    assert sdk_only.perf_products == ("ryo",)
    assert sdk_only.skips == ()

    table_change = pull_request("projects/ryo/crates/kernel/table/interface/src/lib.rs")
    assert table_change.crates == (
        CrateTarget("ryo", "table"),
        CrateTarget("ryo", "engine"),
        CrateTarget("ryo", "sdk"),
    )


def test_a_product_readme_edit_fails_closed_to_run_readme_tests() -> None:
    plan = pull_request("projects/asymptote/README.md")
    assert plan.products == ("asymptote",)
    assert plan.crates == (CrateTarget("asymptote", "core"), CrateTarget("asymptote", "cli"))


def test_simultaneous_edit_to_product_and_reader_runs_all_reader_crates() -> None:
    plan = pull_request(
        "projects/ryo/crates/sdk/src/lib.rs",
        "projects/tastemaker/cli/src/main.rs",
        built={"tastemaker": {"ryo"}},
    )
    assert plan.products == ("ryo", "tastemaker")
    assert plan.crates == (
        CrateTarget("ryo", "sdk"),
        CrateTarget("tastemaker", "core"),
        CrateTarget("tastemaker", "cli"),
    )


def test_a_workspace_config_edit_fails_closed_to_all_product_crates() -> None:
    plan = pull_request("projects/ryo/Cargo.toml")
    assert plan.crates == (
        CrateTarget("ryo", "table"),
        CrateTarget("ryo", "engine"),
        CrateTarget("ryo", "sdk"),
    )


def test_a_lockfile_edit_triggers_only_lock_owning_crates() -> None:
    plan = pull_request("projects/ryo/.asymptote/operations/abc.lock")
    assert plan.products == ("ryo",)
    assert plan.crates == (CrateTarget("ryo", "engine"),)
    assert plan.skips == ()


def test_a_change_under_ryo_e2e_gate_runs_only_ryo_and_closes_over_readers() -> None:
    plan = pull_request("tools/perf/e2e-gate/runner/src/gate.rs", "tools/perf/e2e-gate/runner/src/main.rs")
    assert plan.products == ("ryo",)
    assert plan.crates == ()
    assert plan.perf_products == ("ryo",)
    assert plan.skips == ("cross-os", "coverage", "crate")
    closed = pull_request("tools/perf/e2e-gate/runner/src/gate.rs", built={"tastemaker": {"ryo"}})
    assert closed.products == ("ryo", "tastemaker")
    assert closed.crates == (CrateTarget("tastemaker", "core"), CrateTarget("tastemaker", "cli"))
    assert closed.perf_products == ("ryo",)
    assert closed.skips == ()


def test_a_change_inside_asymptote_runs_only_asymptote() -> None:
    plan = pull_request("projects/asymptote/tastemaker.lock")
    assert plan.products == ("asymptote",)
    assert plan.crates == (CrateTarget("asymptote", "core"), CrateTarget("asymptote", "cli"))
    assert plan.perf_products == ()
    assert plan.skips == ("performance",)


def test_contributor_skills_run_only_repository_checks_and_leave_other_paths_alone() -> None:
    skill = ".agents/skills/asymptote/SKILL.md"
    extra = ".agents/skills/asymptote/reference.md"
    plan = pull_request(skill)
    assert plan.products == ()
    assert plan.crates == ()
    assert plan.perf_products == ()
    assert plan.skips == DECIDED
    assert pull_request(extra) == plan
    assert pull_request(skill, extra, "README.md") == pull_request("README.md")
    assert pull_request(skill, "ci/src/ci/core/changed_scope/domain/changes/service.py") == pull_request(
        "ci/src/ci/core/changed_scope/domain/changes/service.py"
    )


def test_the_readers_are_closed_over_local_builds_and_manifest_targets() -> None:
    built = {"tastemaker": {"ryo"}}
    named = {"asymptote": {"tastemaker"}}
    assert pull_request("projects/ryo/crates/sdk/src/lib.rs", built=built, named=named).products == (
        "ryo",
        "tastemaker",
        "asymptote",
    )
    assert pull_request("projects/tastemaker/cli/src/main.rs", built=built, named=named).products == (
        "tastemaker",
        "asymptote",
    )
    assert pull_request("projects/asymptote/cli/src/main.rs", built=built, named=named).products == ("asymptote",)


@pytest.mark.parametrize(
    "path",
    [
        "tools/perf/instrumentation/interface/src/lib.rs",
        "tools/perf/runners/replay/src/lib.rs",
    ],
)
def test_ryo_perf_tooling_runs_only_ryo_and_closes_over_readers(path: str) -> None:
    plan = pull_request(path)
    assert plan.products == ("ryo",)
    assert plan.perf_products == ("ryo",)
    closed = pull_request(path, built={"tastemaker": {"ryo"}})
    assert closed.products == ("ryo", "tastemaker")


@pytest.mark.parametrize(
    "path",
    [
        "tools/install.py",
        "tools/lints/src/lib.rs",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "clippy.toml",
        "rustfmt.toml",
        ".gitattributes",
        ".gitignore",
    ],
)
def test_a_shared_path_checks_every_product_and_crate(path: str) -> None:
    plan = pull_request(path)
    assert plan.products == ("ryo", "tastemaker", "asymptote")
    assert plan.crates == (
        CrateTarget("ryo", "table"),
        CrateTarget("ryo", "engine"),
        CrateTarget("ryo", "sdk"),
        CrateTarget("tastemaker", "core"),
        CrateTarget("tastemaker", "cli"),
        CrateTarget("asymptote", "core"),
        CrateTarget("asymptote", "cli"),
    )
    assert plan.perf_products == ("ryo",)
    assert plan.skips == ()


@pytest.mark.parametrize(
    ("path", "refusal"),
    [
        (
            "unknown/guide.md",
            "unknown/guide.md has no verification scope: classify it in ci/src/ci/core/changed_scope/domain/changes/service.py",
        ),
        (
            "projects/nope/docs/file.md",
            "projects/nope/docs/file.md is in no product's directory: ryo, tastemaker, asymptote",
        ),
        (
            "projects/nope/src/lib.rs",
            "projects/nope/src/lib.rs is in no product's directory: ryo, tastemaker, asymptote",
        ),
        ("projects/ryo", "projects/ryo is in no product's directory: ryo, tastemaker, asymptote"),
        (
            "README.md/x",
            "README.md/x has no verification scope: classify it in ci/src/ci/core/changed_scope/domain/changes/service.py",
        ),
    ],
)
def test_a_path_no_list_names_is_refused_not_guessed(path: str, refusal: str) -> None:
    with pytest.raises(Refused) as refused:
        pull_request("projects/ryo/crates/sdk/src/lib.rs", path)
    assert str(refused.value) == refusal


def test_full_runs_and_local_product_dispatch() -> None:
    for event in ("push", "workflow_dispatch"):
        assert job().execute(Request(event, "")) == pull_request("rust-toolchain.toml")
    handed = job().execute(Request("workflow_dispatch", "asymptote"))
    assert handed.products == ("asymptote",)
    assert handed.crates == (CrateTarget("asymptote", "core"), CrateTarget("asymptote", "cli"))
    assert handed.perf_products == ()
    assert handed.skips == ("performance",)
    handed_ryo = job().execute(Request("workflow_dispatch", "ryo"))
    assert handed_ryo.products == ("ryo",)
    assert handed_ryo.crates == (CrateTarget("ryo", "table"), CrateTarget("ryo", "engine"), CrateTarget("ryo", "sdk"))
    assert handed_ryo.perf_products == ("ryo",)
    assert handed_ryo.skips == ()
    with pytest.raises(Refused, match="is not a product"):
        job().execute(Request("workflow_dispatch", "invalid"))
    with pytest.raises(Refused) as refused:
        job().execute(Request("schedule", ""))
    assert str(refused.value) == "schedule starts no verification"


def test_a_stacked_pull_request_forwards_its_base_ref_to_diff() -> None:
    diff = FakeDiff(("projects/ryo/crates/engine/src/lib.rs",))
    plan = Service(diff, FakeBuilds(), FakeManifest(), FakeGroups({})).execute(
        Request("pull_request", "", "perf/wave-a-engine-cpu-rss")
    )
    assert plan.products == ("ryo",)
    assert plan.crates == (CrateTarget("ryo", "engine"), CrateTarget("ryo", "sdk"))
    assert plan.perf_products == ("ryo",)
    assert plan.skips == ()
    assert diff.seen_bases == ["perf/wave-a-engine-cpu-rss"]


@pytest.mark.parametrize("size", [1, 6, 7, 25, 28])
def test_shards_partition_each_product_independently(size):
    crates = tuple(CrateTarget("ryo", str(i)) for i in range(size))
    plan = Plan(("ryo", "tastemaker"), (*crates, CrateTarget("tastemaker", "cli")), (), ())
    *rows, last = plan.shards()
    assert last == {"product": "tastemaker", "groups": "crate/cli"}
    assert rows == [{"product": "ryo", "groups": f"crate/{i}"} for i in range(size)]


@pytest.mark.parametrize("path", ["docs/topics.md", "docs/reference/guide.md", "CHANGELOG.md", "LICENSE"])
def test_product_prose_only_lints_its_owner(path):
    selection = job(f"projects/ryo/{path}", built={"tastemaker": {"ryo"}})
    plan = selection.execute(Request("pull_request", ""))
    assert plan.lint_products == ("ryo",)
    assert plan.products == plan.crates == plan.perf_products == ()
    assert selection.workspace_rows(plan) == plan.shards() == []
    assert plan.skips == tuple(name for name in DECIDED if name != "lint")


def test_lint_only_products_never_enter_the_verified_set():
    plan = pull_request(
        "projects/ryo/CHANGELOG.md", "projects/asymptote/cli/src/main.rs", "projects/asymptote/docs/topics.md"
    )
    assert plan.products == ("asymptote",)
    assert plan.lint_products == ("asymptote", "ryo")
    assert plan.crates == (CrateTarget("asymptote", "cli"),)
    assert plan.skips == ("performance",)


def test_root_documents_skip_product_jobs_but_fixtures_do_not():
    assert pull_request("README.md", "tools/perf/e2e-gate/README.md").skips == DECIDED
    assert pull_request("projects/ryo/crates/engine/tests/fixtures/input.md").products == ("ryo",)


@pytest.mark.parametrize(
    "path",
    [
        "tastemaker/rules/adapter/rule.toml",
        "tastemaker/specs/ci/0.3.12/spec.toml",
        "tastemaker/templates/a/template.toml",
    ],
)
def test_shared_definitions_check_architecture_without_verifying_products(path):
    selection = job(path, named={"asymptote": {"tastemaker"}})
    plan = selection.execute(Request("pull_request", ""))
    assert plan.lint_products == plan.architecture_products == ("ryo", "tastemaker", "asymptote")
    assert plan.products == plan.cross_os_crates == plan.coverage_crates == plan.perf_products == ()
    assert plan.crates == (CrateTarget("tastemaker", "core"), CrateTarget("tastemaker", "cli"))
    assert plan.skips == ("cross-os", "coverage", "gates", "tests", "msrv", "performance")
    assert selection.workspace_rows(plan) == selection.release_test_rows(plan) == []


CANARIES = (CrateTarget("ryo", "table"), CrateTarget("tastemaker", "core"), CrateTarget("asymptote", "core"))


@pytest.mark.parametrize(
    "path",
    [
        "ci/src/ci/core/changed_scope/domain/changes/service.py",
        ".github/workflows/check.yml",
        ".github/scripts/sccache-gha.js",
        "ci/pyproject.toml",
        "ci/uv.lock",
        "asymptote.toml",
        "tastemaker.toml",
        "ci/src/ci/core/coverage_extra/service.py",
    ],
)
def test_harness_exercises_one_crate_per_product_without_workspace_checks(path):
    selection = job(path, built={"tastemaker": {"ryo"}})
    plan = selection.execute(Request("pull_request", ""))
    assert plan.lint_products == plan.architecture_products == ("ryo", "tastemaker", "asymptote")
    assert plan.products == plan.affected_crates == plan.perf_products == ()
    assert plan.crates == CANARIES
    assert plan.skips == ("coverage", "gates", "tests", "msrv", "performance")
    assert selection.workspace_rows(plan) == selection.release_test_rows(plan) == []
    assert all(row["first"] for row in selection.crate_rows(plan.crates))


def test_a_missing_canary_fails_closed():
    service = replace(job("ci/uv.lock"), manifest=FakeManifest(declared={}))
    with pytest.raises(Refused, match="ryo declares no canary crate"):
        service.execute(Request("pull_request", ""))


def test_mixed_changes_union_canaries_without_widening_workspace_or_coverage():
    engine = "projects/ryo/crates/engine/src/lib.rs"
    paths = (engine, "ci/uv.lock", "tastemaker/rules/adapter/rule.toml", "ci/tests/setup.py")
    selection = job(*paths)
    plan = selection.execute(Request("pull_request", ""))
    assert plan == pull_request(*reversed(paths))
    assert plan.lint_products == plan.architecture_products == ("ryo", "tastemaker", "asymptote")
    assert plan.products == plan.perf_products == ("ryo",)
    assert plan.affected_crates == (CrateTarget("ryo", "engine"), CrateTarget("ryo", "sdk"))
    assert plan.cross_os_crates == (*plan.affected_crates, *CANARIES)
    assert plan.coverage_crates == plan.affected_crates
    assert plan.crates == (*plan.cross_os_crates, CrateTarget("tastemaker", "cli"))
    assert plan.skips == ()
    assert selection.workspace_rows(plan) == selection.workspace_rows(pull_request(engine))
    assert selection.release_test_rows(plan) == selection.release_test_rows(pull_request(engine))
    assert pull_request(*paths, "tools/install.py") == pull_request("tools/install.py")


def test_shared_rules_do_not_widen_a_product_change():
    plan = pull_request("tastemaker/rules/adapter/rule.toml", "projects/tastemaker/cli/src/main.rs")
    assert plan.products == ("tastemaker",)
    assert plan.cross_os_crates == plan.coverage_crates == (CrateTarget("tastemaker", "cli"),)
    assert plan.crates == (CrateTarget("tastemaker", "cli"), CrateTarget("tastemaker", "core"))
    assert set(plan.architecture_products) == set(DEFAULT_CRATES)
    assert plan.skips == ("performance",)


def test_canary_overlap_and_readers_keep_each_crate_once():
    plan = pull_request("ci/uv.lock", "projects/ryo/Cargo.toml", built={"tastemaker": {"ryo"}})
    assert plan.products == ("ryo", "tastemaker")
    assert plan.crates == (*plan.affected_crates, CANARIES[-1])
    assert len(set(plan.crates)) == len(plan.crates) == 6


def test_workspace_changes_include_all_release_suites():
    selection = job("projects/ryo/Cargo.toml")
    selection = replace(
        selection,
        groups=FakeGroups({"ryo": {"python-release", "memory"}}),
    )
    plan = selection.execute(Request("pull_request", ""))
    assert selection.workspace_rows(plan) == [
        {
            "product": "ryo",
            "packages": "",
        }
    ]
    assert selection.release_test_rows(plan) == [
        {"product": "ryo", "suite": suite} for suite in ("documentation", "memory", "python-release")
    ]


def test_memory_is_deduplicated_only_within_the_owning_product():
    selection = job("projects/tastemaker/crates/core/src/lib.rs", "projects/asymptote/cli/src/main.rs")
    selection = replace(
        selection,
        groups=FakeGroups(
            {"tastemaker": {"memory", "crate/core", "smoke"}, "asymptote": {"memory", "crate/core", "smoke"}}
        ),
    )
    plan = selection.execute(Request("pull_request", ""))
    assert plan.crates == (
        CrateTarget("tastemaker", "core"),
        CrateTarget("tastemaker", "cli"),
        CrateTarget("asymptote", "cli"),
    )
    assert selection.release_test_rows(plan) == [
        {"product": "tastemaker", "suite": "documentation"},
        {"product": "tastemaker", "suite": "smoke"},
        {"product": "asymptote", "suite": "documentation"},
        {"product": "asymptote", "suite": "smoke"},
        {"product": "asymptote", "suite": "memory"},
    ]


def test_workspace_and_crate_rows_follow_the_reverse_dependency_closure():
    selection = job("projects/ryo/crates/engine/src/lib.rs")
    (row,) = selection.workspace_rows(selection.execute(Request("pull_request", "")))
    assert row["packages"] == "idiomatic-sh-ryo-engine,idiomatic-sh-ryo-sdk"
    (crate_row,) = selection.crate_rows(selection.execute(Request("pull_request", "")).crates)
    assert crate_row == {
        "product": "ryo",
        "label": "ryo",
        "groups": "crate/engine,crate/sdk",
        "package": row["packages"],
        "first": True,
    }


@pytest.mark.parametrize("count", [1, 4, 8])
def test_crate_rows_keep_up_to_eight_affected_crates_in_one_shard(count: int) -> None:
    declared = tuple((f"c{i}", f"idiomatic-sh-ryo-c{i}") for i in range(count))
    selection = replace(job(), manifest=FakeManifest(declared={"ryo": declared}))
    crates = tuple(CrateTarget("ryo", short) for short, _ in declared)
    (row,) = selection.crate_rows(crates)
    assert row == {
        "product": "ryo",
        "label": "ryo",
        "groups": ",".join(f"crate/{short}" for short, _ in declared),
        "package": ",".join(pkg for _, pkg in declared),
        "first": True,
    }


@pytest.mark.parametrize(("count", "expected_shards"), [(9, 2), (16, 2), (17, 3), (24, 3), (25, 4), (32, 4), (36, 4)])
def test_crate_rows_shard_large_products_into_balanced_asymptote_group_rows(count: int, expected_shards: int) -> None:
    declared = tuple((f"c{i}", f"idiomatic-sh-ryo-c{i}") for i in range(count))
    selection = replace(job(), manifest=FakeManifest(declared={"ryo": declared}))
    crates = tuple(CrateTarget("ryo", short) for short, _ in declared)
    rows = selection.crate_rows(crates)
    assert len(rows) == expected_shards
    assert [row["label"] for row in rows] == [f"ryo {i + 1}/{expected_shards}" for i in range(expected_shards)]
    assert [row["first"] for row in rows] == [i == 0 for i in range(expected_shards)]
    sizes = [len(str(row["groups"]).split(",")) for row in rows]
    assert max(sizes) - min(sizes) <= 1
    seen_groups = [group for row in rows for group in str(row["groups"]).split(",")]
    seen_packages = [pkg for row in rows for pkg in str(row["package"]).split(",")]
    assert len(seen_groups) == len(set(seen_groups)) == count
    assert set(seen_groups) == {f"crate/{short}" for short, _ in declared}
    assert len(seen_packages) == len(set(seen_packages)) == count
    assert set(seen_packages) == {pkg for _, pkg in declared}


@pytest.mark.parametrize(
    "path",
    [
        "projects/ryo/Cargo.toml",
        "projects/ryo/Cargo.lock",
        "projects/ryo/tastemaker.lock",
        "projects/ryo/.asymptote/operations/tests.lock",
        "projects/ryo/crates/kernel/table/interface/src/lib.rs",
        "tools/perf/e2e-gate/runner/src/main.rs",
        "rust-toolchain.toml",
    ],
)
def test_workspace_inputs_and_empty_or_complete_selections_keep_workspace_checks(path):
    selection = job(path)
    selection = replace(selection, groups=FakeGroups({product: set() for product in DEFAULT_CRATES}))
    rows = selection.workspace_rows(selection.execute(Request("pull_request", "")))
    assert rows and all(row["packages"] == "" for row in rows)


def test_package_scope_is_per_product_and_readers_keep_workspace_checks():
    selection = job(
        "projects/ryo/crates/sdk/src/lib.rs",
        "projects/asymptote/cli/src/main.rs",
        built={"tastemaker": {"ryo"}},
    )
    selection = replace(selection, groups=FakeGroups({product: set() for product in DEFAULT_CRATES}))
    rows = selection.workspace_rows(selection.execute(Request("pull_request", "")))
    assert {row["product"]: row["packages"] for row in rows} == {
        "ryo": "idiomatic-sh-ryo-sdk",
        "tastemaker": "",
        "asymptote": "idiomatic-sh-asymptote",
    }


@pytest.mark.parametrize(
    ("path", "capability"),
    [
        ("ci/src/ci/core/coverage/application/run/service.py", "coverage"),
        ("ci/src/ci/cli/coverage/command.py", "coverage"),
        ("ci/src/ci/core/lint_code/domain/requests/service.py", "msrv"),
        ("ci/src/ci/cli/lint_code/command.py", "msrv"),
        ("ci/src/ci/core/performance/application/run/service.py", "performance"),
        ("ci/src/ci/cli/performance/command.py", "performance"),
    ],
)
def test_canaries_exercise_only_the_changed_capability(path, capability):
    selection = job(path)
    plan = selection.execute(Request("pull_request", ""))
    assert plan.crates == plan.cross_os_crates == CANARIES
    assert plan.products == plan.affected_crates == ()
    assert selection.workspace_rows(plan) == selection.release_test_rows(plan) == []
    assert set(plan.skips) == {"coverage", "msrv", "performance", "tests", "gates"} - {capability}
    assert plan.coverage_crates == (CANARIES if capability == "coverage" else ())
    assert selection.msrv_rows(plan) == (
        [{"product": crate.product, "msrv": "1.97"} for crate in CANARIES] if capability == "msrv" else []
    )
    assert plan.perf_products == (("ryo",) if capability == "performance" else ())


def test_capability_changes_preserve_the_release_scope_of_a_mixed_pr():
    paths = (
        "ci/src/ci/core/coverage/__init__.py",
        "ci/src/ci/core/lint_code/domain/requests/service.py",
        "ci/src/ci/core/performance/__init__.py",
    )
    product = "projects/asymptote/cli/src/main.rs"
    selection = job(product, *paths)
    plan = selection.execute(Request("pull_request", ""))
    assert plan == pull_request(*reversed(paths), product)
    assert plan.products == ("asymptote",)
    assert plan.coverage_crates == plan.cross_os_crates == (CrateTarget("asymptote", "cli"), *CANARIES)
    assert selection.workspace_rows(plan) == selection.workspace_rows(pull_request(product))
    assert [row["product"] for row in selection.msrv_rows(plan)] == [crate.product for crate in CANARIES]
    assert plan.perf_products == ("ryo",)
    assert plan.skips == ()
