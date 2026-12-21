from typing import Protocol

from ci.core.secrets.domain.requests.types import Scan


class ServicePort(Protocol):
    def execute(self, request: Scan) -> int: ...
