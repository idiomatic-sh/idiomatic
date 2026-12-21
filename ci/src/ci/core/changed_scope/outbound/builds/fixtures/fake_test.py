from ci.core.changed_scope.outbound.builds.fixtures import contract
from ci.core.changed_scope.outbound.builds.fixtures.fake import FakeBuilds


def test_contract(tmp_path):
    contract.check(FakeBuilds({"demo": {"lib"}}), "demo", {"lib"})
