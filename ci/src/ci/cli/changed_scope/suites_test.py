"""The `groups` job's intent: its command run end to end, every port faked through
`composition.compose_suites`."""

from __future__ import annotations

import argparse
import json

from ci.cli.changed_scope import command, composition
from ci.core.changed_scope.application.suites.service_test import ALL_GROUPS
from ci.core.changed_scope.outbound.manifest.fixtures.fake import FakeManifest
from ci.core.changed_scope.outbound.suites.fixtures.fake import FakeManifest as FakeGroups


def test_suite_rows_prints_full_matrix(capsys, monkeypatch, tmp_path) -> None:
    every = ALL_GROUPS
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    composed = composition.compose_suites(
        composition.SuitesParts(
            manifest=FakeManifest(),
            groups=FakeGroups(
                {"ryo": every, "tastemaker": every, "asymptote": every},
                api_packages={"ryo": "idiomatic-sh-ryo-sdk"},
            ),
        )
    )
    assert run(["--product", "ryo"], composed) == 0
    matrices = json.loads(capsys.readouterr().out)
    outputs = dict(line.split("=", 1) for line in output.read_text().splitlines())
    assert {name: json.loads(value) for name, value in outputs.items()} == matrices
    assert {row["product"] for row in matrices["cross_os"]} == {"ryo"}
    assert [row["package"] for row in matrices["cross_os"] if row["groups"] == "cross-os,api"] == [
        "idiomatic-sh-ryo-sdk"
    ]
    rows = matrices["rows"]
    assert {row["product"] for row in rows} == {"root", "ryo"}
    assert [row["group"] for row in rows if row["root"] == "."] == ["tool-audit"]
    assert any(row["label"] == "ryo-benchmarks" for row in rows)
    assert any(row["label"] == "ryo-cpu-instructions" for row in rows)
    assert {row["selector"] for row in rows} >= {"--groups=model-check", "--groups=fuzz"}
    assert any(row["group"] == "mutations" and row["tool"] == "mutations/core" for row in rows)
    assert not any(row["group"] == "api" for row in rows)


def test_invalid_product_writes_no_matrix(tmp_path, capsys, monkeypatch) -> None:
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    composed = composition.compose_suites(composition.SuitesParts(manifest=FakeManifest(), groups=FakeGroups({})))
    assert run(["--product", "unknown"], composed) == 2
    assert "not a product" in capsys.readouterr().err
    assert not output.exists()


def test_empty_scheduled_input_selects_all_products(monkeypatch, capsys) -> None:
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    groups = FakeGroups({"ryo": ALL_GROUPS, "tastemaker": {"fuzz"}, "asymptote": {"model-check"}})
    job = composition.compose_suites(composition.SuitesParts(manifest=FakeManifest(), groups=groups))
    assert run(["--product="], job) == 0
    assert json.loads(capsys.readouterr().out) == {
        "rows": list(composition.matrix().suites(job.suite_rows("all"))),
        "cross_os": job.cross_os_rows("all"),
    }


def run(argv, job):
    parser = argparse.ArgumentParser()
    command.configure_suites(parser)
    return command.run_suites(parser.parse_args(argv), job)
