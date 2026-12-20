"""The `dispatch` job's composition: the one place its adapters are chosen."""

from __future__ import annotations

import dataclasses
import time
import typing
from pathlib import Path

from ci.dispatch.tags.adapters.github.adapter import GithubTags
from ci.dispatch.use_case import UseCase
from ci.dispatch.workflows.adapters.github.adapter import GithubWorkflows
from ci.tag.manifest.adapters.git.adapter import GitManifest

if typing.TYPE_CHECKING:
    from collections.abc import Callable

    from ci.dispatch.tags.interface import Tags
    from ci.dispatch.workflows.interface import Workflows


@dataclasses.dataclass(frozen=True)
class Parts:
    """The ports the job is composed from: the tag resolver and the workflow dispatcher."""

    tags: Tags
    workflows: Workflows
    sleep: Callable[[float], None] = time.sleep


def build() -> UseCase:
    """The job with its real adapters."""
    manifest = GitManifest(Path(__file__).resolve().parents[2])
    return compose(Parts(tags=GithubTags(manifest), workflows=GithubWorkflows()))


def compose(parts: Parts) -> UseCase:
    """The job wired from supplied parts: the seam its intent test fakes every port through."""
    return UseCase(parts.tags, parts.workflows, parts.sleep)
