from ci.core.changed_scope.outbound.diff.interface import DiffOutboundPort


def check(port: DiffOutboundPort, base, expected):
    assert port.paths(base) == expected
