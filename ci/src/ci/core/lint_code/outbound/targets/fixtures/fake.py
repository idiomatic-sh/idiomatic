from dataclasses import dataclass, field

from ci.core.lint_code.domain.requests.types import Targets
from ci.kernel.packages.types import PackagesResult

from ..interface import TargetsOutboundPort
from ..types import ExitStatus


@dataclass
class FakeTargets(TargetsOutboundPort):
    status: ExitStatus
    calls: list[tuple[Targets, PackagesResult]] = field(default_factory=list)

    def run(self, request: Targets, packages: PackagesResult) -> ExitStatus:
        self.calls.append((request, packages))
        return self.status
