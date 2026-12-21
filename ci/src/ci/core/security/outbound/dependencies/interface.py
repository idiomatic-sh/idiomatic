from typing import Protocol

from ci.core.security.domain.requests.types import Dependencies

from .types import ExitStatus


class DependenciesOutboundPort(Protocol):
    def run(self, request: Dependencies) -> ExitStatus:
        """Run dependencies and preserve the child exit status."""
        ...
