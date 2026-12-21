from ci.core.release.outbound.manifest.fixtures import contract
from ci.core.release.outbound.manifest.fixtures.fake import FakeManifest


def test_contract(tmp_path):
    contract.check(FakeManifest(), "alpha", "idiomatic-sh-alpha")
