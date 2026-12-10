"""The `changes` job's composition: the one place its adapters are chosen."""

from __future__ import annotations

import dataclasses
import typing
from pathlib import Path

from ci.changes.builds.adapters.file.adapter import FileBuilds
from ci.changes.diff.adapters.git.adapter import GitDiff
from ci.changes.manifest.adapters.file.adapter import FileManifest
from ci.changes.use_case import UseCase

if typing.TYPE_CHECKING:
    from ci.changes.builds.interface import Builds
    from ci.changes.diff.interface import Diff
    from ci.changes.manifest.interface import Manifest

ROOT = Path(__file__).resolve().parents[2]


@dataclasses.dataclass(frozen=True)
class Parts:
    """The ports the job is composed from: the changed paths, each product's patched builds, and its manifest targets."""

    diff: Diff
    builds: Builds
    manifest: Manifest


def build() -> UseCase:
    """The job with its real adapters."""
    return compose(Parts(diff=GitDiff(ROOT), builds=FileBuilds(ROOT), manifest=FileManifest(ROOT)))


def compose(parts: Parts) -> UseCase:
    """The job wired from supplied parts: the seam its intent test fakes every port through."""
    return UseCase(parts.diff, parts.builds, parts.manifest)
