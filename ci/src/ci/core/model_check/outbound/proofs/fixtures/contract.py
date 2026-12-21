from ci.core.model_check.domain.requests.types import Proofs

from ..interface import ProofsOutboundPort
from ..types import Evidence


def check(port: ProofsOutboundPort) -> None:
    assert port.subjects(Proofs()) == (0, ("demo-core",))
    assert port.verify("demo-core") == Evidence(37, False)
