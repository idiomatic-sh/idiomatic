from dataclasses import dataclass

from ..interface import WorkspaceMetadataOutboundPort
from ..types import Workspace


@dataclass
class FakeWorkspaceMetadata(WorkspaceMetadataOutboundPort):
    workspace: Workspace
    calls: int = 0

    def read(self):
        self.calls += 1
        return self.workspace
