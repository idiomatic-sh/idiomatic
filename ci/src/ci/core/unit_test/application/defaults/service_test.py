from ci.core.unit_test.domain.requests.types import Defaults
from ci.core.unit_test.outbound.defaults.fixtures.fake import FakeDefaults
from ci.kernel.packages.fixtures.contract import assert_mandatory_selection
from ci.kernel.packages.fixtures.fake import FakePackages
from ci.kernel.packages.types import PackagesResult

from .service import Service


def test_runs_mandatory_selection_once():
    provider = FakeDefaults(37)
    request = Defaults("demo")
    assert Service(provider, FakePackages()).execute(request) == 37
    assert provider.calls == [(request, PackagesResult(packages=("demo",)))]


def test_mandatory_selection_contract():
    assert_mandatory_selection(lambda provider, packages: Service(provider, packages).execute(Defaults("empty")))
