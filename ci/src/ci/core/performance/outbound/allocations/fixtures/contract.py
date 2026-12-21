from ci.core.performance.domain.requests.types import Allocations

from ..interface import AllocationsOutboundPort


def check(port: AllocationsOutboundPort) -> None:
    assert port.run(Allocations("MARKER", 5)) == 0
