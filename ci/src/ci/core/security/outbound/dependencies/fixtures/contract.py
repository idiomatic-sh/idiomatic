from ci.core.security.domain.requests.types import Dependencies

from ..interface import DependenciesOutboundPort


def check(port: DependenciesOutboundPort) -> None:
    assert port.run(Dependencies()) == 37
