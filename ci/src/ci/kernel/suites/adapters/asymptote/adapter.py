import subprocess

from ...errors import SuitesError
from ...interface import SuitesOutboundPort
from ...types import Suite, SuitesResult

GROUPS = {
    "documentation": "linux-check",
    "repository-verification": "repository,repository-check",
    "architecture-rules": "dylint",
    "diagnostics": "clippy",
    "diagnostics-all": "clippy-all",
    "feature-matrix": "hack",
}


def selector(request: Suite) -> str:
    if request.tool and request.selection.startswith("mutations/"):
        return "mutants/" + request.selection.removeprefix("mutations/")
    return GROUPS.get(request.selection, request.selection)


class AsymptoteAdapter(SuitesOutboundPort):
    def run(self, request: Suite) -> SuitesResult:
        command = ["asymptote", "check"]
        if request.hosted:
            command += ["--format", "github"]
        if request.timings:
            command += ["--timings=tree"]
        command += ["--root", request.root, "--tool" if request.tool else "--groups", selector(request)]
        if request.diff:
            command += ["--diff", request.diff]
        try:
            return SuitesResult(subprocess.run(command, check=False).returncode)
        except OSError as error:
            raise SuitesError("Unable to launch the verification suite") from error
