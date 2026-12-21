from typing import Protocol

from ci.core.release.domain.tag.types import Request


class UseCasePort(Protocol):
    def run(self, request: Request) -> str: ...
