from typing import Protocol

from ci.core.coverage.domain.requests.types import Measurement


class UseCasePort(Protocol):
    def run(self, request: Measurement) -> int: ...
