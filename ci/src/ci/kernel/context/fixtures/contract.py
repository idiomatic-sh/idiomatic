from ..domain.types import Revision
from ..interface import ContextOutboundPort
from ..types import ContextResult


def assert_contract(port: ContextOutboundPort) -> None:
    assert port.read() == ContextResult(Revision("main", "refs/heads/topic"), "event.json", "outputs")
