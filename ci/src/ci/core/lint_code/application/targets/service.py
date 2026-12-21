from dataclasses import dataclass

from ci.core.lint_code.domain.requests.types import Targets
from ci.core.lint_code.outbound.targets.interface import TargetsOutboundPort
from ci.kernel.packages.interface import PackagesOutboundPort
from ci.kernel.packages.types import Scope


@dataclass(frozen=True, slots=True)
class Service:
    provider: TargetsOutboundPort
    packages: PackagesOutboundPort

    def execute(self, request: Targets) -> int:
        selected = self.packages.select(Scope(request.scope, None))
        if not selected:
            raise ValueError("mandatory package selection is empty")
        return self.provider.run(request, selected)
