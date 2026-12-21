from typing import Protocol

from ci.core.performance.domain.requests.types import Benchmarks


class ServicePort(Protocol):
    def execute(self, request: Benchmarks) -> int: ...
