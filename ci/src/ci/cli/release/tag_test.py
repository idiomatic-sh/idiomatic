"""The `tag` job's intent: its command run end to end, every port faked through
`composition.compose_tag`."""

from __future__ import annotations

import argparse

import pytest

from ci.cli.release import command, composition
from ci.core.release.application.tag.service_test import (
    FakeManifest,
    FakeRegistry,
    FakeTags,
    FakeVerification,
    Journal,
    PublishedCrate,
    created,
    versions,
)


def job(journal: Journal, published: dict[tuple[str, str], tuple[PublishedCrate, ...]] | None = None, **head: str):
    parts = composition.TagParts(
        manifest=FakeManifest(journal, versions(**head)),
        verification=FakeVerification(),
        tags=FakeTags(journal),
        registry=FakeRegistry(journal, published),
    )
    return lambda: composition.compose_tag(parts)


def test_only_the_requested_tag_is_printed_and_created(capsys):
    journal = Journal()
    assert run(["--push", "--product=ryo"], job(journal, ryo="0.2.0", tastemaker="0.2.0")) == 0
    assert capsys.readouterr().out == "idiomatic-sh-ryo-v0.2.0\n"
    assert created(journal) == [("create", "idiomatic-sh-ryo-v0.2.0", "HEAD")]


def test_dry_run_prints_the_tag_without_creating_it(capsys):
    journal = Journal()
    assert run(["--dry-run", "--product=asymptote"], job(journal, asymptote="0.1.2")) == 0
    assert capsys.readouterr().out == "idiomatic-sh-asymptote-v0.1.2\n"
    assert not created(journal)


def test_crates_io_version_collision_refuses_tag_with_status_2(capsys):
    journal = Journal()
    published = {("ryo", "0.5.0"): (PublishedCrate("idiomatic-sh-ryo-plan", "0.5.0"),)}
    assert run(["--push", "--product=ryo"], job(journal, published=published, ryo="0.5.0")) == 2
    assert "idiomatic-sh-ryo-plan 0.5.0" in capsys.readouterr().err
    assert not created(journal)


def test_a_product_without_a_version_is_refused_with_status_2(capsys):
    journal = Journal()
    manifest = FakeManifest(journal, {"HEAD": {"ryo": "0.2.0"}})
    parts = composition.TagParts(
        manifest=manifest,
        verification=FakeVerification(),
        tags=FakeTags(journal),
        registry=FakeRegistry(journal),
    )
    assert run(["--push", "--product=tastemaker"], lambda: composition.compose_tag(parts)) == 2
    assert "tag: no workspace version for tastemaker at HEAD" in capsys.readouterr().err
    assert not created(journal)


@pytest.mark.parametrize("args", [["--push"], ["--product=ryo"], ["--product=ryo", "--push", "--dry-run"]])
def test_product_and_exactly_one_mode_are_required(args):
    with pytest.raises(SystemExit) as error:
        run(args, job(Journal()))
    assert error.value.code == 2


def run(argv, job):
    parser = argparse.ArgumentParser()
    command.configure_tag(parser)
    return command.run_tag(parser.parse_args(argv), job)
