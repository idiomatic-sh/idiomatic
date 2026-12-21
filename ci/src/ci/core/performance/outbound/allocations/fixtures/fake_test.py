from ci.core.performance.domain.requests.types import Allocations

from . import contract
from .fake import FakeAllocations


def test_contract():
    port = FakeAllocations(0)
    contract.check(port)
    assert port.calls == [Allocations("MARKER", 5)]
