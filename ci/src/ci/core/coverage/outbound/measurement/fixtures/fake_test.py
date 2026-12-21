from ci.core.coverage.domain.requests.types import Measurement
from ci.kernel.packages.types import PackagesResult

from . import contract
from .fake import FakeMeasurement


def test_contract():
    port = FakeMeasurement(37)
    contract.check(port)
    assert port.calls == [(Measurement("demo"), PackagesResult(packages=("demo",)))]
