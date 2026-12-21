from typing import Protocol

from ci.core.mutation_test.domain.requests.types import Mutations


class UseCasePort(Protocol):
    def run(self, request: Mutations) -> int: ...
