from ci.core.acceptance_test.domain.requests.types import Scenarios
from ci.kernel.packages.types import PackagesResult

from . import contract
from .fake import FakeScenarios


def test_contract():
    port = FakeScenarios(37)
    contract.check(port)
    assert port.calls == [(Scenarios("demo"), PackagesResult(packages=("demo",)))]
