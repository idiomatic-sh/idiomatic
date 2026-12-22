import subprocess

from ci.kernel.packages.adapters.cargo.adapter import package_args
from ci.kernel.packages.types import PackagesResult

from ...errors import DefaultsError
from ...interface import DefaultsOutboundPort
from ...types import Defaults


class NextestAdapter(DefaultsOutboundPort):
    def run(self, request: Defaults, packages: PackagesResult) -> int:
        try:
            return subprocess.run(
                [
                    "cargo",
                    "nextest",
                    "run",
                    *package_args(packages),
                    "--locked",
                    "--failure-output",
                    "immediate-final",
                ],
                check=False,
            ).returncode
        except OSError as exc:
            raise DefaultsError("Could not launch the default test suite") from exc
