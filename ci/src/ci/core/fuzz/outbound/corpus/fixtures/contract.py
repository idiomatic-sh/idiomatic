from ci.core.fuzz.domain.requests.types import Corpus

from ..interface import CorpusOutboundPort
from ..types import Outcome


def check(port: CorpusOutboundPort) -> None:
    assert port.run(Corpus(30)) == Outcome((37, 37), ("fuzz/artifacts/first/crash-1",))
    port.report_crash("fuzz/artifacts/first/crash-1")
