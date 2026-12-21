from typing import Protocol

from ci.core.lint_code.domain.requests.types import Diagnostics


class UseCasePort(Protocol):
    def run(self, request: Diagnostics) -> int: ...
