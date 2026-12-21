from typing import Protocol

from ci.core.model_check.domain.requests.types import Proofs


class ServicePort(Protocol):
    def execute(self, request: Proofs) -> int: ...
