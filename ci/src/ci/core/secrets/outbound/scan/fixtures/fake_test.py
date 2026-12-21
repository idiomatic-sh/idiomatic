from ci.core.secrets.domain.requests.types import Scan

from . import contract
from .fake import FakeScan


def test_contract():
    port = FakeScan(37)
    contract.check(port)
    assert port.calls == [Scan(True)]
