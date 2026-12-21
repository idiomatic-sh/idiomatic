from typing import Protocol

from ci.core.acceptance_test.domain.requests.types import Scenarios


class UseCasePort(Protocol):
    def run(self, request: Scenarios) -> int: ...
