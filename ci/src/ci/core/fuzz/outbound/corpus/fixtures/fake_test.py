from ci.core.fuzz.domain.requests.types import Corpus

from ..types import Outcome
from . import contract
from .fake import FakeCorpus


def test_contract():
    port = FakeCorpus(Outcome((37, 37), ("fuzz/artifacts/first/crash-1",)))
    contract.check(port)
    assert port.requests == [Corpus(30)]
    assert port.crashes == ["fuzz/artifacts/first/crash-1"]
