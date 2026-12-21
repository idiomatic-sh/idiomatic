import shlex
import sys

from ...errors import ReporterError
from ...interface import ReporterOutboundPort
from ...types import Selection

EMPTY_JUNIT_XML = '<?xml version="1.0" encoding="UTF-8"?>\n<testsuites name="nextest-run" tests="0" skipped="0" failures="0" errors="0"/>\n'


class JunitAdapter(ReporterOutboundPort):
    def announce(self, selection: Selection, command: tuple[str, ...], report: bool) -> None:
        stream = sys.stderr if report else sys.stdout
        print(f"affected: {selection.reason}", file=stream)
        if selection.mode == "skip":
            print("affected: skipping tests", file=stream)
            return
        if selection.mode == "packages":
            print(f"affected: direct=[{', '.join(selection.direct)}]", file=stream)
            print(f"affected: affected=[{', '.join(selection.packages)}]", file=stream)
        print(f"affected: command={shlex.join(command)}", file=stream)

    def publish(self, report: bytes) -> None:
        try:
            sys.stdout.buffer.write(report)
            sys.stdout.buffer.flush()
        except OSError as exc:
            raise ReporterError("Could not publish test results") from exc

    def empty_report(self) -> None:
        self.publish(EMPTY_JUNIT_XML.encode())
