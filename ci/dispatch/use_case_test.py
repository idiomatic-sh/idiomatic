"""What the `dispatch` job's use case promises, over fakes of every port."""

from __future__ import annotations

from typing import TYPE_CHECKING

import pytest

from ci.dispatch.tags.interface import Tags
from ci.dispatch.use_case import WATCH_INTERVAL_SECONDS, Refused, Request, UseCase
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
    """Record which release was requested and watched."""

    def __init__(self, run_id: str | None = None) -> None:
        self.run_id = run_id
        self.calls: list[tuple] = []

    def dispatch(self, workflow: str, ref: str, inputs: Mapping[str, str]) -> str:
        self.calls.append(("dispatch", workflow, ref, dict(inputs)))
        if not self.run_id:
            raise RuntimeError(f"missing workflow run ID for {ref}")
        return self.run_id

    def watch(self, run_id: str, interval: int) -> None:
        self.calls.append(("watch", run_id, interval))


def test_dispatches_and_awaits_one_product() -> None:
    tags = FakeTags({("ryo", "abc123"): "idiomatic-sh-ryo-v0.2.0", ("tastemaker", "abc123"): "idiomatic-sh-tastemaker-v0.2.0"})
    workflows = FakeWorkflows("101")
    assert UseCase(tags, workflows).run(Request("ryo", "abc123")) == 0
    assert workflows.calls == [
        ("dispatch", "release.yml", "idiomatic-sh-ryo-v0.2.0", {"product": "ryo"}),
        ("watch", "101", WATCH_INTERVAL_SECONDS),
    ]


def test_missing_tag_refuses_before_any_dispatch() -> None:
    tags = FakeTags({("ryo", "abc123"): "idiomatic-sh-ryo-v0.2.0"})
    workflows = FakeWorkflows()
    with pytest.raises(Refused, match="no release tag for tastemaker at abc123"):
        UseCase(tags, workflows).run(Request("tastemaker", "abc123"))
    assert workflows.calls == []


def test_unknown_product_or_empty_commit_is_refused() -> None:
    job = UseCase(FakeTags({}), FakeWorkflows())
    with pytest.raises(Refused, match="commit SHA is required"):
        job.run(Request("ryo", ""))
    with pytest.raises(Refused, match="unknown product"):
        job.run(Request("nope", "abc123"))
