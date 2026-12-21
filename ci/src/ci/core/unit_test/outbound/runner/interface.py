from typing import Protocol

from .types import Outcome, Selection


class RunnerOutboundPort(Protocol):
    def command(self, selection: Selection | None, extra: tuple[str, ...]) -> tuple[str, ...]:
        """Prepare the command for a dry run or execution."""
        ...

    def run(self, command: tuple[str, ...], report: bool) -> Outcome:
        """Execute the prepared command once, capturing an optional report."""
        ...
