from typing import Protocol

from .domain.types import Scope
from .types import PackagesResult


class PackagesOutboundPort(Protocol):
    def select(self, scope: Scope) -> PackagesResult:
        """Only optional target filters may yield no packages. Reject empty mandatory selections."""
        ...
