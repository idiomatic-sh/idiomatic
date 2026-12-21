from dataclasses import dataclass

from ci.core.unit_test.domain.requests.types import Results
from ci.core.unit_test.outbound.reporter.interface import ReporterOutboundPort
from ci.core.unit_test.outbound.results.interface import ResultsOutboundPort
from ci.core.unit_test.outbound.runner.interface import RunnerOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: ResultsOutboundPort
    runner: RunnerOutboundPort
    reporter: ReporterOutboundPort

    def execute(self, request: Results) -> int:
        if request.kind == "python":
            result = self.provider.run(request.arguments)
        elif request.kind == "workspace":
            command = self.runner.command(None, request.arguments)
            result = self.runner.run(command, True)
        else:
            raise ValueError(f"Unknown test source {request.kind!r}")
        if result.report:
            self.reporter.publish(result.report)
        return result.status
