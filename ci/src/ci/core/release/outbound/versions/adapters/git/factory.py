from pathlib import Path

from ci.core.release.outbound.versions.adapters.git.adapter import GitAdapter
from ci.core.release.outbound.versions.interface import VersionsOutboundPort


def new(root: Path) -> VersionsOutboundPort:
    return GitAdapter(root)
