from ..interface import ResultsOutboundPort
from ..types import Outcome


def check(port: ResultsOutboundPort):
    assert port.run(("-q",)) == Outcome(1, b"<testsuites/>")
