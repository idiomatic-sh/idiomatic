from typing import Protocol

from ci.core.lint_code.domain.requests.types import Diagnostics


class ServicePort(Protocol):
    def execute(self, request: Diagnostics) -> int: ...
