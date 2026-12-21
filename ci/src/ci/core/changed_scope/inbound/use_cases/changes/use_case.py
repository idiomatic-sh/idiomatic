from dataclasses import dataclass

from ci.core.changed_scope.application.changes.interface import ServicePort
from ci.core.changed_scope.domain.changes.types import CrateTarget, Plan, Request


@dataclass(frozen=True, slots=True)
class UseCase:
    service: ServicePort

    def run(self, request: Request) -> Plan:
        return self.service.execute(request)

    def crate_rows(self, crates: tuple[CrateTarget, ...]) -> list[dict[str, str | bool]]:
        return self.service.crate_rows(crates)

    def msrv_rows(self, plan: Plan) -> list[dict[str, str]]:
        return self.service.msrv_rows(plan)

    def workspace_rows(self, plan: Plan) -> list[dict[str, str]]:
        return self.service.workspace_rows(plan)

    def release_test_rows(self, plan: Plan) -> list[dict[str, str]]:
        return self.service.release_test_rows(plan)
