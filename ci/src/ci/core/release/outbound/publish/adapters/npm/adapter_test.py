"""What the npm adapter of `publish` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

import subprocess
from pathlib import Path

from ci.core.release.domain.publish.types import Artifact
from ci.core.release.outbound.publish.adapters.npm import factory as publish_factory
from ci.core.release.outbound.publish.adapters.npm.adapter import npm_publish
from ci.core.release.outbound.publish.fixtures import contract

ARTIFACT = Artifact("npm", Path("/packed/demo-1.2.3.tgz"), "shared")


def test_a_dry_run_uploads_nothing_and_passes_for_a_published_version() -> None:
    assert npm_publish(ARTIFACT, True) == [
        "npm",
        "publish",
        "--access",
        "public",
        "--dry-run",
        "--force",
        "/packed/demo-1.2.3.tgz",
    ]


def test_an_upload_is_never_forced() -> None:
    """`--force` belongs to the dry run alone: an upload of a version already published fails."""
    assert "--force" not in npm_publish(ARTIFACT, False)


def test_an_upload_carries_provenance_and_is_no_dry_run() -> None:
    argv = npm_publish(ARTIFACT, False)
    assert "--provenance" in argv and "--dry-run" not in argv


def test_the_mode_reaches_the_registry(monkeypatch) -> None:
    calls = []
    monkeypatch.setattr(subprocess, "run", lambda argv, **_: calls.append(argv))
    for dry_run in (True, False):
        contract.check(publish_factory.new(), None, ARTIFACT, dry_run)
    assert "--dry-run" in calls[0] and "--dry-run" not in calls[1], (
        "a dry run never uploads and an upload is no dry run"
    )


def test_an_upload_is_handed_no_token_and_goes_through_trusted_publishing(monkeypatch) -> None:
    """npm exchanges the workflow's OIDC token itself: the adapter configures no token of its own."""
    calls = []
    monkeypatch.setattr(subprocess, "run", lambda argv, **kwargs: calls.append(kwargs))
    publish_factory.new().publish(None, ARTIFACT, False)
    assert "env" not in calls[0]
