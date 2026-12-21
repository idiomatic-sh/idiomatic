import pytest

from ..errors import MatrixError
from ..interface import MatrixOutboundPort


def check(port: MatrixOutboundPort, jobs, runner, inputs):
    assert port.repository_inputs() == inputs
    assert port.jobs(("lint", "crate")) == jobs
    rows = ({"architecture": "arm64", "group": "cpu-instructions"},)
    assert port.suites(rows)[0]["runner"] == runner
    assert rows[0]["architecture"] == "arm64"
    with pytest.raises(MatrixError):
        port.jobs(("unknown",))
    with pytest.raises(MatrixError):
        port.suites(({"architecture": "unknown"},))
