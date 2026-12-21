from ci.core.coverage.domain.requests.types import Measurement
from ci.kernel.packages.types import PackagesResult

from ..interface import MeasurementOutboundPort


def check(port: MeasurementOutboundPort) -> None:
    assert port.run(Measurement("demo"), PackagesResult(packages=("demo",))) == 37
