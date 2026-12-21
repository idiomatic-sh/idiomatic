from ci.core.release.outbound.workflows.fixtures import contract
from ci.core.release.outbound.workflows.fixtures.fake import FakeWorkflows


def test_contract(tmp_path):
    contract.check(FakeWorkflows("200"))
