from typing import Protocol

from ci.core.lint_code.domain.requests.types import Quality


class UseCasePort(Protocol):
    def run(self, request: Quality) -> int: ...
