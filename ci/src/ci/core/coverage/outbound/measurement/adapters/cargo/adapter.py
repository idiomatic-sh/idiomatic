from __future__ import annotations

import subprocess

from ci.core.coverage.domain.requests.types import Measurement
from ci.kernel.packages.adapters.cargo.adapter import package_args
from ci.kernel.packages.types import PackagesResult

from ...errors import MeasurementError
from ...interface import MeasurementOutboundPort


class CargoAdapter(MeasurementOutboundPort):
    def run(self, request: Measurement, packages: PackagesResult) -> int:
        try:
            return subprocess.run(
                ["cargo", "llvm-cov", "nextest", *package_args(packages), "--all-features", "--locked"], check=False
            ).returncode
        except OSError as error:
            raise MeasurementError("Could not run measurement") from error
