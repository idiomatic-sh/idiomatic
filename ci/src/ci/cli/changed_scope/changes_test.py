"""The `changes` job's intent: its command run end to end, every port faked through
`composition.compose_changes`."""

from __future__ import annotations

import argparse
import json

from ci.cli.changed_scope import command, composition
from ci.core.changed_scope.application.changes.service_test import (
    FakeBuilds,
    FakeDiff,
    FakeGroups,
    FakeManifest,
)


def job(*paths: str) -> composition.ChangesUseCase:
    return composition.compose_changes(
        composition.ChangesParts(
            diff=FakeDiff(paths),
            builds=FakeBuilds(),
            manifest=FakeManifest(),
            groups=FakeGroups({"ryo": set(), "tastemaker": {"smoke"}}),
        )
    )


def test_a_pull_request_s_products_and_skips_are_printed(capsys, monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    assert run(["--event=pull_request", "--product="], job("README.md")) == 0
    printed, said = capsys.readouterr()
    assert said == ""
    assert printed.splitlines() == [
        "products=[]",
        "lint_products=[]",
        "architecture_products=[]",
        "workspaces=[]",
        "msrv=[]",
        "release_tests=[]",
        "crates=[]",
        "cross_os=[]",
        "coverage=[]",
        "perf_products=[]",
        'skips=["check-lint","check-architecture","check-cross-os","check-coverage","check-gates","check-tests","check-msrv","crate","check-perf"]',
    ]


def test_product_prose_reaches_only_the_lint_matrix(capsys, monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    assert run(["--event=pull_request"], job("projects/ryo/docs/guide.md")) == 0
    assert capsys.readouterr().out.splitlines()[:10] == [
        "products=[]",
        'lint_products=["ryo"]',
        "architecture_products=[]",
        "workspaces=[]",
        "msrv=[]",
        "release_tests=[]",
        "crates=[]",
        "cross_os=[]",
        "coverage=[]",
        "perf_products=[]",
    ]


def test_a_ryo_only_pull_request_selects_only_affected_ryo_crates(capsys, monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    assert run(["--event=pull_request", "--product="], job("projects/ryo/crates/engine/src/lib.rs")) == 0
    printed, said = capsys.readouterr()
    assert said == ""
    rows = '[{"product":"ryo","label":"ryo","groups":"crate/engine,crate/sdk","package":"idiomatic-sh-ryo-engine,idiomatic-sh-ryo-sdk","first":true}]'
    assert printed.splitlines() == [
        'products=["ryo"]',
        'lint_products=["ryo"]',
        'architecture_products=["ryo"]',
        'workspaces=[{"product":"ryo","packages":"idiomatic-sh-ryo-engine,idiomatic-sh-ryo-sdk"}]',
        'msrv=[{"product":"ryo","msrv":"1.97"}]',
        'release_tests=[{"product":"ryo","suite":"documentation"}]',
        "crates=" + rows,
        "cross_os=" + rows,
        "coverage=" + rows,
        'perf_products=["ryo"]',
        "skips=[]",
    ]


def test_on_github_actions_they_are_the_step_s_outputs(tmp_path, monkeypatch) -> None:
    output = tmp_path / "output"
    output.write_text("before=1\n")
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    assert run(["--event=workflow_dispatch", "--product=tastemaker"], job()) == 0
    rows = '[{"product":"tastemaker","label":"tastemaker","groups":"crate/core,crate/cli","package":"idiomatic-sh-tastemaker-core,idiomatic-sh-tastemaker","first":true}]'
    assert output.read_text().splitlines() == [
        "before=1",
        'products=["tastemaker"]',
        'lint_products=["tastemaker"]',
        'architecture_products=["tastemaker"]',
        'workspaces=[{"product":"tastemaker","packages":""}]',
        'msrv=[{"product":"tastemaker","msrv":"1.97"}]',
        'release_tests=[{"product":"tastemaker","suite":"documentation"},{"product":"tastemaker","suite":"smoke"}]',
        "crates=" + rows,
        "cross_os=" + rows,
        "coverage=" + rows,
        "perf_products=[]",
        'skips=["check-perf"]',
    ]


def test_a_refused_request_exits_2_and_writes_no_output(tmp_path, capsys, monkeypatch) -> None:
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    assert run(["--event=pull_request"], job("unknown/guide.md")) == 2
    assert capsys.readouterr() == (
        "",
        "changes: unknown/guide.md has no verification scope: classify it in ci/src/ci/core/changed_scope/domain/changes/service.py\n",
    )
    assert not output.exists()


def test_base_flag_and_github_base_ref_fallback(monkeypatch) -> None:
    monkeypatch.delenv("GITHUB_BASE_REF", raising=False)
    assert parse(["--event=pull_request", "--product="]).base == ""
    assert (
        parse(["--event=pull_request", "--product=", "--base=perf/wave-a-engine-cpu-rss"]).base
        == "perf/wave-a-engine-cpu-rss"
    )
    monkeypatch.setenv("GITHUB_BASE_REF", "perf/wave-a-engine-cpu-rss")
    assert parse(["--event=pull_request", "--product="]).base == "perf/wave-a-engine-cpu-rss"
    assert parse(["--event=pull_request", "--product=", "--base="]).base == "perf/wave-a-engine-cpu-rss"
    assert parse(["--event=pull_request", "--product=", "--base=perf/wave-b"]).base == "perf/wave-b"


def run(argv, job):
    parser = argparse.ArgumentParser()
    command.configure_changes(parser)
    return command.run_changes(parser.parse_args(argv), job)


def parse(argv):
    parser = argparse.ArgumentParser()
    command.configure_changes(parser)
    return command.parse_changes(parser.parse_args(argv))


def test_workflows_add_canaries_without_claiming_release_or_coverage(capsys, monkeypatch):
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    for path in (".github/workflows/check.yml", ".github/scripts/sccache-gha.js", ".github/actionlint.yaml"):
        assert run(["--event=pull_request"], job(path)) == 0
        outputs = dict(line.split("=", 1) for line in capsys.readouterr().out.splitlines())
        assert outputs["products"] == outputs["coverage"] == outputs["workspaces"] == "[]"
        assert outputs["cross_os"] == outputs["crates"]
        assert outputs["architecture_products"] == outputs["lint_products"] == '["ryo","tastemaker","asymptote"]'
        assert [row["groups"] for row in json.loads(outputs["crates"])] == ["crate/table", "crate/core", "crate/core"]
        assert json.loads(outputs["skips"]) == [
            "check-coverage",
            "check-gates",
            "check-tests",
            "check-msrv",
            "check-perf",
        ]
    for root_only_workflow in (".github/workflows/nightly.yml", ".github/workflows/release.yml"):
        assert run(["--event=pull_request"], job(root_only_workflow)) == 0
        outputs = dict(line.split("=", 1) for line in capsys.readouterr().out.splitlines())
        assert outputs["products"] == outputs["crates"] == outputs["cross_os"] == outputs["coverage"] == "[]"
        assert outputs["architecture_products"] == outputs["lint_products"] == "[]"
        assert json.loads(outputs["skips"]) == [
            "check-lint",
            "check-architecture",
            "check-cross-os",
            "check-coverage",
            "check-gates",
            "check-tests",
            "check-msrv",
            "crate",
            "check-perf",
        ]


def test_shared_replays_stay_on_linux_when_capabilities_also_change(capsys, monkeypatch):
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    paths = (
        "tastemaker/specs/ci/0.3.12/spec.toml",
        "ci/src/ci/core/coverage/__init__.py",
        "ci/src/ci/core/lint_code/domain/requests/service.py",
        "ci/src/ci/cli/performance/command.py",
    )
    assert run(["--event=pull_request"], job(*paths)) == 0
    outputs = {
        name: json.loads(value) for name, value in (line.split("=", 1) for line in capsys.readouterr().out.splitlines())
    }
    assert outputs["products"] == outputs["workspaces"] == outputs["release_tests"] == []
    assert [row["product"] for row in outputs["msrv"]] == ["ryo", "tastemaker", "asymptote"]
    assert outputs["perf_products"] == ["ryo"]
    assert outputs["coverage"] == outputs["cross_os"]
    assert [row["groups"] for row in outputs["cross_os"]] == ["crate/table", "crate/core", "crate/core"]
    assert [row["groups"] for row in outputs["crates"]] == ["crate/table", "crate/core,crate/cli", "crate/core"]
    assert [row["package"] for row in outputs["crates"]] == [
        "idiomatic-sh-ryo-table",
        "idiomatic-sh-tastemaker-core,idiomatic-sh-tastemaker",
        "idiomatic-sh-asymptote-core",
    ]
    assert outputs["skips"] == ["check-gates", "check-tests"]
