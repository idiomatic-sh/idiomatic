from typing import Protocol

from ci.core.unit_test.domain.requests.types import Defaults


class ServicePort(Protocol):
    def execute(self, request: Defaults) -> int: ...
