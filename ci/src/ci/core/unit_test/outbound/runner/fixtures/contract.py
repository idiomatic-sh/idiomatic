from ..interface import RunnerOutboundPort
from ..types import Outcome, Selection


def check(port: RunnerOutboundPort):
    command = port.command(Selection("packages", ("demo",), ("demo",), "edit"), ("--fail-fast",))
    assert command[-2:] == ("demo", "--fail-fast")
    assert port.run(command, False) == Outcome(37, None)
