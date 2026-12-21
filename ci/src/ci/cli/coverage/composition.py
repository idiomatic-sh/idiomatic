from ci.core.coverage.application.measurement import factory as measurement_service
from ci.core.coverage.application.thresholds import factory as thresholds_service
from ci.core.coverage.inbound.use_cases.measurement import factory as measurement_case
from ci.core.coverage.inbound.use_cases.measurement.interface import (
    UseCasePort as MeasurementUseCasePort,
)
from ci.core.coverage.inbound.use_cases.thresholds import factory as thresholds_case
from ci.core.coverage.inbound.use_cases.thresholds.interface import (
    UseCasePort as ThresholdsUseCasePort,
)
from ci.core.coverage.outbound.measurement.adapters.cargo import (
    factory as measurement_provider,
)
from ci.kernel.packages.adapters.cargo import factory as packages
from ci.kernel.suites.adapters.asymptote import factory as suites


def build_measurement() -> MeasurementUseCasePort:
    return measurement_case.new(measurement_service.new(measurement_provider.new(), packages.new()))


def build_thresholds() -> ThresholdsUseCasePort:
    return thresholds_case.new(thresholds_service.new(suites.new()))
