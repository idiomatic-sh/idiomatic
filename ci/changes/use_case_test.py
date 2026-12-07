"""What the `changes` job's use case promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.changes.builds.interface import Builds
from ci.changes.diff.interface import Diff
from ci.changes.pending.interface import Pending
from ci.changes.use_case import CHECK_ROWS, Refused, Request, UseCase
from ci.groups.use_case_test import DECLARED, FakeManifest


class FakeDiff(Diff):
    """The paths the pull request changes."""

    def __init__(self, paths: tuple[str, ...]) -> None:
        self.changed = paths

    def paths(self, base: str, head: str, *, merge_base: bool) -> tuple[str, ...]:
        return self.changed


class FakeBuilds(Builds):
    """Tastemaker builds against ryo's tree, as its patch table says; no other product builds against another's."""

    def built_on(self, product: str) -> frozenset[str]:
        return frozenset({"ryo"}) if product == "tastemaker" else frozenset()


class FakePending(Pending):
    """The products whose version has no tag yet, and how often it was asked (it asks GitHub)."""

    def __init__(self, unreleased: frozenset[str]) -> None:
        self.answer = unreleased
        self.asked = 0

    def unreleased(self, products: frozenset[str]) -> frozenset[str]:
        self.asked += 1
        return self.answer


def job(*paths: str, unreleased: frozenset[str] = frozenset()) -> UseCase:
    return UseCase(FakeDiff(paths), FakeBuilds(), FakePending(unreleased), FakeManifest(DECLARED))


@pytest.mark.parametrize("event", ["push", "pull_request"])
@pytest.mark.parametrize(("paths", "expected"), [
    (("projects/asymptote/crates/core/src/lib.rs", "projects/asymptote/crates/core/src/lib.rs"), ("asymptote",)),
    (("projects/tastemaker/cli/tests/acceptance.rs", "tools/install.py"), ("tastemaker",)),
    (("projects/ryo/Cargo.lock", "projects/ryo/languages/python/Cargo.toml"), ("ryo",)),
    (("projects/ryo/Cargo.lock", "projects/asymptote/crates/core/src/lib.rs", "projects/tastemaker/cli/tests/acceptance.rs"), ("ryo", "tastemaker", "asymptote")),
    ((".agents/skills/asymptote/SKILL.md", "ci/x", "tools/x", "projects/ryo-extra/x"), ()),
    (("projects/asymptote/README.md", "projects/ryo/crates/core/README.md", "projects/tastemaker/docs/guide.md"), ()),
    (("projects/asymptote/crates/core/README.md", "projects/ryo/cli/asymptote.toml"), ("ryo",)),
    (("projects/ryo/cli/benches/run.rs", "projects/tastemaker/cli/build.rs", "projects/asymptote/distribution/npm/package.json"), ("ryo", "tastemaker", "asymptote")),
    ((), ()),
])
def test_directory_ownership(event, paths, expected) -> None:
    plan = job(*paths).run(Request(event, "", "base", "head"))
    assert plan.products == expected
    assert plan.rows == tuple({"product": p, "check": row} for p in expected for row in CHECK_ROWS
                              if row["label"] != "memory" or "memory" in DECLARED[p])
    assert plan.skips == tuple(f"check-{p}" for p in ("ryo", "tastemaker", "asymptote") if p not in expected)


def test_only_a_selected_dependents_resolution_row_can_wait() -> None:
    pending = FakePending(frozenset({"ryo"}))
    planner = UseCase(FakeDiff(("projects/tastemaker/cli/src/main.rs",)), FakeBuilds(), pending, FakeManifest(DECLARED))
    assert planner.run(Request("workflow_dispatch", "asymptote")).products == ("asymptote",)
    assert pending.asked == 0
    plan = planner.run(Request("push", "", "base", "head"))
    assert plan.rows == tuple({"product": "tastemaker", "check": r} for r in CHECK_ROWS if r["label"] != "release-resolution")
    assert pending.asked == 1


@pytest.mark.parametrize("request_args", [("push", "", "", "head"), ("pull_request", "", "base", ""),
                                         ("workflow_dispatch", "missing", "", ""), ("schedule", "", "", "")])
def test_incomplete_or_unknown_events_fail(request_args) -> None:
    with pytest.raises(Refused):
        job().run(Request(*request_args))
