from typing import Protocol

from ci.core.performance.domain.requests.types import Allocations


class ServicePort(Protocol):
    def execute(self, request: Allocations) -> int: ...
