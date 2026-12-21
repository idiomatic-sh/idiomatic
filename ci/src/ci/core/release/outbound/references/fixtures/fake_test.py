from ci.core.release.outbound.references.fixtures import contract
from ci.core.release.outbound.references.fixtures.fake import FakeTags


def test_contract(tmp_path):
    contract.check(FakeTags({("ryo", "2222222"): "idiomatic-sh-ryo-v0.2.0"}))
