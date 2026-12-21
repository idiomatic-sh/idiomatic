from typing import Protocol

from ci.core.lint_code.domain.requests.types import Targets


class UseCasePort(Protocol):
    def run(self, request: Targets) -> int: ...
