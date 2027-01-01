from __future__ import annotations

import dataclasses
import typing
from pathlib import Path

from ci.core.release.application.dispatch import factory as dispatch_service
from ci.core.release.application.publish import factory as publish_service
from ci.core.release.application.publish.types import Registry
from ci.core.release.application.tag import factory as tag_service
from ci.core.release.inbound.use_cases.dispatch import factory as dispatch_case
from ci.core.release.inbound.use_cases.dispatch.interface import (
    UseCasePort as DispatchUseCase,
)
from ci.core.release.inbound.use_cases.publish import factory as publish_case
from ci.core.release.inbound.use_cases.publish.interface import (
    UseCasePort as PublishUseCase,
)
from ci.core.release.inbound.use_cases.tag import factory as tag_case
from ci.core.release.inbound.use_cases.tag.interface import UseCasePort as TagUseCase
from ci.core.release.outbound.build.adapters.cargo import factory as CargoBuild
from ci.core.release.outbound.build.adapters.github import factory as GithubBuild
from ci.core.release.outbound.build.adapters.npm import factory as NpmBuild
from ci.core.release.outbound.build.adapters.pypi import factory as PypiBuild
from ci.core.release.outbound.manifest.adapters.cargo import factory as CargoManifest
from ci.core.release.outbound.publish.adapters.cargo import factory as CargoPublish
from ci.core.release.outbound.publish.adapters.github import factory as GithubPublish
from ci.core.release.outbound.publish.adapters.npm import factory as NpmPublish
from ci.core.release.outbound.publish.adapters.pypi import factory as PypiPublish
from ci.core.release.outbound.references.adapters.github import (
    factory as DispatchGithubTags,
)
from ci.core.release.outbound.registry.adapters.crates_io import (
    factory as CratesIoRegistry,
)
from ci.core.release.outbound.smoke.adapters.npm import factory as NpmSmoke
from ci.core.release.outbound.smoke.adapters.pypi import factory as PypiSmoke
from ci.core.release.outbound.tags.adapters.github import factory as TagGithubTags
from ci.core.release.outbound.verification.adapters.github import (
    factory as GithubVerification,
)
from ci.core.release.outbound.versions.adapters.git import factory as GitManifest
from ci.core.release.outbound.workflows.adapters.github import (
    factory as GithubWorkflows,
)
from ci.kernel.context.adapters.github import factory as context_factory
from ci.kernel.context.types import ContextResult

if typing.TYPE_CHECKING:
    from collections.abc import Mapping

    from ci.core.release.outbound.manifest.interface import (
        ManifestOutboundPort as PublishManifest,
    )
    from ci.core.release.outbound.references.interface import (
        ReferencesOutboundPort as DispatchTags,
    )
    from ci.core.release.outbound.registry.interface import (
        RegistryOutboundPort as TagRegistry,
    )
    from ci.core.release.outbound.tags.interface import TagsOutboundPort as TagTags
    from ci.core.release.outbound.verification.interface import (
        VerificationOutboundPort as Verification,
    )
    from ci.core.release.outbound.versions.interface import (
        VersionsOutboundPort as TagManifest,
    )
    from ci.core.release.outbound.workflows.interface import (
        WorkflowsOutboundPort as Workflows,
    )

ROOT = Path(__file__).resolve().parents[5]


@dataclasses.dataclass(frozen=True)
class TagParts:
    """The ports the job is composed from: manifests, verification, repository tags, and package registry."""

    manifest: TagManifest
    verification: Verification
    tags: TagTags
    registry: TagRegistry


def build_tag() -> TagUseCase:
    """The job with its real adapters."""
    return compose_tag(
        TagParts(
            manifest=GitManifest.new(ROOT),
            tags=TagGithubTags.new(ROOT),
            verification=GithubVerification.new(ROOT),
            registry=CratesIoRegistry.new(ROOT),
        )
    )


def compose_tag(parts: TagParts) -> TagUseCase:
    """The job wired from supplied parts: the seam its intent test fakes every port through."""
    return tag_case.new(tag_service.new(parts.verification, parts.manifest, parts.tags, parts.registry))


@dataclasses.dataclass(frozen=True)
class DispatchParts:
    """The ports the job is composed from: the tag resolver and the workflow dispatcher."""

    tags: DispatchTags
    workflows: Workflows


def build_dispatch() -> DispatchUseCase:
    """The job with its real adapters."""
    manifest = GitManifest.new(Path(__file__).resolve().parents[5])
    return compose_dispatch(DispatchParts(tags=DispatchGithubTags.new(manifest), workflows=GithubWorkflows.new()))


def compose_dispatch(parts: DispatchParts) -> DispatchUseCase:
    """The job wired from supplied parts: the seam its intent test fakes every port through."""
    return dispatch_case.new(dispatch_service.new(parts.tags, parts.workflows))


@dataclasses.dataclass(frozen=True)
class PublishParts:
    """The ports the job is composed from: the manifests, and per registry, in the order
    they run (crates.io first), its build, its smoke when it has one, and its publish when it has one."""

    manifest: PublishManifest
    verification: Verification
    registries: Mapping[str, Registry]


def build_publish(dist: Path) -> PublishUseCase:
    """The job with its real adapters, over the artifacts the build job left in `dist`: a directory per target."""
    return compose_publish(
        PublishParts(
            manifest=CargoManifest.new(ROOT),
            verification=GithubVerification.new(ROOT),
            registries={
                "source": Registry(CargoBuild.new(ROOT), None, CargoPublish.new(CratesIoRegistry.new(ROOT))),
                "launcher": Registry(NpmBuild.new(ROOT, dist), NpmSmoke.new(ROOT), NpmPublish.new()),
                "wheels": Registry(PypiBuild.new(ROOT, dist), PypiSmoke.new(ROOT), PypiPublish.new()),
                # The GitHub Release: SHA256SUMS + draft release + upload + publish via `gh`.
                "archives": Registry(GithubBuild.new(ROOT, dist), None, GithubPublish.new(ROOT)),
            },
        )
    )


def compose_publish(parts: PublishParts) -> PublishUseCase:
    """The job wired from supplied parts: the seam its intent test fakes every port through."""
    return publish_case.new(publish_service.new(parts.verification, parts.manifest, parts.registries))


def context() -> ContextResult:
    return context_factory.new().read()
