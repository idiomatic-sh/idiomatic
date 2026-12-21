from dataclasses import dataclass, field

from ci.core.lint_architecture.domain.requests.types import Compatibility

from ..interface import CompatibilityOutboundPort
from ..types import ExitStatus


@dataclass
class FakeCompatibility(CompatibilityOutboundPort):
    status: ExitStatus
    calls: list[Compatibility] = field(default_factory=list)

    def run(self, request: Compatibility) -> ExitStatus:
        self.calls.append(request)
        return self.status
