import os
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


def child_environment(source: dict[str, str] | None = None) -> dict[str, str]:
    """Isolate product test suites from the CI runner's own Python/uv environment."""
    env = dict(os.environ if source is None else source)
    venv = env.pop("VIRTUAL_ENV", None)
    env.pop("UV_NO_DEV", None)
    env.pop("UV_RUN_RECURSION_DEPTH", None)
    if venv and "PATH" in env:
        prefix = os.path.normpath(venv)
        entries = env["PATH"].split(os.pathsep)
        env["PATH"] = os.pathsep.join(
            entry for entry in entries if not os.path.normpath(entry).startswith(prefix)
        )
    return env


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
            return SuitesResult(subprocess.run(command, check=False, env=child_environment()).returncode)
        except OSError as error:
            raise SuitesError("Unable to launch the verification suite") from error
