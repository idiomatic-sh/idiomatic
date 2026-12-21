from typing import Protocol

from .types import Selection


class ReporterOutboundPort(Protocol):
    def announce(self, selection: Selection, command: tuple[str, ...], report: bool) -> None:
        """Describe the plan without contaminating the machine-readable report."""
        ...

    def publish(self, report: bytes) -> None:
        """Publish report bytes verbatim."""
        ...

    def empty_report(self) -> None:
        """Emit a zero-test report after a dry run or explicit skip."""
        ...
