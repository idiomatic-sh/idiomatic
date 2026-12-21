from typing import Protocol

from ci.core.lint_code.domain.requests.types import Targets
from ci.kernel.packages.types import PackagesResult

from .types import ExitStatus


class TargetsOutboundPort(Protocol):
    def run(self, request: Targets, packages: PackagesResult) -> ExitStatus:
        """Run targets and preserve the child exit status."""
        ...
