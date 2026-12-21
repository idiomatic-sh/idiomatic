from ci.core.unit_test.domain.selection.types import Package, Workspace

from . import contract
from .fake import FakeWorkspaceMetadata


def test_contract(tmp_path):
    workspace = Workspace(
        tmp_path,
        (Package(tmp_path / "core", "core", (tmp_path / "helper",)), Package(tmp_path / "helper", None, (), False)),
    )
    contract.check(FakeWorkspaceMetadata(workspace), tmp_path)
