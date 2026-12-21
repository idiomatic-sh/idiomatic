from dataclasses import dataclass

from ci.core.fuzz.domain.requests.types import Corpus
from ci.core.fuzz.outbound.corpus.interface import CorpusOutboundPort


@dataclass(frozen=True, slots=True)
class Service:
    provider: CorpusOutboundPort

    def execute(self, request: Corpus) -> int:
        outcome = self.provider.run(request)
        for artifact in outcome.crashes():
            self.provider.report_crash(artifact)
        return outcome.verdict()
