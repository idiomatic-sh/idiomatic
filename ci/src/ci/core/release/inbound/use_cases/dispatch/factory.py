from ci.core.release.application.dispatch.interface import ServicePort
from ci.core.release.inbound.use_cases.dispatch.interface import UseCasePort
from ci.core.release.inbound.use_cases.dispatch.use_case import UseCase


def new(service: ServicePort) -> UseCasePort:
    return UseCase(service)
