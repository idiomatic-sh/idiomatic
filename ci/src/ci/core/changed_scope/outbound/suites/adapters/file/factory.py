from pathlib import Path

from ci.core.changed_scope.outbound.suites.adapters.file.adapter import FileAdapter
from ci.core.changed_scope.outbound.suites.interface import SuitesOutboundPort


def new(root: Path) -> SuitesOutboundPort:
    return FileAdapter(root)
