from typing import Protocol

from ci.core.lint_architecture.domain.requests.types import Compatibility

from .types import ExitStatus


class CompatibilityOutboundPort(Protocol):
    def run(self, request: Compatibility) -> ExitStatus:
        """Run compatibility and preserve the child exit status."""
        ...
