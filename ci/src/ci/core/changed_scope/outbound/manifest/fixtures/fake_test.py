from ci.core.changed_scope.outbound.manifest.fixtures import contract
from ci.core.changed_scope.outbound.manifest.fixtures.fake import FakeManifest


def test_contract(tmp_path):
    contract.check(FakeManifest({"demo": {"lib"}}), "demo", {"lib"})
