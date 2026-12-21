from ci.core.lint_code.application.diagnostics.interface import ServicePort

from .interface import UseCasePort
from .use_case import UseCase


def new(service: ServicePort) -> UseCasePort:
    return UseCase(service)
