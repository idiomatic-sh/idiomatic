import pytest
from ci.core.acceptance_test.application.scenarios.service import Service
from ci.core.acceptance_test.domain.requests.types import Scenarios
from ci.core.acceptance_test.outbound.scenarios.fixtures.fake import FakeScenarios
from ci.kernel.packages.fixtures.fake import FakePackages
from ci.kernel.packages.types import PackagesResult


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Scenarios("demo")
    runner = FakeScenarios(-15)
    service = Service(runner, FakePackages())
    assert service.execute(request) == -15
    assert runner.calls == [(request, PackagesResult(packages=("demo",)))]


def test_empty_selection_skips_optional_target():
    class Empty:
        def select(self, scope):
            assert scope.target == "bdd"
            return PackagesResult()

    class Provider:
        def run(self, *args):
            pytest.fail("must not launch an unscoped command")

    service = Service(Provider(), Empty())
    assert service.execute(Scenarios("demo")) == 0
