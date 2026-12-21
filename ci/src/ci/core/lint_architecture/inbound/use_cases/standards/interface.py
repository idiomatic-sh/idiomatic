from typing import Protocol

from ci.core.lint_architecture.domain.requests.types import Standards


class UseCasePort(Protocol):
    def run(self, request: Standards) -> int: ...
