from typing import Protocol

from ci.core.lint_code.domain.requests.types import Messages


class UseCasePort(Protocol):
    def run(self, request: Messages) -> int: ...
