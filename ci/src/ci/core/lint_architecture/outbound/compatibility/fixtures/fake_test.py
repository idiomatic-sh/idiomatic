from ci.core.lint_architecture.domain.requests.types import Compatibility

from . import contract
from .fake import FakeCompatibility


def test_contract():
    port = FakeCompatibility(0)
    contract.check(port)
    assert port.calls == [Compatibility()]
