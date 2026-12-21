import pytest

from ..errors import MatrixError
from ..interface import MatrixOutboundPort


def check(port: MatrixOutboundPort, jobs, runner):
    assert port.jobs(("lint", "crate")) == jobs
    assert port.jobs(("cross-os",)) == ("check-cross-os", "check-cross-os-macos")
    rows = ({"architecture": "arm64", "group": "cpu-instructions"},)
    assert port.suites(rows)[0]["runner"] == runner
    assert rows[0]["architecture"] == "arm64"
    with pytest.raises(MatrixError):
        port.jobs(("unknown",))
    with pytest.raises(MatrixError):
        port.suites(({"architecture": "unknown"},))
