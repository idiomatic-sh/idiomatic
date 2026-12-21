from dataclasses import dataclass, field

from ci.core.acceptance_test.domain.requests.types import Scenarios
from ci.kernel.packages.types import PackagesResult

from ..interface import ScenariosOutboundPort
from ..types import ExitStatus


@dataclass
class FakeScenarios(ScenariosOutboundPort):
    status: ExitStatus
    calls: list[tuple[Scenarios, PackagesResult]] = field(default_factory=list)

    def run(self, request: Scenarios, packages: PackagesResult) -> ExitStatus:
        self.calls.append((request, packages))
        return self.status
