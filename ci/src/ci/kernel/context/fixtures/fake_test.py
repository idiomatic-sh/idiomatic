from ..domain.types import Revision
from ..types import ContextResult
from .contract import assert_contract
from .fake import FakeContext


def test_contract():
    assert_contract(FakeContext(ContextResult(Revision("main", "refs/heads/topic"), "event.json", "outputs")))
