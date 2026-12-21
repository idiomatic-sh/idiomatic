from typing import Protocol

from ci.core.performance.domain.requests.types import Timings


class ServicePort(Protocol):
    def execute(self, request: Timings) -> int: ...
