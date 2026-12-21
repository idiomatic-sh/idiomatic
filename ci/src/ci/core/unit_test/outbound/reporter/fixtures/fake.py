from dataclasses import dataclass, field

from ..interface import ReporterOutboundPort


@dataclass
class FakeReporter(ReporterOutboundPort):
    announcements: list = field(default_factory=list)
    reports: list = field(default_factory=list)

    def announce(self, selection, command, report):
        self.announcements.append((selection, command, report))

    def publish(self, report):
        self.reports.append(report)

    def empty_report(self):
        self.publish(b"empty")
