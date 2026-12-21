from typing import Protocol

from ci.core.coverage.domain.requests.types import Thresholds


class ServicePort(Protocol):
    def execute(self, request: Thresholds) -> int: ...
