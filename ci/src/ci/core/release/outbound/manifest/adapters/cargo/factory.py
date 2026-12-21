from pathlib import Path

from ci.core.release.outbound.manifest.adapters.cargo.adapter import CargoAdapter
from ci.core.release.outbound.manifest.interface import ManifestOutboundPort


def new(root: Path) -> ManifestOutboundPort:
    return CargoAdapter(root)
