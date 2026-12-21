from ci.core.lint_architecture.application.standards.service import Service
from ci.core.lint_architecture.domain.requests.types import Standards
from ci.kernel.suites.fixtures.fake import FakeSuites


def test_selected_suite_reports_failure():
    selection = Standards("projects/demo", "repository-verification", False, True, False, None)
    provider = FakeSuites({selection: 35})
    assert Service(provider).execute(selection) == 35
