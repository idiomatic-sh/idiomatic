from ci.core.release.application.tag.interface import ServicePort
from ci.core.release.inbound.use_cases.tag.interface import UseCasePort
from ci.core.release.inbound.use_cases.tag.use_case import UseCase


def new(service: ServicePort) -> UseCasePort:
    return UseCase(service)
