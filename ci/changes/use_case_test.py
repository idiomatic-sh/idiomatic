"""What the `changes` job's use case promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.changes.builds.interface import Builds, WorkspaceCrates
from ci.changes.diff.interface import Diff
from ci.changes.manifest.interface import Manifest
from ci.changes.use_case import DECIDED, CrateTarget, Plan, Refused, Request, UseCase, shared
from ci.groups.use_case_test import FakeManifest as FakeGroups

DEFAULT_GRAPHS: dict[str, WorkspaceCrates] = {
    "ryo": WorkspaceCrates(
        members={
            "idiomatic-sh-ryo-table": "projects/ryo/crates/kernel/table/interface",
            "idiomatic-sh-ryo-engine": "projects/ryo/crates/engine",
            "idiomatic-sh-ryo": "projects/ryo/crates/edges/cli",
        },
        rdeps={
            "idiomatic-sh-ryo-table": frozenset({"idiomatic-sh-ryo-engine"}),
            "idiomatic-sh-ryo-engine": frozenset({"idiomatic-sh-ryo"}),
            "idiomatic-sh-ryo": frozenset(),
        },
    ),
    "tastemaker": WorkspaceCrates(
        members={
            "idiomatic-sh-tastemaker-core": "projects/tastemaker/crates/core",
            "idiomatic-sh-tastemaker": "projects/tastemaker/cli",
        },
        rdeps={
            "idiomatic-sh-tastemaker-core": frozenset({"idiomatic-sh-tastemaker"}),
            "idiomatic-sh-tastemaker": frozenset(),
        },
    ),
    "asymptote": WorkspaceCrates(
        members={
            "idiomatic-sh-asymptote-core": "projects/asymptote/crates/core",
            "idiomatic-sh-asymptote": "projects/asymptote/cli",
        },
        rdeps={
            "idiomatic-sh-asymptote-core": frozenset({"idiomatic-sh-asymptote"}),
            "idiomatic-sh-asymptote": frozenset(),
        },
    ),
}

DEFAULT_CRATES: dict[str, tuple[tuple[str, str], ...]] = {
    "ryo": (
        ("table", "idiomatic-sh-ryo-table"),
        ("engine", "idiomatic-sh-ryo-engine"),
        ("cli", "idiomatic-sh-ryo"),
    ),
    "tastemaker": (
        ("core", "idiomatic-sh-tastemaker-core"),
        ("cli", "idiomatic-sh-tastemaker"),
    ),
    "asymptote": (
        ("core", "idiomatic-sh-asymptote-core"),
        ("cli", "idiomatic-sh-asymptote"),
    ),
}

DEFAULT_LOCK_CRATES: dict[str, frozenset[str]] = {
    "ryo": frozenset({"engine"}),
    "tastemaker": frozenset(),
    "asymptote": frozenset({"core"}),
}


class FakeDiff(Diff):
    """The paths the pull request changes."""

    def __init__(self, paths: tuple[str, ...]) -> None:
        self.changed = paths
        self.seen_bases: list[str] = []

    def paths(self, base: str = "") -> tuple[str, ...]:
        self.seen_bases.append(base)
        return self.changed


class FakeBuilds(Builds):
    """Products that locally build against another product's tree via `[patch.crates-io]`."""

    def __init__(
        self,
        built: dict[str, set[str]] | None = None,
        graphs: dict[str, WorkspaceCrates] | None = None,
    ) -> None:
        self.table = {} if built is None else built
        self.graphs = DEFAULT_GRAPHS if graphs is None else graphs

    def msrv(self, product: str) -> str:
        return "1.97"

    def built_on(self, product: str) -> frozenset[str]:
        return frozenset(self.table.get(product, set()))

    def crate_graph(self, product: str) -> WorkspaceCrates:
        return self.graphs.get(product, WorkspaceCrates())


class FakeManifest(Manifest):
    """Products whose `asymptote.toml` tool targets reference another product or per-crate tools."""

    def __init__(
        self,
        named: dict[str, set[str]] | None = None,
        declared: dict[str, tuple[tuple[str, str], ...]] | None = None,
        locks: dict[str, frozenset[str]] | None = None,
    ) -> None:
        self.table = {} if named is None else named
        self.declared = DEFAULT_CRATES if declared is None else declared
        self.locks = DEFAULT_LOCK_CRATES if locks is None else locks

    def named(self, product: str) -> frozenset[str]:
        return frozenset(self.table.get(product, set()))

    def crates(self, product: str) -> tuple[tuple[str, str], ...]:
        return self.declared.get(product, ())

    def lock_crates(self, product: str, group: str = "crate") -> frozenset[str]:
        if group == "coverage":
            return frozenset(short for short, _ in self.crates(product))
        return self.locks.get(product, frozenset())


def job(
    *paths: str,
    built: dict[str, set[str]] | None = None,
    named: dict[str, set[str]] | None = None,
) -> UseCase:
    return UseCase(FakeDiff(paths), FakeBuilds(built), FakeManifest(named), FakeGroups({}))


def pull_request(
    *paths: str,
    built: dict[str, set[str]] | None = None,
    named: dict[str, set[str]] | None = None,
):
    return job(*paths, built=built, named=named).run(Request("pull_request", ""))


def test_a_change_to_root_only_documents_runs_no_products() -> None:
    plan = pull_request("README.md", "LICENSE", "_typos.toml")
    assert plan.products == ()
    assert plan.crates == ()
    assert plan.perf_products == ()
    assert plan.skips == DECIDED


@pytest.mark.parametrize(
    "path",
    [
        "ci/dispatch/use_case.py",
        "ci/release/publish/adapters/cargo/adapter.py",
        "ci/workflows_test.py",
        ".github/actionlint.yaml",
        ".github/workflows/nightly.yml",
        ".github/workflows/release.yml",
    ],
)
def test_root_only_ci_paths_skip_product_jobs_and_preserve_crate_scope(path: str) -> None:
    assert not shared(path)
    assert pull_request(path) == Plan(products=(), crates=(), perf_products=(), skips=DECIDED)
    cli = "projects/ryo/crates/edges/cli/src/main.rs"
    assert pull_request(path, cli) == pull_request(cli)


def test_agent_instructions_are_root_documents_and_preserve_product_changes() -> None:
    instructions = ("AGENTS.md", "CLAUDE.md")
    assert pull_request(*instructions) == pull_request("README.md")
    product = "projects/ryo/crates/edges/cli/src/main.rs"
    assert pull_request(*instructions, product) == pull_request(product)


def test_a_change_inside_ryo_closes_over_affected_crates_only() -> None:
    cli_only = pull_request("projects/ryo/crates/edges/cli/src/main.rs", "projects/ryo/CHANGELOG.md")
    assert cli_only.products == ("ryo",)
    assert cli_only.crates == (CrateTarget("ryo", "cli"),)
    assert cli_only.perf_products == ("ryo",)
    assert cli_only.skips == ()

    table_change = pull_request("projects/ryo/crates/kernel/table/interface/src/lib.rs")
    assert table_change.crates == (
        CrateTarget("ryo", "table"),
        CrateTarget("ryo", "engine"),
        CrateTarget("ryo", "cli"),
    )


def test_a_product_readme_edit_fails_closed_to_run_readme_tests() -> None:
    plan = pull_request("projects/asymptote/README.md")
    assert plan.products == ("asymptote",)
    assert plan.crates == (CrateTarget("asymptote", "core"), CrateTarget("asymptote", "cli"))


def test_simultaneous_edit_to_product_and_reader_runs_all_reader_crates() -> None:
    plan = pull_request(
        "projects/ryo/crates/edges/cli/src/main.rs",
        "projects/tastemaker/cli/src/main.rs",
        built={"tastemaker": {"ryo"}},
    )
    assert plan.products == ("ryo", "tastemaker")
    assert plan.crates == (
        CrateTarget("ryo", "cli"),
        CrateTarget("tastemaker", "core"),
        CrateTarget("tastemaker", "cli"),
    )


def test_a_workspace_config_edit_fails_closed_to_all_product_crates() -> None:
    plan = pull_request("projects/ryo/Cargo.toml")
    assert plan.crates == (
        CrateTarget("ryo", "table"),
        CrateTarget("ryo", "engine"),
        CrateTarget("ryo", "cli"),
    )


def test_a_lockfile_edit_triggers_only_lock_owning_crates() -> None:
    plan = pull_request("projects/ryo/.asymptote/operations/abc.lock")
    assert plan.products == ("ryo",)
    assert plan.crates == (CrateTarget("ryo", "engine"),)
    assert plan.skips == ()


def test_tastemaker_operation_lock_runs_coverage_without_crate_or_cross_os_jobs() -> None:
    selection = job("projects/tastemaker/.asymptote/operations/abc.lock")
    plan = selection.run(Request("pull_request", ""))
    assert plan.products == ("tastemaker",)
    assert plan.crates == ()
    assert selection.crate_rows(plan) == []
    assert plan.skips == ("check-cross-os", "crate", "check-perf")
    rows = selection.coverage_rows(plan)
    assert {(row["coverage_group"], row["package"]) for row in rows} == {
        ("coverage/core", "idiomatic-sh-tastemaker-core"),
        ("coverage/cli", "idiomatic-sh-tastemaker"),
    }
    assert [row["first"] for row in rows] == [True, False]


def test_operation_locks_extend_coverage_once_without_widening_a_source_change() -> None:
    plan = pull_request(
        "projects/tastemaker/cli/src/main.rs",
        "projects/tastemaker/.asymptote/operations/abc.lock",
        "projects/tastemaker/.asymptote/operations/def.lock",
    )
    assert plan.crates == (CrateTarget("tastemaker", "cli"),)
    assert plan.coverage_crates == (CrateTarget("tastemaker", "cli"), CrateTarget("tastemaker", "core"))
    assert plan.skips == ("check-perf",)


def test_a_change_under_ryo_e2e_gate_runs_only_ryo_and_closes_over_readers() -> None:
    plan = pull_request("tools/perf/e2e-gate/runner/src/gate.rs", "tools/perf/e2e-gate/runner/src/main.rs")
    assert plan.products == ("ryo",)
    assert plan.crates == ()
    assert plan.perf_products == ("ryo",)
    assert plan.skips == ("check-cross-os", "check-coverage", "crate")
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
    assert plan.skips == ("check-perf",)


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
    assert pull_request(skill, "ci/changes/use_case.py") == pull_request("ci/changes/use_case.py")


def test_the_readers_are_closed_over_local_builds_and_manifest_targets() -> None:
    built = {"tastemaker": {"ryo"}}
    named = {"asymptote": {"tastemaker"}}
    assert pull_request("projects/ryo/crates/edges/cli/src/main.rs", built=built, named=named).products == ("ryo", "tastemaker", "asymptote")
    assert pull_request("projects/tastemaker/cli/src/main.rs", built=built, named=named).products == ("tastemaker", "asymptote")
    assert pull_request("projects/asymptote/cli/src/main.rs", built=built, named=named).products == ("asymptote",)


@pytest.mark.parametrize(
    "path",
    [
        ".github/workflows/check.yml",
        ".github/scripts/sccache-gha.js",
        "ci/changes/use_case.py",
        "ci/groups/manifest/adapters/file/adapter.py",
        "ci/tag/use_case.py",
        "ci/scripts/checks/cargo_scope.py",
        "ci/release_tools/command.py",
        ".github/workflows/nightly.yml.bak",
        "tools/install.py",
        "tools/lints/src/lib.rs",
        "tools/perf/instrumentation/interface/src/lib.rs",
        "tools/perf/runners/replay/src/lib.rs",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "clippy.toml",
        "rustfmt.toml",
        ".gitattributes",
        ".gitignore",
        "tastemaker.toml",
        "tastemaker.lock",
        "asymptote.toml",
    ],
)
def test_a_shared_path_checks_every_product_and_crate(path: str) -> None:
    assert shared(path)
    plan = pull_request(path)
    assert plan.products == ("ryo", "tastemaker", "asymptote")
    assert plan.crates == (
        CrateTarget("ryo", "table"),
        CrateTarget("ryo", "engine"),
        CrateTarget("ryo", "cli"),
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
        ("unknown/guide.md", "unknown/guide.md is neither shared nor the root's alone: name it in SHARED or ROOT_ONLY of ci/changes/use_case.py"),
        ("projects/nope/docs/file.md", "projects/nope/docs/file.md is in no product's directory: ryo, tastemaker, asymptote"),
        ("projects/nope/src/lib.rs", "projects/nope/src/lib.rs is in no product's directory: ryo, tastemaker, asymptote"),
        ("projects/ryo", "projects/ryo is in no product's directory: ryo, tastemaker, asymptote"),
        ("README.md/x", "README.md/x is neither shared nor the root's alone: name it in SHARED or ROOT_ONLY of ci/changes/use_case.py"),
    ],
)
def test_a_path_no_list_names_is_refused_not_guessed(path: str, refusal: str) -> None:
    with pytest.raises(Refused) as refused:
        pull_request("projects/ryo/crates/edges/cli/src/main.rs", path)
    assert str(refused.value) == refusal


def test_a_hand_run_checks_only_the_named_product_and_pushes_are_refused() -> None:
    with pytest.raises(Refused, match="push starts no check"):
        job().run(Request("push", ""))
    handed = job().run(Request("workflow_dispatch", "asymptote"))
    assert handed.products == ("asymptote",)
    assert handed.crates == (CrateTarget("asymptote", "core"), CrateTarget("asymptote", "cli"))
    assert handed.perf_products == ()
    assert handed.skips == ("check-perf",)
    handed_ryo = job().run(Request("workflow_dispatch", "ryo"))
    assert handed_ryo.products == ("ryo",)
    assert handed_ryo.crates == (CrateTarget("ryo", "table"), CrateTarget("ryo", "engine"), CrateTarget("ryo", "cli"))
    assert handed_ryo.perf_products == ("ryo",)
    assert handed_ryo.skips == ()
    with pytest.raises(Refused) as refused:
        job().run(Request("workflow_dispatch", ""))
    assert str(refused.value) == "'' is not a product: ryo, tastemaker, asymptote"
    with pytest.raises(Refused) as refused:
        job().run(Request("schedule", ""))
    assert str(refused.value) == "schedule starts no check"


def test_a_stacked_pull_request_forwards_its_base_ref_to_diff() -> None:
    diff = FakeDiff(("projects/ryo/crates/engine/src/lib.rs",))
    plan = UseCase(diff, FakeBuilds(), FakeManifest(), FakeGroups({})).run(Request("pull_request", "", "perf/wave-a-engine-cpu-rss"))
    assert plan.products == ("ryo",)
    assert plan.crates == (CrateTarget("ryo", "engine"), CrateTarget("ryo", "cli"))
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
    plan = selection.run(Request("pull_request", ""))
    assert plan.lint_products == ("ryo",)
    assert plan.products == plan.crates == plan.perf_products == ()
    assert selection.workspace_rows(plan) == plan.shards() == []
    assert plan.skips == tuple(name for name in DECIDED if name != "check-lint")


def test_lint_only_products_never_enter_the_verified_set():
    plan = pull_request("projects/ryo/CHANGELOG.md", "projects/asymptote/cli/src/main.rs", "projects/asymptote/docs/topics.md")
    assert plan.products == ("asymptote",)
    assert plan.lint_products == ("asymptote", "ryo")
    assert plan.crates == (CrateTarget("asymptote", "cli"),)
    assert plan.skips == ("check-perf",)


def test_root_documents_skip_product_jobs_but_fixtures_do_not():
    assert pull_request("docs/guide.md", "README.md", "tools/perf/e2e-gate/PLAN.md").skips == DECIDED
    assert pull_request("projects/ryo/crates/engine/tests/fixtures/input.md").products == ("ryo",)


def test_shared_changelogs_skip_product_jobs():
    selection = job("tastemaker/CHANGELOG.md", "tastemaker/specs/ci/0.3.2/CHANGELOG.md", "tastemaker/benchmarks/CHANGELOG.md")
    assert selection.run(Request("pull_request", "")).skips == DECIDED


@pytest.mark.parametrize("path", [
    "tastemaker/rules/adapter-at-root/0.1.0/rule.toml",
    "tastemaker/templates/collection/0.1.1/template.toml",
    "tastemaker/benchmarks/rules/empty-else/0.1.0/rule.toml",
])
def test_shared_definitions_lint_every_product_and_run_all_tastemaker_checks(path):
    selection = job(path, named={"asymptote": {"tastemaker"}})
    selection.groups = FakeGroups({"tastemaker": {"memory"}})
    plan = selection.run(Request("pull_request", ""))
    assert plan.products == ("tastemaker",)
    assert plan.lint_only == ("ryo", "asymptote")
    assert plan.crates == (CrateTarget("tastemaker", "core"), CrateTarget("tastemaker", "cli"))
    assert plan.skips == ("check-perf",)
    row, = selection.workspace_rows(plan)
    assert row["product"] == "tastemaker"
    assert {"product": "tastemaker", "suite": "memory"} in selection.release_test_rows(plan)


def test_shared_definitions_keep_full_tastemaker_checks_alongside_narrow_crate_changes():
    plan = pull_request("tastemaker/rules.toml", "projects/tastemaker/cli/src/main.rs", "projects/ryo/crates/edges/cli/src/main.rs")
    assert plan.products == ("ryo", "tastemaker")
    assert plan.lint_only == ("asymptote",)
    assert plan.crates == (CrateTarget("ryo", "cli"), CrateTarget("tastemaker", "core"), CrateTarget("tastemaker", "cli"))


def test_only_an_api_package_adds_the_macos_group():
    selection = job("projects/ryo/Cargo.toml")
    selection.groups = FakeGroups({"ryo": {"python-release", "memory"}}, api_packages={"ryo": "idiomatic-sh-ryo-engine"})
    plan = selection.run(Request("pull_request", ""))
    assert [row["macos_groups"] for row in selection.crate_rows(plan)] == ["cross-os", "cross-os,api", "cross-os"]
    assert selection.workspace_rows(plan) == [{
        "product": "ryo", "msrv": "1.97", "packages": "",
    }]
    assert selection.release_test_rows(plan) == [
        {"product": "ryo", "suite": suite} for suite in ("linux-check", "smoke", "memory", "python-release")
    ]


def test_memory_is_deduplicated_only_within_the_owning_product():
    selection = job("projects/tastemaker/crates/core/src/lib.rs", "projects/asymptote/cli/src/main.rs")
    selection.groups = FakeGroups({"tastemaker": {"memory", "crate/core"}, "asymptote": {"memory", "crate/core"}})
    plan = selection.run(Request("pull_request", ""))
    assert plan.crates == (
        CrateTarget("tastemaker", "core"),
        CrateTarget("tastemaker", "cli"),
        CrateTarget("asymptote", "cli"),
    )
    assert selection.release_test_rows(plan) == [
        {"product": "tastemaker", "suite": "linux-check"},
        {"product": "tastemaker", "suite": "smoke"},
        {"product": "asymptote", "suite": "linux-check"},
        {"product": "asymptote", "suite": "smoke"},
        {"product": "asymptote", "suite": "memory"},
    ]


@pytest.mark.parametrize(("api", "macos"), [
    ("idiomatic-sh-ryo", "cross-os,api"),
    ("idiomatic-sh-ryo-engine", "cross-os,api"),
    ("idiomatic-sh-ryo-table", "cross-os"),
])
def test_macos_api_follows_the_reverse_dependency_closure(api, macos):
    selection = job("projects/ryo/crates/engine/src/lib.rs")
    selection.groups = FakeGroups({"ryo": set()}, api_packages={"ryo": api})
    row, = selection.workspace_rows(selection.run(Request("pull_request", "")))
    assert row["packages"] == "idiomatic-sh-ryo-engine,idiomatic-sh-ryo"
    plan = selection.run(Request("pull_request", ""))
    rows = selection.crate_rows(plan)
    assert [item["package"] for item in rows] == row["packages"].split(",")
    assert [item["coverage_group"] for item in selection.coverage_rows(plan)] == ["coverage/engine", "coverage/cli"]
    assert [item["first"] for item in rows] == [True, False]
    assert [item["macos_writer"] for item in rows] == [True, macos == "cross-os,api"]
    assert [item["package"] for item in rows if item["macos_groups"] == "cross-os,api"] == (
        [api] if macos == "cross-os,api" else []
    )


@pytest.mark.parametrize("path", [
    "projects/ryo/Cargo.toml",
    "projects/ryo/Cargo.lock",
    "projects/ryo/tastemaker.lock",
    "projects/ryo/.asymptote/operations/tests.lock",
    "projects/ryo/crates/kernel/table/interface/src/lib.rs",
    "tools/perf/e2e-gate/runner/src/main.rs",
    "ci/changes/use_case.py",
])
def test_workspace_inputs_and_empty_or_complete_selections_keep_workspace_checks(path):
    selection = job(path)
    selection.groups = FakeGroups({product: set() for product in DEFAULT_CRATES})
    rows = selection.workspace_rows(selection.run(Request("pull_request", "")))
    assert rows and all(row["packages"] == "" for row in rows)


def test_package_scope_is_per_product_and_readers_keep_workspace_checks():
    selection = job(
        "projects/ryo/crates/edges/cli/src/main.rs",
        "projects/asymptote/cli/src/main.rs",
        built={"tastemaker": {"ryo"}},
    )
    selection.groups = FakeGroups({product: set() for product in DEFAULT_CRATES})
    rows = selection.workspace_rows(selection.run(Request("pull_request", "")))
    assert {row["product"]: row["packages"] for row in rows} == {
        "ryo": "idiomatic-sh-ryo", "tastemaker": "", "asymptote": "idiomatic-sh-asymptote",
    }
