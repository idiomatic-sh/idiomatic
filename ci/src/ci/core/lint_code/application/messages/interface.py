from typing import Protocol

from ci.core.lint_code.domain.requests.types import Messages


class ServicePort(Protocol):
    def execute(self, request: Messages) -> int: ...
