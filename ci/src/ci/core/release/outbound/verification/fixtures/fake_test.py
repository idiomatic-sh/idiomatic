from ci.core.release.outbound.verification.fixtures import contract
from ci.core.release.outbound.verification.fixtures.fake import FakeVerification


def test_contract(tmp_path):
    contract.check(FakeVerification())
