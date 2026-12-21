from ci.core.performance.domain.requests.types import Benches
from ci.kernel.packages.types import PackagesResult

from . import contract
from .fake import FakeBenches


def test_contract():
    port = FakeBenches(37)
    contract.check(port)
    assert port.calls == [(Benches("demo"), PackagesResult(packages=("demo",)))]
