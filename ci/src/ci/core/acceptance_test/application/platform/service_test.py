from ci.core.acceptance_test.application.platform.service import Service
from ci.core.acceptance_test.domain.requests.types import Platform
from ci.kernel.suites.fixtures.fake import FakeSuites


def test_selected_suite_reports_failure():
    selection = Platform("projects/demo", "cross-os", False, True, False, None)
    provider = FakeSuites({selection: 35})
    assert Service(provider).execute(selection) == 35
