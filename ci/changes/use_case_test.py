"""What the `changes` job's use case promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.changes.builds.interface import Builds
from ci.changes.diff.interface import Diff
from ci.changes.manifest.interface import Manifest
from ci.changes.use_case import DECIDED, Refused, Request, UseCase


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

    def __init__(self, built: dict[str, set[str]] | None = None) -> None:
        self.table = {} if built is None else built

    def built_on(self, product: str) -> frozenset[str]:
        return frozenset(self.table.get(product, set()))


class FakeManifest(Manifest):
    """Products whose `asymptote.toml` tool targets reference another product."""

    def __init__(self, named: dict[str, set[str]] | None = None) -> None:
        self.table = {} if named is None else named

    def named(self, product: str) -> frozenset[str]:
        return frozenset(self.table.get(product, set()))


def job(
    *paths: str,
    built: dict[str, set[str]] | None = None,
    named: dict[str, set[str]] | None = None,
) -> UseCase:
    return UseCase(FakeDiff(paths), FakeBuilds(built), FakeManifest(named))


def pull_request(
    *paths: str,
    built: dict[str, set[str]] | None = None,
    named: dict[str, set[str]] | None = None,
):
    return job(*paths, built=built, named=named).run(Request("pull_request", ""))


def test_a_change_to_root_only_documents_runs_no_products() -> None:
    plan = pull_request("README.md", "LICENSE", "_typos.toml")
    assert plan.products == ()
    assert plan.perf_products == ()
    assert plan.skips == DECIDED


def test_agent_instructions_are_root_documents_and_preserve_product_changes() -> None:
    instructions = ("AGENTS.md", "CLAUDE.md")
    assert pull_request(*instructions) == pull_request("README.md")
    product = "projects/ryo/crates/edges/cli/src/main.rs"
    assert pull_request(*instructions, product) == pull_request(product)


def test_a_change_inside_ryo_runs_only_ryo() -> None:
    plan = pull_request("projects/ryo/crates/edges/cli/src/main.rs", "projects/ryo/README.md")
    assert plan.products == ("ryo",)
    assert plan.perf_products == ("ryo",)
    assert plan.skips == ()


def test_a_change_under_ryo_e2e_gate_runs_only_ryo_and_closes_over_readers() -> None:
    plan = pull_request("tools/perf/e2e-gate/e2e-gate.py", "tools/perf/e2e-gate/runner/src/main.rs")
    assert plan.products == ("ryo",)
    assert plan.perf_products == ("ryo",)
    assert plan.skips == ()
    closed = pull_request("tools/perf/e2e-gate/e2e-gate.py", built={"tastemaker": {"ryo"}})
    assert closed.products == ("ryo", "tastemaker")
    assert closed.perf_products == ("ryo",)
    assert closed.skips == ()


def test_a_change_inside_asymptote_runs_only_asymptote() -> None:
    plan = pull_request("projects/asymptote/tastemaker.lock")
    assert plan.products == ("asymptote",)
    assert plan.perf_products == ()
    assert plan.skips == ("check-perf",)


def test_contributor_skills_run_only_repository_checks_and_leave_other_paths_alone() -> None:
    skill = ".agents/skills/asymptote/SKILL.md"
    extra = ".agents/skills/asymptote/reference.md"
    plan = pull_request(skill)
    assert plan.products == ()
    assert plan.perf_products == ()
    assert plan.skips == DECIDED
    assert pull_request(extra) == plan
    assert pull_request(skill, extra, "README.md") == pull_request("README.md")
    assert pull_request(skill, "ci/changes/use_case.py") == pull_request("ci/changes/use_case.py")


def test_the_readers_are_closed_over_local_builds_and_manifest_targets() -> None:
    built = {"tastemaker": {"ryo"}}
    named = {"asymptote": {"tastemaker"}}
    assert pull_request("projects/ryo/cli/src/main.rs", built=built, named=named).products == ("ryo", "tastemaker", "asymptote")
    assert pull_request("projects/tastemaker/cli/src/main.rs", built=built, named=named).products == ("tastemaker", "asymptote")
    assert pull_request("projects/asymptote/cli/src/main.rs", built=built, named=named).products == ("asymptote",)


@pytest.mark.parametrize(
    "path",
    [
        ".github/workflows/check.yml",
        "ci/changes/use_case.py",
        "tools/install.py",
        "tools/lints/src/lib.rs",
        "tools/perf/instrumentation/interface/src/lib.rs",
        "tools/perf/runners/replay/src/lib.rs",
        "rust-toolchain.toml",
        ".cargo/config.toml",
        "tastemaker/rules.toml",
        "tastemaker.toml",
        "asymptote.toml",
    ],
)
def test_a_shared_path_checks_every_product(path: str) -> None:
    plan = pull_request(path)
    assert plan.products == ("ryo", "tastemaker", "asymptote")
    assert plan.perf_products == ("ryo",)
    assert plan.skips == ()


@pytest.mark.parametrize(
    ("path", "refusal"),
    [
        ("docs/guide.md", "docs/guide.md is neither shared nor the root's alone: name it in SHARED or ROOT_ONLY of ci/changes/use_case.py"),
        ("projects/nope/src/lib.rs", "projects/nope/src/lib.rs is in no product's directory: ryo, tastemaker, asymptote"),
        ("projects/ryo", "projects/ryo is in no product's directory: ryo, tastemaker, asymptote"),
        ("README.md/x", "README.md/x is neither shared nor the root's alone: name it in SHARED or ROOT_ONLY of ci/changes/use_case.py"),
    ],
)
def test_a_path_no_list_names_is_refused_not_guessed(path: str, refusal: str) -> None:
    with pytest.raises(Refused) as refused:
        pull_request("projects/ryo/cli/src/main.rs", path)
    assert str(refused.value) == refusal


def test_a_push_checks_every_product_and_a_hand_run_the_one_it_names() -> None:
    pushed = job().run(Request("push", ""))
    assert pushed.products == ("ryo", "tastemaker", "asymptote")
    assert pushed.perf_products == ("ryo",)
    assert pushed.skips == ()
    handed = job().run(Request("workflow_dispatch", "asymptote"))
    assert handed.products == ("asymptote",)
    assert handed.perf_products == ()
    assert handed.skips == ("check-perf",)
    handed_ryo = job().run(Request("workflow_dispatch", "ryo"))
    assert handed_ryo.products == ("ryo",)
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
    plan = UseCase(diff, FakeBuilds(), FakeManifest()).run(Request("pull_request", "", "perf/wave-a-engine-cpu-rss"))
    assert plan.products == ("ryo",)
    assert plan.perf_products == ("ryo",)
    assert plan.skips == ()
    assert diff.seen_bases == ["perf/wave-a-engine-cpu-rss"]
