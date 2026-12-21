"""What the `dispatch` job's service promises, over fakes of every port."""

from __future__ import annotations

import pytest

from ci.core.release.application.dispatch.service import Service
from ci.core.release.domain.dispatch.errors import Refused
from ci.core.release.domain.dispatch.types import Request
from ci.core.release.outbound.references.fixtures.fake import FakeTags
from ci.core.release.outbound.workflows.fixtures.fake import FakeWorkflows


def test_dispatches_and_awaits_one_product() -> None:
    tags = FakeTags(
        {("ryo", "abc123"): "idiomatic-sh-ryo-v0.2.0", ("tastemaker", "abc123"): "idiomatic-sh-tastemaker-v0.2.0"}
    )
    workflows = FakeWorkflows("101")
    assert Service(tags, workflows).execute(Request("ryo", "abc123")) == 0
    assert workflows.calls == [
        ("dispatch", "idiomatic-sh-ryo-v0.2.0", {"product": "ryo"}),
        ("watch", "101"),
    ]


def test_missing_tag_refuses_before_any_dispatch() -> None:
    tags = FakeTags({("ryo", "abc123"): "idiomatic-sh-ryo-v0.2.0"})
    workflows = FakeWorkflows()
    with pytest.raises(Refused, match="no release tag for tastemaker at abc123"):
        Service(tags, workflows).execute(Request("tastemaker", "abc123"))
    assert workflows.calls == []


def test_unknown_product_or_empty_commit_is_refused() -> None:
    job = Service(FakeTags({}), FakeWorkflows())
    with pytest.raises(Refused, match="commit SHA is required"):
        job.execute(Request("ryo", ""))
    with pytest.raises(Refused, match="unknown product"):
        job.execute(Request("nope", "abc123"))
