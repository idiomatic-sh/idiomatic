from typing import Protocol

from ci.core.secrets.domain.requests.types import Scan

from .types import ExitStatus


class ScanOutboundPort(Protocol):
    def run(self, request: Scan) -> ExitStatus:
        """Run scan and preserve the child exit status."""
        ...
