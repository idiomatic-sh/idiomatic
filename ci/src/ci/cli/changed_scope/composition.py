from __future__ import annotations

import dataclasses
import typing
from pathlib import Path

from ci.core.changed_scope.application.changes import factory as changes_service
from ci.core.changed_scope.application.suites import factory as suites_service
from ci.core.changed_scope.inbound.use_cases.changes import factory as changes_case
from ci.core.changed_scope.inbound.use_cases.changes.interface import (
    UseCasePort as ChangesUseCase,
)
from ci.core.changed_scope.inbound.use_cases.suites import factory as suites_case
from ci.core.changed_scope.inbound.use_cases.suites.interface import (
    UseCasePort as SuitesUseCase,
)
from ci.core.changed_scope.outbound.builds.adapters.file import factory as FileBuilds
from ci.core.changed_scope.outbound.diff.adapters.git import factory as GitDiff
from ci.core.changed_scope.outbound.manifest.adapters.file import (
    factory as ChangesFileManifest,
)
from ci.core.changed_scope.outbound.matrix.adapters.github import (
    factory as matrix_factory,
)
from ci.core.changed_scope.outbound.matrix.interface import MatrixOutboundPort
from ci.core.changed_scope.outbound.suites.adapters.file import factory as FileGroups
from ci.kernel.context.adapters.github import factory as context_factory
from ci.kernel.context.types import ContextResult
from ci.kernel.diff.adapters.git import factory

if typing.TYPE_CHECKING:
    from ci.core.changed_scope.outbound.builds.interface import (
        BuildsOutboundPort as Builds,
    )
    from ci.core.changed_scope.outbound.diff.interface import DiffOutboundPort as Diff
    from ci.core.changed_scope.outbound.manifest.interface import (
        ManifestOutboundPort as ChangesManifest,
    )
    from ci.core.changed_scope.outbound.suites.interface import (
        SuitesOutboundPort as Groups,
    )
    from ci.core.changed_scope.outbound.suites.interface import (
        SuitesOutboundPort as SuitesManifest,
    )

ROOT = Path(__file__).resolve().parents[5]


@dataclasses.dataclass(frozen=True)
class ChangesParts:
    """The ports the job is composed from: the changed paths, each product's patched builds, and its manifest targets."""

    diff: Diff
    builds: Builds
    manifest: ChangesManifest
    groups: Groups


def build_changes() -> ChangesUseCase:
    """The job with its real adapters."""
    return compose_changes(
        ChangesParts(
            diff=GitDiff.new(factory.new(ROOT)),
            builds=FileBuilds.new(ROOT),
            manifest=ChangesFileManifest.new(ROOT),
            groups=FileGroups.new(ROOT),
        )
    )


def compose_changes(parts: ChangesParts) -> ChangesUseCase:
    """The job wired from supplied parts: the seam its intent test fakes every port through."""
    return changes_case.new(changes_service.new(parts.diff, parts.builds, parts.manifest, parts.groups))


@dataclasses.dataclass(frozen=True)
class SuitesParts:
    """The ports the job is composed from: the products' suite manifests."""

    manifest: SuitesManifest


def build_suites() -> SuitesUseCase:
    """The job with its real adapters."""
    return compose_suites(SuitesParts(manifest=FileGroups.new(ROOT)))


def compose_suites(parts: SuitesParts) -> SuitesUseCase:
    """The job wired from supplied parts: the seam its intent test fakes every port through."""
    return suites_case.new(suites_service.new(parts.manifest))


def context() -> ContextResult:
    return context_factory.new().read()


def matrix() -> MatrixOutboundPort:
    return matrix_factory.new()
