from ..types import Outcome
from . import contract
from .fake import FakeResults


def test_contract():
    contract.check(FakeResults(Outcome(1, b"<testsuites/>")))
