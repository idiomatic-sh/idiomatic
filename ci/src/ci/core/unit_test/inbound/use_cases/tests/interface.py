from typing import Protocol

from ci.core.unit_test.domain.requests.types import Tests


class UseCasePort(Protocol):
    def run(self, request: Tests) -> int: ...
