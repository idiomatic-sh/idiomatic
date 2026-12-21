from ci.core.model_check.application.proofs.service import Service
from ci.core.model_check.domain.requests.types import Evidence, Proofs
from ci.core.model_check.outbound.proofs.fixtures.fake import FakeProofs


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Proofs()
    runner = FakeProofs((0, ("one", "two")), {"one": Evidence(-15, False), "two": Evidence(0, False)})
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.verified == ["one", "two"]


def test_an_empty_proof_set_cannot_pass():
    assert Evidence(0, False).verdict() == 1
    assert Evidence(0, True).verdict() == 0
    assert Evidence(42, True).verdict() == 42


def test_discovery_cannot_succeed_without_proofs():
    runner = FakeProofs((0, ()), {})
    assert Service(runner).execute(Proofs()) == 1
    assert runner.verified == []
