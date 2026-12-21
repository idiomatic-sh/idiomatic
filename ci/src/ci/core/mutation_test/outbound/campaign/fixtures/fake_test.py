from ci.core.mutation_test.domain.requests.types import Campaign

from . import contract
from .fake import FakeCampaign


def test_contract():
    port = FakeCampaign(37)
    contract.check(port)
    assert port.calls == [Campaign(("demo",), "output", True, "1/2")]
