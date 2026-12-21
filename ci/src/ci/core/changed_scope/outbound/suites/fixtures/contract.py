from ci.core.changed_scope.outbound.suites.interface import SuitesOutboundPort


def check(port: SuitesOutboundPort, product, group, expected):
    assert group in port.groups(product)
    assert port.tools(product, group) == expected
    assert port.tools(product, "missing") == ()
