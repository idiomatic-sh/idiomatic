"""The `tag` job's intent: its command run end to end, every port faked through
`composition.compose`."""

from __future__ import annotations

import pytest

from ci.tag import command, composition
from ci.tag.use_case_test import (
    FakeManifest,
    FakeTags,
    FakeVerification,
    Journal,
    created,
    versions,
)


def job(journal: Journal, **head: str):
    parts = composition.Parts(manifest=FakeManifest(journal, versions(**head)), verification=FakeVerification(), tags=FakeTags(journal))
    return lambda: composition.compose(parts)


def test_only_the_requested_tag_is_printed_and_created(capsys):
    journal = Journal()
    assert command.run(["--push", "--product=ryo"], job(journal, ryo="0.2.0", tastemaker="0.2.0")) == 0
    assert capsys.readouterr().out == "idiomatic-sh-ryo-v0.2.0\n"
    assert created(journal) == [("create", "idiomatic-sh-ryo-v0.2.0", "HEAD")]


def test_dry_run_prints_the_tag_without_creating_it(capsys):
    journal = Journal()
    assert command.run(["--dry-run", "--product=asymptote"], job(journal, asymptote="0.1.2")) == 0
    assert capsys.readouterr().out == "idiomatic-sh-asymptote-v0.1.2\n"
    assert not created(journal)


def test_a_product_without_a_version_is_refused_with_status_2(capsys):
    journal = Journal()
    manifest = FakeManifest(journal, {"HEAD": {"ryo": "0.2.0"}})
    parts = composition.Parts(manifest=manifest, verification=FakeVerification(), tags=FakeTags(journal))
    assert command.run(["--push", "--product=tastemaker"], lambda: composition.compose(parts)) == 2
    assert "tag: projects/tastemaker/Cargo.toml declares no workspace version at HEAD" in capsys.readouterr().err
    assert not created(journal)


@pytest.mark.parametrize("args", [["--push"], ["--product=ryo"], ["--product=ryo", "--push", "--dry-run"]])
def test_product_and_exactly_one_mode_are_required(args):
    with pytest.raises(SystemExit) as error:
        command.run(args, job(Journal()))
    assert error.value.code == 2
