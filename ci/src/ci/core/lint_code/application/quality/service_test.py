from ci.core.lint_code.application.quality.service import Service
from ci.core.lint_code.domain.requests.types import Quality
from ci.kernel.suites.fixtures.fake import FakeSuites


def test_selected_suite_reports_failure():
    selection = Quality("projects/demo", "pull-request", False, True, False, None)
    provider = FakeSuites({selection: 35})
    assert Service(provider).execute(selection) == 35
