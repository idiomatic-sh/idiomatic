from dataclasses import dataclass

from ci.core.lint_code.domain.requests.types import Diagnostics
from ci.core.lint_code.outbound.diagnostics.interface import DiagnosticsOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: DiagnosticsOutboundPort

    def execute(self, request: Diagnostics) -> int:
        return self.provider.run(request)
