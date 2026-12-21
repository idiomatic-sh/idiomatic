import subprocess
import sys
import tempfile
from pathlib import Path

from ...errors import ResultsError
from ...interface import ResultsOutboundPort
from ...types import Outcome


class PytestAdapter(ResultsOutboundPort):
    def run(self, arguments: tuple[str, ...]) -> Outcome:
        with tempfile.TemporaryDirectory(prefix="asymptote-pytest-") as tmp:
            xml = Path(tmp) / "junit.xml"
            cmd = ["pytest", "-o", "junit_family=xunit1", f"--junitxml={xml}", *arguments]
            try:
                completed = subprocess.run(cmd, stdout=sys.stderr, check=False)
            except OSError as exc:
                raise ResultsError("Could not run the local suite") from exc
            return Outcome(completed.returncode, xml.read_bytes() if xml.is_file() else None)
