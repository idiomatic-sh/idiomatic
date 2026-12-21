from ci.core.coverage.application.thresholds.service import Service
from ci.core.coverage.domain.requests.types import Thresholds
from ci.kernel.suites.fixtures.fake import FakeSuites


def test_selected_suite_reports_failure():
    selection = Thresholds("projects/demo", "coverage", False, True, False, None)
    provider = FakeSuites({selection: 35})
    assert Service(provider).execute(selection) == 35
