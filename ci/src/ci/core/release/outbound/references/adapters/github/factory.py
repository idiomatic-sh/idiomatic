from ci.core.release.outbound.references.adapters.github.adapter import GithubAdapter
from ci.core.release.outbound.references.interface import ReferencesOutboundPort
from ci.core.release.outbound.versions.interface import VersionsOutboundPort as Manifest


def new(manifest: Manifest, repository: str | None = None) -> ReferencesOutboundPort:
    return GithubAdapter(manifest, repository)
