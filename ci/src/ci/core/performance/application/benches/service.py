from dataclasses import dataclass

from ci.core.performance.domain.requests.types import Benches
from ci.core.performance.outbound.benches.interface import BenchesOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort
from ci.kernel.packages.types import Scope


@dataclass(frozen=True, slots=True)
class Service:
    provider: BenchesOutboundPort
    packages: PackagesOutboundPort

    def execute(self, request: Benches) -> int:
        selected = self.packages.select(Scope(request.scope, "bench"))
        if not selected:
            return 0
        return self.provider.run(request, selected)
