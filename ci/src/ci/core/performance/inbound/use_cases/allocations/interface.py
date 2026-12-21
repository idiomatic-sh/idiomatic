from typing import Protocol

from ci.core.performance.domain.requests.types import Allocations


class UseCasePort(Protocol):
    def run(self, request: Allocations) -> int: ...
