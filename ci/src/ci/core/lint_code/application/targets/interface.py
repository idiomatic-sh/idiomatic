from typing import Protocol

from ci.core.lint_code.domain.requests.types import Targets


class ServicePort(Protocol):
    def execute(self, request: Targets) -> int: ...
