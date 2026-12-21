from ci.core.performance.application.allocations import factory as allocations_service
from ci.core.performance.application.benches import factory as benches_service
from ci.core.performance.application.benchmarks import factory as benchmarks_service
from ci.core.performance.application.timings import factory as timings_service
from ci.core.performance.inbound.use_cases.allocations import (
    factory as allocations_case,
)
from ci.core.performance.inbound.use_cases.allocations.interface import (
    UseCasePort as AllocationsUseCasePort,
)
from ci.core.performance.inbound.use_cases.benches import factory as benches_case
from ci.core.performance.inbound.use_cases.benches.interface import (
    UseCasePort as BenchesUseCasePort,
)
from ci.core.performance.inbound.use_cases.benchmarks import factory as benchmarks_case
from ci.core.performance.inbound.use_cases.benchmarks.interface import (
    UseCasePort as BenchmarksUseCasePort,
)
from ci.core.performance.inbound.use_cases.timings import factory as timings_case
from ci.core.performance.inbound.use_cases.timings.interface import (
    UseCasePort as TimingsUseCasePort,
)
from ci.core.performance.outbound.allocations.adapters.dhat import (
    factory as allocations_provider,
)
from ci.core.performance.outbound.benches.adapters.cargo import (
    factory as benches_provider,
)
from ci.core.performance.outbound.timings.adapters.paired import (
    factory as timings_provider,
)
from ci.kernel.packages.adapters.cargo import factory as packages
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_timings() -> TimingsUseCasePort:
    return timings_case.new(timings_service.new(timings_provider.new()))


def build_allocations() -> AllocationsUseCasePort:
    return allocations_case.new(allocations_service.new(allocations_provider.new()))


def build_benches() -> BenchesUseCasePort:
    return benches_case.new(benches_service.new(benches_provider.new(), packages.new()))


def build_benchmarks() -> BenchmarksUseCasePort:
    return benchmarks_case.new(benchmarks_service.new(suites.new()))
