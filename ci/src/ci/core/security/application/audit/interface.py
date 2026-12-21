from typing import Protocol

from ci.core.security.domain.requests.types import Audit


class ServicePort(Protocol):
    def execute(self, request: Audit) -> int: ...
