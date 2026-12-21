from ci.core.security.application.audit.service import Service
from ci.core.security.domain.requests.types import Audit
from ci.kernel.suites.fixtures.fake import FakeSuites


def test_selected_suite_reports_failure():
    selection = Audit("projects/demo", "tool-audit", False, True, False, None)
    provider = FakeSuites({selection: 35})
    assert Service(provider).execute(selection) == 35
