from typing import Protocol

from ci.core.fuzz.domain.requests.types import Campaign


class ServicePort(Protocol):
    def execute(self, request: Campaign) -> int: ...
