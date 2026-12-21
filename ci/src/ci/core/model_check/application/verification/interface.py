from typing import Protocol

from ci.core.model_check.domain.requests.types import Verification


class ServicePort(Protocol):
    def execute(self, request: Verification) -> int: ...
