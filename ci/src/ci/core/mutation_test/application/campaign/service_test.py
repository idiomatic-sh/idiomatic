from ci.core.mutation_test.application.campaign.service import Service
from ci.core.mutation_test.domain.requests.types import Campaign
from ci.core.mutation_test.outbound.campaign.fixtures.fake import FakeCampaign


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Campaign(("demo",), "output", True, "1/2")
    runner = FakeCampaign(-15)
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.calls == [request]
