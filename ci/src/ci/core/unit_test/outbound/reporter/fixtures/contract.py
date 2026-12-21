from ..interface import ReporterOutboundPort
from ..types import Selection


def check(port: ReporterOutboundPort, output, empty):
    port.announce(Selection("skip", (), (), "unchanged"), (), True)
    assert output() == b""
    port.publish(b"<testsuites/>")
    assert output() == b"<testsuites/>"
    port.empty_report()
    assert output() == empty
