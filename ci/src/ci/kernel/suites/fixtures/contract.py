from ..interface import SuitesOutboundPort
from ..types import Suite, SuitesResult

GROUP = Suite("projects/demo", "lint", False, True, True, "origin/topic")
SHARD = Suite(".", "mutations/cli", True, False, False, None)


def assert_contract(port: SuitesOutboundPort) -> None:
    assert port.run(GROUP) == SuitesResult(0)
    assert port.run(SHARD) == SuitesResult(17)
