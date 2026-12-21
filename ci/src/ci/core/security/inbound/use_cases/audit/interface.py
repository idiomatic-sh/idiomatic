from typing import Protocol

from ci.core.security.domain.requests.types import Audit


class UseCasePort(Protocol):
    def run(self, request: Audit) -> int: ...
