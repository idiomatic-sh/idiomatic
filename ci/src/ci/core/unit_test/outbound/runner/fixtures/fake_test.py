from ..types import Outcome
from . import contract
from .fake import FakeRunner


def test_contract():
    contract.check(FakeRunner(Outcome(37, None)))
