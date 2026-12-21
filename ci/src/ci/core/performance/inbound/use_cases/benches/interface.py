from typing import Protocol

from ci.core.performance.domain.requests.types import Benches


class UseCasePort(Protocol):
    def run(self, request: Benches) -> int: ...
