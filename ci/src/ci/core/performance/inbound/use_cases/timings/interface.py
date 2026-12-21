from typing import Protocol

from ci.core.performance.domain.requests.types import Timings


class UseCasePort(Protocol):
    def run(self, request: Timings) -> int: ...
