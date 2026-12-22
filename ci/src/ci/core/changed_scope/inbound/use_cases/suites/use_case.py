from dataclasses import dataclass

from ci.core.changed_scope.application.suites.interface import ServicePort
from ci.core.changed_scope.domain.suites.types import Request


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Request) -> tuple[str, ...]:
        return self.service.execute(request)

    def suite_rows(self, product: str = "") -> tuple[dict[str, str], ...]:
        return self.service.suite_rows(product)

    def cross_os_rows(self, product: str = "") -> list[dict[str, str | bool]]:
        return self.service.cross_os_rows(product)
