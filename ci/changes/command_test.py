"""The `changes` job's intent: its command run end to end, every port faked through
`composition.compose`."""

from __future__ import annotations

from ci.changes import command, composition
from ci.changes.use_case_test import FakeBuilds, FakeDiff, FakePending
from ci.groups.use_case_test import DECLARED, FakeManifest


def job(*paths: str, unreleased: frozenset[str] = frozenset()) -> composition.UseCase:
    return composition.compose(
        composition.Parts(diff=FakeDiff(paths), builds=FakeBuilds(), pending=FakePending(unreleased), manifest=FakeManifest(DECLARED))
    )


def test_a_pull_request_s_products_rows_and_skips_are_printed(capsys, monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    assert command.run(["--event=pull_request", "--base=x", "--head=y"], job("README.md")) == 0
    printed, said = capsys.readouterr()
    assert not said
    assert printed.splitlines() == [
        "products=[]", "rows={}", 'skips=["check-ryo","check-tastemaker","check-asymptote"]', "tastemaker-waits-for-ryo=false"
    ]


def test_on_github_actions_the_plan_is_the_step_output(tmp_path, monkeypatch):
    import json
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    assert command.run(["--event=workflow_dispatch", "--product=tastemaker"], job(unreleased=frozenset({"ryo"}))) == 0
    values = {key: json.loads(value) for key, value in (line.split("=", 1) for line in output.read_text().splitlines())}
    assert values["products"] == ["tastemaker"]
    assert values["skips"] == ["check-ryo", "check-asymptote"]
    assert values["tastemaker-waits-for-ryo"]
    assert {r["check"]["label"] for r in values["rows"]["tastemaker"]} == {
        "release-clippy", "api", "check-tests", "release-msrv", "release-dylint", "release-hack", "tests", "memory",
    }


def test_invalid_event_range_writes_nothing(tmp_path, monkeypatch):
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    assert command.run(["--event=push"], job()) == 2
    assert not output.exists()
