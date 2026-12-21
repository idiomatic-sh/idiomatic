from typing import Protocol

from ci.core.fuzz.domain.requests.types import Corpus

from .types import Outcome


class CorpusOutboundPort(Protocol):
    def run(self, request: Corpus) -> Outcome:
        """Collect process results and generated artifacts in target order."""
        ...

    def report_crash(self, path: str) -> None:
        """Report the saved reproducer to the operator."""
        ...
