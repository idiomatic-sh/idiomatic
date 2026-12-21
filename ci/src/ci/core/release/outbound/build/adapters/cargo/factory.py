from pathlib import Path

from ci.core.release.outbound.build.adapters.cargo.adapter import CargoAdapter
from ci.core.release.outbound.build.interface import BuildOutboundPort


def new(root: Path) -> BuildOutboundPort:
    return CargoAdapter(root)
