from typing import Protocol

from ci.core.lint_architecture.domain.requests.types import Standards


class ServicePort(Protocol):
    def execute(self, request: Standards) -> int: ...
