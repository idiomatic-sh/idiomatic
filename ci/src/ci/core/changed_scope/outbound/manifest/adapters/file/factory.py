from pathlib import Path

from ci.core.changed_scope.outbound.manifest.adapters.file.adapter import FileAdapter
from ci.core.changed_scope.outbound.manifest.interface import ManifestOutboundPort


def new(root: Path) -> ManifestOutboundPort:
    return FileAdapter(root)
