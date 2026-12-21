from ci.core.changed_scope.outbound.suites.fixtures import contract
from ci.core.changed_scope.outbound.suites.fixtures.fake import FakeManifest


def test_contract(tmp_path):
    contract.check(FakeManifest({"demo": {"mutations"}}), "demo", "mutations", ("mutations/core", "mutations/cli"))
