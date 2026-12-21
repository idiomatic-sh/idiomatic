from ci.core.lint_architecture.application.compatibility import (
    factory as compatibility_service,
)
from ci.core.lint_architecture.application.standards import factory as standards_service
from ci.core.lint_architecture.inbound.use_cases.compatibility import (
    factory as compatibility_case,
)
from ci.core.lint_architecture.inbound.use_cases.compatibility.interface import (
    UseCasePort as CompatibilityUseCasePort,
)
from ci.core.lint_architecture.inbound.use_cases.standards import (
    factory as standards_case,
)
from ci.core.lint_architecture.inbound.use_cases.standards.interface import (
    UseCasePort as StandardsUseCasePort,
)
from ci.core.lint_architecture.outbound.compatibility.adapters.cargo import (
    factory as compatibility_provider,
)
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_compatibility() -> CompatibilityUseCasePort:
    return compatibility_case.new(compatibility_service.new(compatibility_provider.new()))


def build_standards() -> StandardsUseCasePort:
    return standards_case.new(standards_service.new(suites.new()))
