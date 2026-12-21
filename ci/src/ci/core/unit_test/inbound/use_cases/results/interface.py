from typing import Protocol

from ci.core.unit_test.domain.requests.types import Results


class UseCasePort(Protocol):
    def run(self, request: Results) -> int: ...
