"""What the pypi adapter of `publish` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

import subprocess
from pathlib import Path

from ci.core.release.domain.publish.types import Artifact
from ci.core.release.outbound.publish.adapters.pypi import factory as publish_factory
from ci.core.release.outbound.publish.adapters.pypi.adapter import uv_publish
from ci.core.release.outbound.publish.fixtures import contract

ARTIFACT = Artifact("pypi", Path("/wheels/demo.whl"), "x86_64-unknown-linux-gnu")


def test_a_dry_run_uploads_nothing() -> None:
    assert uv_publish(ARTIFACT, True) == ["uv", "publish", "--dry-run", "/wheels/demo.whl"]


def test_an_upload_goes_through_trusted_publishing_only() -> None:
    assert uv_publish(ARTIFACT, False) == ["uv", "publish", "--trusted-publishing", "always", "/wheels/demo.whl"]


def test_the_mode_reaches_the_registry(monkeypatch) -> None:
    calls = []
    monkeypatch.setattr(subprocess, "run", lambda argv, **_: calls.append(argv))
    for dry_run in (True, False):
        contract.check(publish_factory.new(), None, ARTIFACT, dry_run)
    assert "--dry-run" in calls[0] and "--dry-run" not in calls[1], (
        "a dry run never uploads and an upload is no dry run"
    )
