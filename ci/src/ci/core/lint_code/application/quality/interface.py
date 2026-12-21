from typing import Protocol

from ci.core.lint_code.domain.requests.types import Quality


class ServicePort(Protocol):
    def execute(self, request: Quality) -> int: ...
