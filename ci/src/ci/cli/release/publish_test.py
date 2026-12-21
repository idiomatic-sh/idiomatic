"""The `release` job's intent: its command run end to end, every port faked through
`composition.compose_publish`."""

from __future__ import annotations

import argparse

from ci.cli.release import command, composition
from ci.core.release.application.publish.service_test import (
    FakeManifest,
    FakeVerification,
    Journal,
    registries,
)


def job(journal: Journal, shipped=("alpha", "beta")):
    parts = composition.PublishParts(
        manifest=FakeManifest(shipped), verification=FakeVerification(), registries=registries(journal)
    )
    return lambda _dist: composition.compose_publish(parts)


def test_release_runs_end_to_end() -> None:
    """A dry run builds, smokes and dry-publishes every registry of every shipped product, and
    uploads nothing."""
    journal = Journal()
    assert run(["--dist", "dist", "--dry-run"], job(journal)) == 0
    steps = {(call[0], call[1], call[2]) for call in journal.calls}
    assert steps == {
        (step, registry, name)
        for step in ("build", "smoke", "publish")
        for registry in ("source", "launcher", "wheels", "archives")
        for name in ("alpha", "beta")
        if (step, registry) not in (("smoke", "source"), ("smoke", "archives"), ("publish", "archives"))
    }
    assert all(call[4] for call in journal.calls if call[0] == "publish"), "a dry run never uploads"


def test_release_publishes_only_when_asked_and_only_the_named_products(monkeypatch) -> None:
    monkeypatch.setenv("GITHUB_REF", "refs/tags/idiomatic-sh-alpha-v0.1.0")
    journal = Journal()
    assert run(["--dist", "dist", "--publish", "--product", "alpha"], job(journal)) == 0
    uploads = [call for call in journal.calls if call[0] == "publish" and not call[4]]
    assert {call[2] for call in uploads} == {"alpha"}
    assert uploads[0][1] == "source", "crates.io first"


def test_release_refuses_nothing_shipped_with_status_2(capsys) -> None:
    journal = Journal()
    assert run(["--dist", "dist", "--dry-run"], job(journal, ())) == 2
    assert journal.calls == []
    assert "no product ships" in capsys.readouterr().err


def test_release_needs_the_artifacts_and_a_mode() -> None:
    for argv in (["--dry-run"], ["--dist", "dist"], ["--dist", "dist", "--dry-run", "--publish"]):
        try:
            run(argv, job(Journal()))
        except SystemExit as exit:
            assert exit.code == 2
        else:
            raise AssertionError(f"{argv} was accepted")


def test_real_publish_rejects_wrong_manifest_tags_and_unverified_products(monkeypatch, capsys):
    for name, ref, reason in [
        ("alpha", "refs/heads/main", "manifest tag"),
        ("alpha", "refs/tags/idiomatic-sh-alpha-v0.1.0-rc1", "manifest tag"),
        ("alpha", "refs/tags/idiomatic-sh-beta-v0.1.0", "manifest tag"),
        ("beta", "refs/tags/idiomatic-sh-beta-v0.1.0", "no successful verification gate"),
    ]:
        monkeypatch.setenv("GITHUB_REF", ref)
        journal = Journal()
        assert run(["--dist", "dist", "--publish", "--product", name], job(journal)) == 2
        assert reason in capsys.readouterr().err
        assert journal.calls == []


def run(argv, job):
    parser = argparse.ArgumentParser()
    command.configure_publish(parser)
    return command.run_publish(parser.parse_args(argv), job)
