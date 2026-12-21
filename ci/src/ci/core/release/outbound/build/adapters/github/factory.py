from pathlib import Path

from ci.core.release.outbound.build.adapters.github.adapter import GithubAdapter
from ci.core.release.outbound.build.interface import BuildOutboundPort


def new(root: Path, dist: Path) -> BuildOutboundPort:
    return GithubAdapter(root, dist)
