from dataclasses import dataclass

from ci.core.lint_code.domain.requests.types import Quality
from ci.kernel.suites.interface import SuitesOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: SuitesOutboundPort

    def execute(self, request: Quality) -> int:
        return self.provider.run(request).status
