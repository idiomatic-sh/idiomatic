from pathlib import Path

from ci.core.release.outbound.build.adapters.pypi.adapter import PypiAdapter
from ci.core.release.outbound.build.interface import BuildOutboundPort


def new(root: Path, dist: Path) -> BuildOutboundPort:
    return PypiAdapter(root, dist)
