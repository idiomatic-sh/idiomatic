from typing import Protocol

from ci.core.unit_test.domain.requests.types import Affected


class UseCasePort(Protocol):
    def run(self, request: Affected) -> int: ...
