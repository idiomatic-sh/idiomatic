from typing import Protocol

from .types import ContextResult


class ContextOutboundPort(Protocol):
    def read(self) -> ContextResult:
        """Read the revision and optional event and output locations for this invocation."""
        ...
