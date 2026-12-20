"""The `changes` job's intent: its command run end to end, every port faked through
`composition.compose`."""

from __future__ import annotations

from ci.changes import command, composition
from ci.changes.use_case_test import FakeBuilds, FakeDiff, FakeGroups, FakeManifest


def job(*paths: str) -> composition.UseCase:
    return composition.compose(composition.Parts(
        diff=FakeDiff(paths), builds=FakeBuilds(), manifest=FakeManifest(), groups=FakeGroups({"ryo": set(), "tastemaker": set()}),
    ))


def test_a_pull_request_s_products_and_skips_are_printed(capsys, monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    assert command.run(["--event=pull_request", "--product="], job("README.md")) == 0
    printed, said = capsys.readouterr()
    assert said == ""
    assert printed.splitlines() == [
        "products=[]",
        "lint_products=[]",
        "workspaces=[]",
        "release_tests=[]",
        "crates=[]",
        "coverage_crates=[]",
        "perf_products=[]",
        'skips=["check-lint","check-dylint","check-cross-os","check-coverage","check-gates","check-tests","check-msrv","crate","check-perf"]',
    ]


def test_product_prose_reaches_only_the_lint_matrix(capsys, monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    assert command.run(["--event=pull_request"], job("projects/ryo/docs/guide.md")) == 0
    assert capsys.readouterr().out.splitlines()[:7] == [
        "products=[]", 'lint_products=["ryo"]', "workspaces=[]", "release_tests=[]", "crates=[]", "coverage_crates=[]", "perf_products=[]",
    ]


def test_a_ryo_only_pull_request_selects_only_affected_ryo_crates(capsys, monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    assert command.run(["--event=pull_request", "--product="], job("projects/ryo/crates/engine/src/lib.rs")) == 0
    printed, said = capsys.readouterr()
    assert said == ""
    assert printed.splitlines() == [
        'products=["ryo"]',
        'lint_products=["ryo"]',
        'workspaces=[{"product":"ryo","msrv":"1.97","packages":"idiomatic-sh-ryo-engine,idiomatic-sh-ryo"}]',
        'release_tests=[{"product":"ryo","suite":"linux-check"},{"product":"ryo","suite":"smoke"}]',
        'crates=[{"product":"ryo","groups":"crate/engine","package":"idiomatic-sh-ryo-engine","macos_groups":"cross-os","first":true,"macos_writer":true},'
        '{"product":"ryo","groups":"crate/cli","package":"idiomatic-sh-ryo","macos_groups":"cross-os","first":false,"macos_writer":false}]',
        'coverage_crates=[{"product":"ryo","package":"idiomatic-sh-ryo-engine","coverage_group":"coverage/engine","first":true},'
        '{"product":"ryo","package":"idiomatic-sh-ryo","coverage_group":"coverage/cli","first":false}]',
        'perf_products=["ryo"]',
        'skips=[]',
    ]


def test_on_github_actions_they_are_the_step_s_outputs(tmp_path, monkeypatch) -> None:
    output = tmp_path / "output"
    output.write_text("before=1\n")
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    assert command.run(["--event=workflow_dispatch", "--product=tastemaker"], job()) == 0
    assert output.read_text().splitlines() == [
        "before=1",
        'products=["tastemaker"]',
        'lint_products=["tastemaker"]',
        'workspaces=[{"product":"tastemaker","msrv":"1.97","packages":""}]',
        'release_tests=[{"product":"tastemaker","suite":"linux-check"},{"product":"tastemaker","suite":"smoke"}]',
        'crates=[{"product":"tastemaker","groups":"crate/core","package":"idiomatic-sh-tastemaker-core","macos_groups":"cross-os","first":true,"macos_writer":true},'
        '{"product":"tastemaker","groups":"crate/cli","package":"idiomatic-sh-tastemaker","macos_groups":"cross-os","first":false,"macos_writer":false}]',
        'coverage_crates=[{"product":"tastemaker","package":"idiomatic-sh-tastemaker-core","coverage_group":"coverage/core","first":true},'
        '{"product":"tastemaker","package":"idiomatic-sh-tastemaker","coverage_group":"coverage/cli","first":false}]',
        "perf_products=[]",
        'skips=["check-perf"]',
    ]


def test_a_refused_request_exits_2_and_writes_no_output(tmp_path, capsys, monkeypatch) -> None:
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    assert command.run(["--event=pull_request"], job("unknown/guide.md")) == 2
    assert capsys.readouterr() == (
        "",
        "changes: unknown/guide.md is neither shared nor the root's alone: name it in SHARED or ROOT_ONLY of ci/changes/use_case.py\n",
    )
    assert not output.exists()


def test_base_flag_and_github_base_ref_fallback(monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_BASE_REF", raising=False)
    assert command.parse(["--event=pull_request", "--product="]).base == ""
    assert command.parse(["--event=pull_request", "--product=", "--base=perf/wave-a-engine-cpu-rss"]).base == "perf/wave-a-engine-cpu-rss"
    monkeypatch.setenv("GITHUB_BASE_REF", "perf/wave-a-engine-cpu-rss")
    assert command.parse(["--event=pull_request", "--product="]).base == "perf/wave-a-engine-cpu-rss"
    assert command.parse(["--event=pull_request", "--product=", "--base="]).base == "perf/wave-a-engine-cpu-rss"
    assert command.parse(["--event=pull_request", "--product=", "--base=perf/wave-b"]).base == "perf/wave-b"
