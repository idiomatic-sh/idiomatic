from typing import Protocol

from ci.core.security.domain.requests.types import Dependencies


class UseCasePort(Protocol):
    def run(self, request: Dependencies) -> int: ...
