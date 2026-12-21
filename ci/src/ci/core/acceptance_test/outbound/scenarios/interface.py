from typing import Protocol

from ci.core.acceptance_test.domain.requests.types import Scenarios
from ci.kernel.packages.types import PackagesResult

from .types import ExitStatus


class ScenariosOutboundPort(Protocol):
    def run(self, request: Scenarios, packages: PackagesResult) -> ExitStatus:
        """Run scenarios and preserve the child exit status."""
        ...
