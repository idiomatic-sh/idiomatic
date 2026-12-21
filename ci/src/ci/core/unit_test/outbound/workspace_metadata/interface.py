from typing import Protocol

from .types import Workspace


class WorkspaceMetadataOutboundPort(Protocol):
    def read(self) -> Workspace:
        """Read members, runnable targets and local dependency edges."""
        ...
