import json
import subprocess
import sys
import tempfile
from pathlib import Path

from ...errors import RunnerError
from ...interface import RunnerOutboundPort
from ...types import Outcome, Selection


class NextestAdapter(RunnerOutboundPort):
    def command(self, selection: Selection | None, extra: tuple[str, ...]) -> tuple[str, ...]:
        prefix = ("cargo", "nextest", "run")
        if selection is None:
            return (*prefix, *extra)
        if selection.mode == "workspace":
            return (*prefix, "--workspace", "--locked", "--all-features", "--no-tests=fail", *extra)
        if selection.mode != "packages" or not selection.packages:
            raise ValueError("No selected packages to run")
        packages = tuple(arg for name in selection.packages for arg in ("-p", name))
        return (*prefix, "--locked", "--all-features", "--no-tests=pass", *packages, *extra)

    def run(self, command: tuple[str, ...], report: bool) -> Outcome:
        try:
            if report:
                return _with_report(command)
            return Outcome(subprocess.run(command, check=False).returncode, None)
        except OSError as exc:
            raise RunnerError("Could not run the workspace tests") from exc


def _with_report(command: tuple[str, ...]) -> Outcome:
    with tempfile.TemporaryDirectory(prefix="asymptote-nextest-") as tmp:
        root = Path(tmp)
        store = root / "store"
        cfg = root / "junit.toml"
        cfg.write_text(
            f'[store]\ndir = {json.dumps(str(store))}\n\n[profile.default.junit]\npath = "junit.xml"\n',
            encoding="utf-8",
        )
        split = command.index("--") if "--" in command else len(command)
        cmd = [*command[:split], "--tool-config-file", f"asymptote:{cfg}", *command[split:]]
        completed = subprocess.run(cmd, stdout=sys.stderr, check=False)
        xml = next((p for p in sorted(store.rglob("junit.xml")) if p.is_file() and p.stat().st_size > 0), None)
        return Outcome(completed.returncode, xml.read_bytes() if xml else None)
