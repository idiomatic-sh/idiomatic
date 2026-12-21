import pytest
from ci.core.performance.application.benches.service import Service
from ci.core.performance.domain.requests.types import Benches
from ci.core.performance.outbound.benches.fixtures.fake import FakeBenches
from ci.kernel.packages.types import PackagesResult


class Selection:
    def select(self, scope):
        assert scope.target == "bench" and scope.names == "demo"
        return PackagesResult(packages=("demo",))


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Benches("demo")
    runner = FakeBenches(-15)
    service = Service(runner, Selection())
    assert service.execute(request) == -15
    assert runner.calls == [(request, PackagesResult(packages=("demo",)))]


def test_empty_selection_skips_optional_target():
    class Empty:
        def select(self, scope):
            assert scope.target == "bench"
            return PackagesResult()

    class Provider:
        def run(self, *args):
            pytest.fail("must not launch an unscoped command")

    service = Service(Provider(), Empty())
    assert service.execute(Benches("demo")) == 0
