"""The `dispatch` job's intent: its command run end to end, every port faked through
`composition.compose`."""

from __future__ import annotations

from ci.dispatch import command, composition
from ci.dispatch.use_case_test import FakeTags, FakeWorkflows


def test_dispatches_json_and_csv_products_end_to_end() -> None:
    tags = FakeTags({("ryo", "deadbeef"): "idiomatic-sh-ryo-v0.2.0"})
    workflows = FakeWorkflows({"idiomatic-sh-ryo-v0.2.0": ["999"]})
    job = composition.compose(composition.Parts(tags=tags, workflows=workflows, sleep=lambda _: None))
    assert command.run(["--products", '["ryo"]', "--commit", "deadbeef"], job) == 0
    assert workflows.calls[-1] == ("watch", "999", 60)


def test_refused_request_exits_2(capsys) -> None:
    job = composition.compose(composition.Parts(tags=FakeTags({}), workflows=FakeWorkflows({}), sleep=lambda _: None))
    assert command.run(["--products", '["ryo"]', "--commit", "deadbeef"], job) == 2
    assert "no release tag for ryo at deadbeef" in capsys.readouterr().err


def test_missing_started_run_exits_1_with_error_annotation(capsys) -> None:
    tags = FakeTags({("ryo", "deadbeef"): "idiomatic-sh-ryo-v0.2.0"})
    workflows = FakeWorkflows({"idiomatic-sh-ryo-v0.2.0": []})
    job = composition.compose(composition.Parts(tags=tags, workflows=workflows, sleep=lambda _: None))
    assert command.run(["--products", "ryo", "--commit", "deadbeef"], job) == 1
    assert "::error::no release run for idiomatic-sh-ryo-v0.2.0 started within 5 minutes" in capsys.readouterr().err
