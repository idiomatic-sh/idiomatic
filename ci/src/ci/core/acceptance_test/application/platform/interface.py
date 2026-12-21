from typing import Protocol

from ci.core.acceptance_test.domain.requests.types import Platform


class ServicePort(Protocol):
    def execute(self, request: Platform) -> int: ...
