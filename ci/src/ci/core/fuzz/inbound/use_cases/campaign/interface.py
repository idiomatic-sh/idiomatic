from typing import Protocol

from ci.core.fuzz.domain.requests.types import Campaign


class UseCasePort(Protocol):
    def run(self, request: Campaign) -> int: ...
