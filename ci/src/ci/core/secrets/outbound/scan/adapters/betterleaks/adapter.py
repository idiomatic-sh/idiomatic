from __future__ import annotations

import subprocess
import sys

from ci.core.secrets.domain.requests.types import Scan

from ...errors import ScanError
from ...interface import ScanOutboundPort


class BetterleaksAdapter(ScanOutboundPort):
    def run(self, request: Scan) -> int:
        try:
            common = ["--no-allow-signatures", "--config", ".betterleaks.toml", "--redact", "--no-banner", "."]
            if request.history:
                result = subprocess.run(
                    ["git", "rev-parse", "--is-shallow-repository"], check=False, text=True, stdout=subprocess.PIPE
                )
                if result.returncode or result.stdout.strip() != "false":
                    print("Betterleaks needs full history", file=sys.stderr)
                    return 2
                return subprocess.run(
                    ["betterleaks", "git", "--revision", "HEAD", "--include", "merges,commit-messages", *common],
                    check=False,
                ).returncode
            return subprocess.run(["betterleaks", "filesystem", *common], check=False).returncode
        except OSError as error:
            raise ScanError("Could not run scan") from error
