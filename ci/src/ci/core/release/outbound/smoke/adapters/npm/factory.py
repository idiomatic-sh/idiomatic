from pathlib import Path

from ci.core.release.outbound.smoke.adapters.npm.adapter import NpmAdapter
from ci.core.release.outbound.smoke.interface import SmokeOutboundPort


def new(root: Path) -> SmokeOutboundPort:
    return NpmAdapter(root)
