from ci.core.security.domain.requests.types import Dependencies

from . import contract
from .fake import FakeDependencies


def test_contract():
    port = FakeDependencies(37)
    contract.check(port)
    assert port.calls == [Dependencies()]
