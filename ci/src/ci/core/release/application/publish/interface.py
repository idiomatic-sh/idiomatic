from typing import Protocol

from ci.core.release.domain.publish.types import Request


class ServicePort(Protocol):
    def execute(self, request: Request) -> int: ...
