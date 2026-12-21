from ci.core.acceptance_test.application.platform import factory as platform_service
from ci.core.acceptance_test.application.scenarios import factory as scenarios_service
from ci.core.acceptance_test.inbound.use_cases.platform import factory as platform_case
from ci.core.acceptance_test.inbound.use_cases.platform.interface import (
    UseCasePort as PlatformUseCasePort,
)
from ci.core.acceptance_test.inbound.use_cases.scenarios import (
    factory as scenarios_case,
)
from ci.core.acceptance_test.inbound.use_cases.scenarios.interface import (
    UseCasePort as ScenariosUseCasePort,
)
from ci.core.acceptance_test.outbound.scenarios.adapters.cargo import (
    factory as scenarios_provider,
)
from ci.kernel.packages.adapters.cargo import factory as packages
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_scenarios() -> ScenariosUseCasePort:
    return scenarios_case.new(scenarios_service.new(scenarios_provider.new(), packages.new()))


def build_platform() -> PlatformUseCasePort:
    return platform_case.new(platform_service.new(suites.new()))
