from ci.kernel.packages.types import PackagesResult

from ..interface import DefaultsOutboundPort
from ..types import Defaults


def check(port: DefaultsOutboundPort):
    assert port.run(Defaults("demo"), PackagesResult(packages=("demo",))) == 37
