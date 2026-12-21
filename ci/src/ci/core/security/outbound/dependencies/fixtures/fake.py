from dataclasses import dataclass, field

from ci.core.security.domain.requests.types import Dependencies

from ..interface import DependenciesOutboundPort
from ..types import ExitStatus


@dataclass
class FakeDependencies(DependenciesOutboundPort):
    status: ExitStatus
    calls: list[Dependencies] = field(default_factory=list)

    def run(self, request: Dependencies) -> ExitStatus:
        self.calls.append(request)
        return self.status
