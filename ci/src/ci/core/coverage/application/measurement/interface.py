from typing import Protocol

from ci.core.coverage.domain.requests.types import Measurement


class ServicePort(Protocol):
    def execute(self, request: Measurement) -> int: ...
