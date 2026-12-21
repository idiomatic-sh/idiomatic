from pathlib import Path

from ci.core.changed_scope.outbound.builds.adapters.file.adapter import FileAdapter
from ci.core.changed_scope.outbound.builds.interface import BuildsOutboundPort


def new(root: Path) -> BuildsOutboundPort:
    return FileAdapter(root)
