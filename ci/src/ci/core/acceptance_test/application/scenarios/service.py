from dataclasses import dataclass

from ci.core.acceptance_test.domain.requests.types import Scenarios
from ci.core.acceptance_test.outbound.scenarios.interface import ScenariosOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort
from ci.kernel.packages.types import Scope


@dataclass(frozen=True, slots=True)
class Service:
    provider: ScenariosOutboundPort
    packages: PackagesOutboundPort

    def execute(self, request: Scenarios) -> int:
        selected = self.packages.select(Scope(request.scope, "bdd"))
        if not selected:
            return 0
        return self.provider.run(request, selected)
