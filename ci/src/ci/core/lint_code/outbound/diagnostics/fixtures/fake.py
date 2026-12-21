from dataclasses import dataclass, field

from ci.core.lint_code.domain.requests.types import Diagnostics

from ..interface import DiagnosticsOutboundPort
from ..types import ExitStatus


@dataclass
class FakeDiagnostics(DiagnosticsOutboundPort):
    status: ExitStatus
    calls: list[Diagnostics] = field(default_factory=list)

    def run(self, request: Diagnostics) -> ExitStatus:
        self.calls.append(request)
        return self.status
