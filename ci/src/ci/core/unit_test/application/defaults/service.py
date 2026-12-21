from dataclasses import dataclass

from ci.core.unit_test.domain.requests.types import Defaults
from ci.core.unit_test.outbound.defaults.interface import DefaultsOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort
from ci.kernel.packages.types import Scope


@dataclass(frozen=True, slots=True)
class Service:
    provider: DefaultsOutboundPort
    packages: PackagesOutboundPort

    def execute(self, request: Defaults) -> int:
        selected = self.packages.select(Scope(request.scope))
        if not selected:
            raise ValueError("Running mandatory default tests requires a nonempty package selection")
        return self.provider.run(request, selected)
