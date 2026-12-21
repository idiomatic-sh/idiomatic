from ci.core.lint_code.domain.requests.types import Messages

from . import contract
from .fake import FakeMessages


def test_contract():
    port = FakeMessages(37)
    contract.check(port)
    assert port.calls == [Messages("event.json")]
