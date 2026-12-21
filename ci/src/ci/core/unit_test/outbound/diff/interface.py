from typing import Protocol

from .types import Changes


class DiffOutboundPort(Protocol):
    def changes(self, base: str | None, files: tuple[str, ...] | None) -> Changes:
        """Read changed paths. Raise DiffError if the comparison cannot be computed."""
        ...
