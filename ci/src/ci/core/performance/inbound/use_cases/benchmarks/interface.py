from typing import Protocol

from ci.core.performance.domain.requests.types import Benchmarks


class UseCasePort(Protocol):
    def run(self, request: Benchmarks) -> int: ...
