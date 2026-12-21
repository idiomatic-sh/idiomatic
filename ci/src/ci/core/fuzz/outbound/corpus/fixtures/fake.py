from dataclasses import dataclass, field

from ci.core.fuzz.domain.requests.types import Corpus

from ..interface import CorpusOutboundPort
from ..types import Outcome


@dataclass
class FakeCorpus(CorpusOutboundPort):
    outcome: Outcome
    requests: list[Corpus] = field(default_factory=list)
    crashes: list[str] = field(default_factory=list)

    def run(self, request: Corpus) -> Outcome:
        self.requests.append(request)
        return self.outcome

    def report_crash(self, path: str) -> None:
        self.crashes.append(path)
