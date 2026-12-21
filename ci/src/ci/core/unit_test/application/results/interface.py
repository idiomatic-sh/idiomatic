from typing import Protocol

from ci.core.unit_test.domain.requests.types import Results


class ServicePort(Protocol):
    def execute(self, request: Results) -> int: ...
