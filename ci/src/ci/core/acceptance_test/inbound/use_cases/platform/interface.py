from typing import Protocol

from ci.core.acceptance_test.domain.requests.types import Platform


class UseCasePort(Protocol):
    def run(self, request: Platform) -> int: ...
