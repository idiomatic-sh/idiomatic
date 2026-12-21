from ci.core.security.application.audit import factory as audit_service
from ci.core.security.application.dependencies import factory as dependencies_service
from ci.core.security.inbound.use_cases.audit import factory as audit_case
from ci.core.security.inbound.use_cases.audit.interface import (
    UseCasePort as AuditUseCasePort,
)
from ci.core.security.inbound.use_cases.dependencies import factory as dependencies_case
from ci.core.security.inbound.use_cases.dependencies.interface import (
    UseCasePort as DependenciesUseCasePort,
)
from ci.core.security.outbound.dependencies.adapters.cargo import (
    factory as dependencies_provider,
)
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_dependencies() -> DependenciesUseCasePort:
    return dependencies_case.new(dependencies_service.new(dependencies_provider.new()))


def build_audit() -> AuditUseCasePort:
    return audit_case.new(audit_service.new(suites.new()))
