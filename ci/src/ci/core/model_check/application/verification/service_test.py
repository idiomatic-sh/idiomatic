from ci.core.model_check.application.verification.service import Service
from ci.core.model_check.domain.requests.types import Verification
from ci.kernel.suites.fixtures.fake import FakeSuites


def test_selected_suite_reports_failure():
    selection = Verification("projects/demo", "model-check", False, True, False, None)
    provider = FakeSuites({selection: 35})
    assert Service(provider).execute(selection) == 35
