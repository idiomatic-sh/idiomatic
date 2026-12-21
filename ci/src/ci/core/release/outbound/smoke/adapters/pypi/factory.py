from pathlib import Path

from ci.core.release.outbound.smoke.adapters.pypi.adapter import PypiAdapter
from ci.core.release.outbound.smoke.interface import SmokeOutboundPort


def new(root: Path) -> SmokeOutboundPort:
    return PypiAdapter(root)
