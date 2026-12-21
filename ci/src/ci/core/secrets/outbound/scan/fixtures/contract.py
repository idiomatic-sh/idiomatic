from ci.core.secrets.domain.requests.types import Scan

from ..interface import ScanOutboundPort


def check(port: ScanOutboundPort) -> None:
    assert port.run(Scan(True)) == 37
