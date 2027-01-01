from __future__ import annotations

from pathlib import Path

from ci.core.release.outbound.registry.adapters.crates_io.adapter import CratesIoAdapter
from ci.core.release.outbound.registry.interface import RegistryOutboundPort


def new(root: Path) -> RegistryOutboundPort:
    return CratesIoAdapter(root)
