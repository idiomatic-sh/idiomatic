from typing import Protocol

from ci.core.secrets.domain.requests.types import Scan


class UseCasePort(Protocol):
    def run(self, request: Scan) -> int: ...
