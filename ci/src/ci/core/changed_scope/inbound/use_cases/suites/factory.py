from ci.core.changed_scope.application.suites.interface import ServicePort
from ci.core.changed_scope.inbound.use_cases.suites.interface import UseCasePort
from ci.core.changed_scope.inbound.use_cases.suites.use_case import UseCase


def new(service: ServicePort) -> UseCasePort:
    return UseCase(service)
