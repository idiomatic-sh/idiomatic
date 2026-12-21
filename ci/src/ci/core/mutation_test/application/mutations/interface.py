from typing import Protocol

from ci.core.mutation_test.domain.requests.types import Mutations


class ServicePort(Protocol):
    def execute(self, request: Mutations) -> int: ...
