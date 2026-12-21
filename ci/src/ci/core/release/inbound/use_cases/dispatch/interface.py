from typing import Protocol

from ci.core.release.domain.dispatch.types import Request


class UseCasePort(Protocol):
    def run(self, request: Request) -> int: ...
