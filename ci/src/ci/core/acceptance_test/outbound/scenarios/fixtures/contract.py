from ci.core.acceptance_test.domain.requests.types import Scenarios
from ci.kernel.packages.types import PackagesResult

from ..interface import ScenariosOutboundPort


def check(port: ScenariosOutboundPort) -> None:
    assert port.run(Scenarios("demo"), PackagesResult(packages=("demo",))) == 37
