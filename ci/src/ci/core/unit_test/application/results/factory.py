from ci.core.unit_test.outbound.reporter.interface import ReporterOutboundPort
from ci.core.unit_test.outbound.results.interface import ResultsOutboundPort
from ci.core.unit_test.outbound.runner.interface import RunnerOutboundPort

from .interface import ServicePort
from .service import Service


def new(provider: ResultsOutboundPort, runner: RunnerOutboundPort, reporter: ReporterOutboundPort) -> ServicePort:
    return Service(provider, runner, reporter)
