from typing import Protocol

from ci.core.release.domain.tag.types import Request


class ServicePort(Protocol):
    def execute(self, request: Request) -> str: ...
