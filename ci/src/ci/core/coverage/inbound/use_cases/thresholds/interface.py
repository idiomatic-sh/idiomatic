from typing import Protocol

from ci.core.coverage.domain.requests.types import Thresholds


class UseCasePort(Protocol):
    def run(self, request: Thresholds) -> int: ...
