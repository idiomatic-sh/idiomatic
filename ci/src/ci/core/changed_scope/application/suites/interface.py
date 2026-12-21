from typing import Protocol

from ci.core.changed_scope.domain.suites.types import Request


class ServicePort(Protocol):
    def execute(self, request: Request) -> tuple[str, ...]: ...
    def suite_rows(self, product: str = "") -> tuple[dict[str, str], ...]: ...
