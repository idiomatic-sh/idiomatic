from typing import Protocol

from ci.core.lint_code.domain.requests.types import Diagnostics

from .types import ExitStatus


class DiagnosticsOutboundPort(Protocol):
    def run(self, request: Diagnostics) -> ExitStatus:
        """Run diagnostics and preserve the child exit status."""
        ...
