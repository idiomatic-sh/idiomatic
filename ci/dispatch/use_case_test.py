"""What the `dispatch` job's use case promises, over fakes of every port."""

from __future__ import annotations

from typing import TYPE_CHECKING

import pytest

from ci.dispatch.tags.interface import Tags
from ci.dispatch.use_case import POLL_ATTEMPTS, POLL_INTERVAL_SECONDS, WATCH_INTERVAL_SECONDS, Refused, Request, UseCase
from ci.dispatch.workflows.interface import Workflows

if TYPE_CHECKING:
    from collections.abc import Mapping


class FakeTags(Tags):
    """Maps `(product, commit)` to a tag."""

    def __init__(self, mapping: dict[tuple[str, str], str]) -> None:
        self.mapping = mapping

    def tag_for_commit(self, product: str, commit: str) -> str | None:
        return self.mapping.get((product, commit))


class FakeWorkflows(Workflows):
    """Records every dispatch/find/watch call and returns scripted run IDs."""

    def __init__(self, runs: dict[str, list[str | None]]) -> None:
        self.runs = {k: list(v) for k, v in runs.items()}
        self.calls: list[tuple] = []

    def dispatch(self, workflow: str, ref: str, inputs: Mapping[str, str]) -> str:
        self.calls.append(("dispatch", workflow, ref, dict(inputs)))
        return "2026-12-10T12:00:00Z"

    def find_run(self, workflow: str, ref: str, since: str) -> str | None:
        self.calls.append(("find", workflow, ref, since))
        queue = self.runs.get(ref, [])
        return queue.pop(0) if queue else None

    def watch(self, run_id: str, interval: int) -> None:
        self.calls.append(("watch", run_id, interval))


def test_dispatches_and_awaits_each_product_in_order() -> None:
    tags = FakeTags({("ryo", "abc123"): "idiomatic-sh-ryo-v0.2.0", ("tastemaker", "abc123"): "idiomatic-sh-tastemaker-v0.2.0"})
    workflows = FakeWorkflows({"idiomatic-sh-ryo-v0.2.0": [None, "101"], "idiomatic-sh-tastemaker-v0.2.0": ["202"]})
    sleeps: list[float] = []
    job = UseCase(tags, workflows, sleep=sleeps.append)
    assert job.run(Request(("ryo", "tastemaker"), "abc123")) == 0
    assert sleeps == [POLL_INTERVAL_SECONDS]
    assert workflows.calls == [
        ("dispatch", "release.yml", "idiomatic-sh-ryo-v0.2.0", {"product": "ryo", "publish": "true"}),
        ("find", "release.yml", "idiomatic-sh-ryo-v0.2.0", "2026-12-10T12:00:00Z"),
        ("find", "release.yml", "idiomatic-sh-ryo-v0.2.0", "2026-12-10T12:00:00Z"),
        ("watch", "101", WATCH_INTERVAL_SECONDS),
        ("dispatch", "release.yml", "idiomatic-sh-tastemaker-v0.2.0", {"product": "tastemaker", "publish": "true"}),
        ("find", "release.yml", "idiomatic-sh-tastemaker-v0.2.0", "2026-12-10T12:00:00Z"),
        ("watch", "202", WATCH_INTERVAL_SECONDS),
    ]


def test_missing_tag_refuses_before_any_dispatch() -> None:
    tags = FakeTags({("ryo", "abc123"): "idiomatic-sh-ryo-v0.2.0"})
    workflows = FakeWorkflows({})
    with pytest.raises(Refused, match="no release tag for tastemaker at abc123"):
        UseCase(tags, workflows).run(Request(("ryo", "tastemaker"), "abc123"))
    assert workflows.calls == []


def test_times_out_after_poll_attempts() -> None:
    tags = FakeTags({("ryo", "abc123"): "idiomatic-sh-ryo-v0.2.0"})
    workflows = FakeWorkflows({"idiomatic-sh-ryo-v0.2.0": []})
    sleeps: list[float] = []
    with pytest.raises(RuntimeError, match="no release run for idiomatic-sh-ryo-v0.2.0 started within 5 minutes"):
        UseCase(tags, workflows, sleep=sleeps.append).run(Request(("ryo",), "abc123"))
    assert len(sleeps) == POLL_ATTEMPTS - 1
    assert sum(1 for call in workflows.calls if call[0] == "find") == POLL_ATTEMPTS


def test_unknown_product_or_empty_commit_is_refused() -> None:
    job = UseCase(FakeTags({}), FakeWorkflows({}))
    with pytest.raises(Refused, match="commit SHA is required"):
        job.run(Request(("ryo",), ""))
    with pytest.raises(Refused, match="unknown product"):
        job.run(Request(("nope",), "abc123"))
    assert job.run(Request((), "abc123")) == 0
