from typing import Protocol

from ci.core.lint_architecture.domain.requests.types import Compatibility


class UseCasePort(Protocol):
    def run(self, request: Compatibility) -> int: ...
