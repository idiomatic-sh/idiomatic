from ci.core.performance.domain.requests.types import Timings

from . import contract
from .fake import FakeTimings


def test_contract():
    port = FakeTimings(37)
    contract.check(port)
    assert port.calls == [Timings("HEAD", None, "demo", None, None)]
