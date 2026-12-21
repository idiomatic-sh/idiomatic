from typing import Protocol

from ci.core.mutation_test.domain.requests.types import Campaign


class UseCasePort(Protocol):
    def run(self, request: Campaign) -> int: ...
