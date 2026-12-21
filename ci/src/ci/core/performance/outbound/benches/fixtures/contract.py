from ci.core.performance.domain.requests.types import Benches
from ci.kernel.packages.types import PackagesResult

from ..interface import BenchesOutboundPort


def check(port: BenchesOutboundPort) -> None:
    assert port.run(Benches("demo"), PackagesResult(packages=("demo",))) == 37
