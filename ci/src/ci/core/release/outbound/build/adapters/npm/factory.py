from pathlib import Path

from ci.core.release.outbound.build.adapters.npm.adapter import NpmAdapter
from ci.core.release.outbound.build.interface import BuildOutboundPort


def new(root: Path, dist: Path) -> BuildOutboundPort:
    return NpmAdapter(root, dist)
