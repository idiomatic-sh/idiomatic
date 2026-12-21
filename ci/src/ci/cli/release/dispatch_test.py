"""The `dispatch` job's intent: its command run end to end, every port faked through
`composition.compose_dispatch`."""

from __future__ import annotations

import argparse

from ci.cli.release import command, composition
from ci.core.release.application.dispatch.service_test import FakeTags, FakeWorkflows


def test_dispatches_the_selected_product_end_to_end() -> None:
    tags = FakeTags({("ryo", "deadbeef"): "idiomatic-sh-ryo-v0.2.0"})
    workflows = FakeWorkflows("999")
    job = composition.compose_dispatch(composition.DispatchParts(tags=tags, workflows=workflows))
    assert run(["--product", "ryo", "--commit", "deadbeef"], job) == 0
    assert workflows.calls[-1] == ("watch", "999")


def test_refused_request_exits_2(capsys) -> None:
    job = composition.compose_dispatch(composition.DispatchParts(tags=FakeTags({}), workflows=FakeWorkflows()))
    assert run(["--product", "ryo", "--commit", "deadbeef"], job) == 2
    assert "no release tag for ryo at deadbeef" in capsys.readouterr().err


def test_missing_started_run_exits_1_with_error_annotation(capsys) -> None:
    tags = FakeTags({("ryo", "deadbeef"): "idiomatic-sh-ryo-v0.2.0"})
    workflows = FakeWorkflows()
    job = composition.compose_dispatch(composition.DispatchParts(tags=tags, workflows=workflows))
    assert run(["--product", "ryo", "--commit", "deadbeef"], job) == 1
    assert "::error::missing workflow run ID for idiomatic-sh-ryo-v0.2.0" in capsys.readouterr().err


def run(argv, job):
    parser = argparse.ArgumentParser()
    command.configure_dispatch(parser)
    return command.run_dispatch(parser.parse_args(argv), job)
