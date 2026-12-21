from ci.core.changed_scope.application.changes.interface import ServicePort
from ci.core.changed_scope.inbound.use_cases.changes.interface import UseCasePort
from ci.core.changed_scope.inbound.use_cases.changes.use_case import UseCase


def new(service: ServicePort) -> UseCasePort:
    return UseCase(service)
