from typing import Protocol

from ci.core.acceptance_test.domain.requests.types import Scenarios


class ServicePort(Protocol):
    def execute(self, request: Scenarios) -> int: ...
