from ci.core.release.application.publish.interface import ServicePort
from ci.core.release.inbound.use_cases.publish.interface import UseCasePort
from ci.core.release.inbound.use_cases.publish.use_case import UseCase


def new(service: ServicePort) -> UseCasePort:
    return UseCase(service)
