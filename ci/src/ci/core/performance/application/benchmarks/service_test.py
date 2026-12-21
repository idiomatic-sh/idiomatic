from ci.core.performance.application.benchmarks.service import Service
from ci.core.performance.domain.requests.types import Benchmarks
from ci.kernel.suites.fixtures.fake import FakeSuites


def test_selected_suite_reports_failure():
    selection = Benchmarks("projects/demo", "pr-perf", False, True, False, None)
    provider = FakeSuites({selection: 35})
    assert Service(provider).execute(selection) == 35
