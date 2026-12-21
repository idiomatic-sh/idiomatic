from ci.core.lint_code.domain.requests.types import Diagnostics

from ..interface import DiagnosticsOutboundPort


def check(port: DiagnosticsOutboundPort) -> None:
    assert port.run(Diagnostics(True)) == 0
