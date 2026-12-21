from ci.core.performance.domain.requests.types import Timings

from ..interface import TimingsOutboundPort


def check(port: TimingsOutboundPort) -> None:
    assert port.run(Timings("HEAD", None, "demo", None, None)) == 37
