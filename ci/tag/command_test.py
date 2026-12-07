"""The `tag` job's intent: its command run end to end, every port faked through
`composition.compose`."""

from __future__ import annotations

import pytest

from ci.tag import command, composition
from ci.tag.use_case_test import FakeManifest, FakeTags, Journal, created, versions


def job(journal: Journal, **head: str):
    return lambda: composition.compose(composition.Parts(manifest=FakeManifest(journal, versions(**head)), tags=FakeTags(journal)))


def test_tag_uses_the_verified_sha_and_selected_product(monkeypatch, capsys) -> None:
    journal = Journal()
    monkeypatch.setenv("GITHUB_SHA", "verified-sha")
    monkeypatch.delenv("GITHUB_OUTPUT", raising=False)
    manifest = FakeManifest(journal, {"verified-sha": {"asymptote": "0.2.0", "ryo": "1.0.0"}, "HEAD": {"asymptote": "0.9.0"}})
    parts = composition.Parts(manifest=manifest, tags=FakeTags(journal))
    assert command.run(["--push", "--product", "asymptote"], lambda: composition.compose(parts)) == 0
    assert capsys.readouterr().out == "idiomatic-sh-asymptote-v0.2.0\n"
    assert created(journal) == [("create", "idiomatic-sh-asymptote-v0.2.0", "verified-sha")]


def test_the_dispatch_receives_the_exact_tag_or_an_empty_output(tmp_path, monkeypatch) -> None:
    journal = Journal()
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    monkeypatch.delenv("GITHUB_SHA", raising=False)
    for product in ["ryo", "asymptote"]:
        assert command.run(["--dry-run", "--product", product], job(journal, asymptote="0.2.0")) == 0
    assert output.read_text() == "tag=\ntag=idiomatic-sh-asymptote-v0.2.0\n"
    assert created(journal) == []


def test_push_requires_an_explicit_product() -> None:
    with pytest.raises(SystemExit) as exit:
        command.run(["--push"], job(Journal()))
    assert exit.value.code == 2


def test_missing_version_returns_failure_without_tag_or_dispatch_output(tmp_path, monkeypatch, capsys) -> None:
    journal = Journal()
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    monkeypatch.setenv("GITHUB_SHA", "verified")
    parts = composition.Parts(manifest=FakeManifest(journal, {"verified": {"ryo": "0.2.0"}}), tags=FakeTags(journal))
    assert command.run(["--push", "--product", "tastemaker"], lambda: composition.compose(parts)) == 2
    assert "projects/tastemaker/Cargo.toml declares no workspace version at verified" in capsys.readouterr().err
    assert not output.exists()
    assert created(journal) == []


def test_the_product_alone_does_not_authorize_tagging() -> None:
    with pytest.raises(SystemExit) as exit:
        command.run(["--product", "ryo"], job(Journal()))
    assert exit.value.code == 2
