from ci.core.changed_scope.outbound.diff.fixtures import contract
from ci.core.changed_scope.outbound.diff.fixtures.fake import FakeDiff


def test_contract(tmp_path):
    contract.check(FakeDiff(("a",)), "branch", ("a",))
