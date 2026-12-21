from typing import Protocol

from ci.core.unit_test.domain.requests.types import Defaults


class UseCasePort(Protocol):
    def run(self, request: Defaults) -> int: ...
