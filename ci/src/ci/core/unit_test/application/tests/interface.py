from typing import Protocol

from ci.core.unit_test.domain.requests.types import Tests


class ServicePort(Protocol):
    def execute(self, request: Tests) -> int: ...
