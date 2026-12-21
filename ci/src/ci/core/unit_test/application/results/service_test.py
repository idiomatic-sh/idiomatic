from ci.core.unit_test.domain.requests.types import Outcome, Results
from ci.core.unit_test.outbound.reporter.fixtures.fake import FakeReporter
from ci.core.unit_test.outbound.results.fixtures.fake import FakeResults
from ci.core.unit_test.outbound.runner.fixtures.fake import FakeRunner

from .service import Service


def test_independent_local_and_workspace_reports():
    reporter = FakeReporter()
    local = FakeResults(Outcome(1, b"local"))
    runner = FakeRunner(Outcome(100, b"workspace"))
    service = Service(local, runner, reporter)
    assert service.execute(Results("python", ("-q",))) == 1
    assert service.execute(Results("workspace", ("--locked",))) == 100
    assert reporter.reports == [b"local", b"workspace"]
    assert local.calls == [("-q",)]
    assert runner.calls == [(("run", "--locked"), True)]
