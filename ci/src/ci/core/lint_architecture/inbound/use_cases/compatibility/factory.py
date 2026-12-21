from ci.core.lint_architecture.application.compatibility.interface import (
    ServicePort,
)

from .interface import UseCasePort
from .use_case import UseCase


def new(service: ServicePort) -> UseCasePort:
    return UseCase(service)
