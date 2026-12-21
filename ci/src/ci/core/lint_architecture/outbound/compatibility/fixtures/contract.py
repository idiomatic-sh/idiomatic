from ci.core.lint_architecture.domain.requests.types import Compatibility

from ..interface import CompatibilityOutboundPort


def check(port: CompatibilityOutboundPort) -> None:
    assert port.run(Compatibility()) == 0
