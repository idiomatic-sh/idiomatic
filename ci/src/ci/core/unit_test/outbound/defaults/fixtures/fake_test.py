from . import contract
from .fake import FakeDefaults


def test_contract():
    contract.check(FakeDefaults(37))
