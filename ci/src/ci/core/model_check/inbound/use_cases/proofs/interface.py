from typing import Protocol

from ci.core.model_check.domain.requests.types import Proofs


class UseCasePort(Protocol):
    def run(self, request: Proofs) -> int: ...
