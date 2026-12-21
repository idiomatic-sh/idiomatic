from typing import Protocol

from .types import Outcome


class ResultsOutboundPort(Protocol):
    def run(self, arguments: tuple[str, ...]) -> Outcome:
        """Run the local test suite, capturing its report and preserving the exit code."""
        ...
