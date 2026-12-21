from .contract import assert_contract
from .fake import FakePackages


def test_contract():
    assert_contract(FakePackages())
