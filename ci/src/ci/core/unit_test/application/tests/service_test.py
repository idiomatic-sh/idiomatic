from ci.core.unit_test.domain.requests.types import Tests
from ci.kernel.suites.fixtures.fake import FakeSuites

from .service import Service


def test_selected_suite_reports_failure():
    selection = Tests("projects/demo", "documentation", False, True, False, None)
    assert Service(FakeSuites({selection: 35})).execute(selection) == 35
