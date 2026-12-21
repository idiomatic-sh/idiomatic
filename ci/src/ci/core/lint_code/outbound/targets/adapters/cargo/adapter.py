from __future__ import annotations

import subprocess

from ci.core.lint_code.domain.requests.types import Targets
from ci.kernel.packages.adapters.cargo.adapter import package_args
from ci.kernel.packages.types import PackagesResult

from ...errors import TargetsError
from ...interface import TargetsOutboundPort


class CargoAdapter(TargetsOutboundPort):
    def run(self, request: Targets, packages: PackagesResult) -> int:
        try:
            if request.mode == "features":
                return subprocess.run(
                    ["cargo", "hack", "check", *package_args(packages), "--each-feature", "--locked"], check=False
                ).returncode
            return subprocess.run(
                ["cargo", "check", *package_args(packages), "--all-targets", "--locked"], check=False
            ).returncode
        except OSError as error:
            raise TargetsError("Could not run targets") from error
