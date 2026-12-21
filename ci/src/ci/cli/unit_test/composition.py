from ci.core.unit_test.application.affected import factory as affected_service
from ci.core.unit_test.application.defaults import factory as defaults_service
from ci.core.unit_test.application.results import factory as results_service
from ci.core.unit_test.application.tests import factory as tests_service
from ci.core.unit_test.inbound.use_cases.affected import factory as affected_use_case
from ci.core.unit_test.inbound.use_cases.affected.interface import (
    UseCasePort as AffectedUseCasePort,
)
from ci.core.unit_test.inbound.use_cases.defaults import factory as defaults_use_case
from ci.core.unit_test.inbound.use_cases.defaults.interface import (
    UseCasePort as DefaultsUseCasePort,
)
from ci.core.unit_test.inbound.use_cases.results import factory as results_use_case
from ci.core.unit_test.inbound.use_cases.results.interface import (
    UseCasePort as ResultsUseCasePort,
)
from ci.core.unit_test.inbound.use_cases.tests import factory as tests_use_case
from ci.core.unit_test.inbound.use_cases.tests.interface import (
    UseCasePort as TestsUseCasePort,
)
from ci.core.unit_test.outbound.defaults.adapters.nextest import factory as defaults
from ci.core.unit_test.outbound.diff.adapters.git import factory as diff
from ci.core.unit_test.outbound.reporter.adapters.junit import factory as reporter
from ci.core.unit_test.outbound.results.adapters.pytest import factory as results
from ci.core.unit_test.outbound.runner.adapters.nextest import factory as runner
from ci.core.unit_test.outbound.workspace_metadata.adapters.cargo import (
    factory as workspace_metadata,
)
from ci.kernel.packages.adapters.cargo import factory as packages
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_affected() -> AffectedUseCasePort:
    service = affected_service.new(diff.new(), workspace_metadata.new(), runner.new(), reporter.new())
    return affected_use_case.new(service)


def build_defaults() -> DefaultsUseCasePort:
    service = defaults_service.new(defaults.new(), packages.new())
    return defaults_use_case.new(service)


def build_tests() -> TestsUseCasePort:
    service = tests_service.new(suites.new())
    return tests_use_case.new(service)


def build_results() -> ResultsUseCasePort:
    service = results_service.new(results.new(), runner.new(), reporter.new())
    return results_use_case.new(service)
