from ci.core.lint_code.domain.requests.types import Diagnostics

from . import contract
from .fake import FakeDiagnostics


def test_contract():
    port = FakeDiagnostics(0)
    contract.check(port)
    assert port.calls == [Diagnostics(True)]
