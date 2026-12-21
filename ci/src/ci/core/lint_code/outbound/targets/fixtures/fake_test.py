from ci.core.lint_code.domain.requests.types import Targets
from ci.kernel.packages.types import PackagesResult

from . import contract
from .fake import FakeTargets


def test_contract():
    port = FakeTargets(37)
    contract.check(port)
    assert port.calls == [(Targets("features", "demo"), PackagesResult(packages=("demo",)))]
