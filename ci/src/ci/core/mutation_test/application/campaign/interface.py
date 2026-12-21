from typing import Protocol

from ci.core.mutation_test.domain.requests.types import Campaign


class ServicePort(Protocol):
    def execute(self, request: Campaign) -> int: ...
