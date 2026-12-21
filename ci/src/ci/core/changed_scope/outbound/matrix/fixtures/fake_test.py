from . import contract
from .fake import FakeMatrix


def test_contract():
    contract.check(FakeMatrix(), ("lint", "crate"), "local", {"settings"})
