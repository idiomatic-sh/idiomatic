from ci.core.lint_code.domain.requests.types import Targets
from ci.kernel.packages.types import PackagesResult

from ..interface import TargetsOutboundPort


def check(port: TargetsOutboundPort) -> None:
    assert port.run(Targets("features", "demo"), PackagesResult(packages=("demo",))) == 37
