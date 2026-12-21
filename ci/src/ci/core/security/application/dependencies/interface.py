from typing import Protocol

from ci.core.security.domain.requests.types import Dependencies


class ServicePort(Protocol):
    def execute(self, request: Dependencies) -> int: ...
