"""The `groups` job's intent: its command run end to end, every port faked through
`composition.compose`."""

from __future__ import annotations

import json

from ci.groups import command, composition
from ci.groups.use_case_test import ALL_GROUPS, FakeManifest


def test_nightly_rows_prints_full_matrix(capsys, monkeypatch, tmp_path) -> None:
    every = ALL_GROUPS
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    composed = composition.compose(composition.Parts(manifest=FakeManifest({"ryo": every, "tastemaker": every, "asymptote": every})))
    assert command.run(["--nightly-rows", "--product", "ryo"], composed) == 0
    rows = json.loads(capsys.readouterr().out)
    assert json.loads(output.read_text().removeprefix("rows=")) == rows
    assert {row["product"] for row in rows} == {"root", "ryo"}
    assert [row["group"] for row in rows if row["root"] == "."] == ["tool-audit"]
    assert any(row["label"] == "ryo-bench" for row in rows)
    assert any(row["label"] == "ryo-cpu-instructions" for row in rows)
    assert any(row["group"] == "nightly-mutants" and row["tool"] == "mutants/core" for row in rows)
    assert not any(row["group"] == "api" for row in rows)


def test_invalid_product_writes_no_matrix(tmp_path, capsys, monkeypatch) -> None:
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    composed = composition.compose(composition.Parts(manifest=FakeManifest({})))
    assert command.run(["--nightly-rows", "--product", "unknown"], composed) == 2
    assert "not a product" in capsys.readouterr().err
    assert not output.exists()
