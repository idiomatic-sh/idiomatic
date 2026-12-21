from __future__ import annotations

import shutil
import subprocess
import sys
from pathlib import Path

from ci.core.acceptance_test.domain.requests.types import Scenarios
from ci.kernel.packages.adapters.cargo.adapter import package_args
from ci.kernel.packages.types import PackagesResult

from ...errors import ScenariosError
from ...interface import ScenariosOutboundPort


def run_bdd(args: list[str]) -> int:
    """Keep the BDD logs and status available even after a failing scenario."""
    output = Path("target/checks/bdd")
    output.mkdir(parents=True, exist_ok=True)
    with (output / "stdout.log").open("w+b") as stdout, (output / "stderr.log").open("w+b") as stderr:
        command = ["cargo", "test", *args, "--locked", "--all-features", "--test", "bdd"]
        result = subprocess.run(command, check=False, stdout=stdout, stderr=stderr)
        stdout.seek(0)
        stderr.seek(0)
        shutil.copyfileobj(stdout, sys.stdout.buffer)
        shutil.copyfileobj(stderr, sys.stderr.buffer)
    (output / "status").write_text(f"{result.returncode}\n", encoding="utf-8")
    return result.returncode


class CargoAdapter(ScenariosOutboundPort):
    def run(self, request: Scenarios, packages: PackagesResult) -> int:
        try:
            return run_bdd(package_args(packages))
        except OSError as error:
            raise ScenariosError("Could not run scenarios") from error
