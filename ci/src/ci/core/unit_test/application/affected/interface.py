from typing import Protocol

from ci.core.unit_test.domain.requests.types import Affected


class ServicePort(Protocol):
    def execute(self, request: Affected) -> int: ...
