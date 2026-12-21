from dataclasses import dataclass, field

from ci.core.performance.domain.requests.types import Benches
from ci.kernel.packages.types import PackagesResult

from ..interface import BenchesOutboundPort
from ..types import ExitStatus


@dataclass
class FakeBenches(BenchesOutboundPort):
    status: ExitStatus
    calls: list[tuple[Benches, PackagesResult]] = field(default_factory=list)

    def run(self, request: Benches, packages: PackagesResult) -> ExitStatus:
        self.calls.append((request, packages))
        return self.status
