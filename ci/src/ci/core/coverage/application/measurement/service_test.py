from ci.core.coverage.application.measurement.service import Service
from ci.core.coverage.domain.requests.types import Measurement
from ci.core.coverage.outbound.measurement.fixtures.fake import FakeMeasurement
from ci.kernel.packages.fixtures.contract import assert_mandatory_selection
from ci.kernel.packages.fixtures.fake import FakePackages
from ci.kernel.packages.types import PackagesResult


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Measurement("demo")
    runner = FakeMeasurement(-15)
    service = Service(runner, FakePackages())
    assert service.execute(request) == -15
    assert runner.calls == [(request, PackagesResult(packages=("demo",)))]


def test_mandatory_selection_contract():
    assert_mandatory_selection(lambda provider, packages: Service(provider, packages).execute(Measurement("empty")))
