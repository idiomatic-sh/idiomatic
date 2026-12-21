from typing import Protocol

from ci.core.lint_architecture.domain.requests.types import Compatibility


class ServicePort(Protocol):
    def execute(self, request: Compatibility) -> int: ...
