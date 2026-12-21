from typing import Protocol

from ci.core.model_check.domain.requests.types import Verification


class UseCasePort(Protocol):
    def run(self, request: Verification) -> int: ...
