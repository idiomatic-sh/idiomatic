from ci.core.unit_test.domain.selection.types import Package

from ..interface import WorkspaceMetadataOutboundPort
from ..types import Workspace


def check(port: WorkspaceMetadataOutboundPort, root):
    assert port.read() == Workspace(
        root, (Package(root / "core", "core", (root / "helper",)), Package(root / "helper", None, (), False))
    )
