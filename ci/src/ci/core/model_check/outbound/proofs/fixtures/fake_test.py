from ..types import Evidence
from . import contract
from .fake import FakeProofs


def test_contract():
    port = FakeProofs((0, ("demo-core",)), {"demo-core": Evidence(37, False)})
    contract.check(port)
    assert port.verified == ["demo-core"]
