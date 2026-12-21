from typing import Protocol

from .types import Suite, SuitesResult


class SuitesOutboundPort(Protocol):
    def run(self, request: Suite) -> SuitesResult:
        """Run exactly one selection and report the unmodified process status."""
        ...
