"""The `changes` job's intent: its command run end to end, every port faked through
`composition.compose`."""

from __future__ import annotations

from ci.changes import command, composition
from ci.changes.use_case_test import DECLARED, FakeBuilds, FakeDiff, FakePending
from ci.groups.use_case_test import FakeManifest


def job(*paths: str, unreleased: frozenset[str] = frozenset()) -> composition.UseCase:
    return composition.compose(
        composition.Parts(diff=FakeDiff(paths), builds=FakeBuilds(), pending=FakePending(unreleased), manifest=FakeManifest(DECLARED))
    )


def test_a_pull_request_s_products_rows_and_skips_are_printed(capsys, monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    assert command.run(["--event=pull_request", "--base=x", "--head=y"], job("README.md")) == 0
    printed, said = capsys.readouterr()
    assert not said
    lines = printed.splitlines()
    assert lines[-1].startswith('root-workspaces="crates/ryo -> ../../target')
    assert lines[:-1] == [
        "products=[]", "rows=[]", "pipelines=[]", 'skips=["products","push-products"]',
        'repository-groups="repository,repository-check"', 'message-group="pull-request"',
    ]


def test_on_github_actions_the_plan_is_the_step_output(tmp_path, monkeypatch):
    import json
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    assert command.run(["--event=workflow_dispatch", "--product=tastemaker"], job(unreleased=frozenset({"ryo"}))) == 0
    values = dict(line.split("=", 1) for line in output.read_text().splitlines())
    assert json.loads(values["products"]) == ["tastemaker"]
    assert json.loads(values["skips"]) == ["push-products"]
    assert not json.loads(values["pipelines"])[0]["project"]["publish"]
    assert {r["label"] for r in json.loads(values["rows"])} == {
        "release-clippy", "api", "check-tests", "release-msrv", "release-dylint", "release-hack", "tests", "memory", "quality",
    }



def test_invalid_event_range_writes_nothing(tmp_path, monkeypatch):
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    assert command.run(["--event=push"], job()) == 2
    assert not output.exists()
