from ci.core.lint_code.application.diagnostics import factory as diagnostics_service
from ci.core.lint_code.application.messages import factory as messages_service
from ci.core.lint_code.application.quality import factory as quality_service
from ci.core.lint_code.application.targets import factory as targets_service
from ci.core.lint_code.inbound.use_cases.diagnostics import factory as diagnostics_case
from ci.core.lint_code.inbound.use_cases.diagnostics.interface import (
    UseCasePort as DiagnosticsUseCasePort,
)
from ci.core.lint_code.inbound.use_cases.messages import factory as messages_case
from ci.core.lint_code.inbound.use_cases.messages.interface import (
    UseCasePort as MessagesUseCasePort,
)
from ci.core.lint_code.inbound.use_cases.quality import factory as quality_case
from ci.core.lint_code.inbound.use_cases.quality.interface import (
    UseCasePort as QualityUseCasePort,
)
from ci.core.lint_code.inbound.use_cases.targets import factory as targets_case
from ci.core.lint_code.inbound.use_cases.targets.interface import (
    UseCasePort as TargetsUseCasePort,
)
from ci.core.lint_code.outbound.diagnostics.adapters.cargo import (
    factory as diagnostics_provider,
)
from ci.core.lint_code.outbound.messages.adapters.commitizen import (
    factory as messages_provider,
)
from ci.core.lint_code.outbound.targets.adapters.cargo import (
    factory as targets_provider,
)
from ci.kernel.context.adapters.github import factory as context_factory
from ci.kernel.context.types import ContextResult
from ci.kernel.packages.adapters.cargo import factory as packages
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_diagnostics() -> DiagnosticsUseCasePort:
    return diagnostics_case.new(diagnostics_service.new(diagnostics_provider.new()))


def build_messages() -> MessagesUseCasePort:
    return messages_case.new(messages_service.new(messages_provider.new()))


def build_targets() -> TargetsUseCasePort:
    return targets_case.new(targets_service.new(targets_provider.new(), packages.new()))


def build_quality() -> QualityUseCasePort:
    return quality_case.new(quality_service.new(suites.new()))


def context() -> ContextResult:
    return context_factory.new().read()
