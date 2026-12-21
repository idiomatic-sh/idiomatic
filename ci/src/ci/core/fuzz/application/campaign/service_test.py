from ci.core.fuzz.application.campaign.service import Service
from ci.core.fuzz.domain.requests.types import Campaign
from ci.kernel.suites.fixtures.fake import FakeSuites


def test_selected_suite_reports_failure():
    selection = Campaign("projects/demo", "fuzz", False, True, False, None)
    provider = FakeSuites({selection: 35})
    assert Service(provider).execute(selection) == 35
