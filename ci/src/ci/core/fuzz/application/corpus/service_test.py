from ci.core.fuzz.application.corpus.service import Service
from ci.core.fuzz.domain.requests.types import Corpus, Outcome
from ci.core.fuzz.outbound.corpus.fixtures.fake import FakeCorpus


def test_injected_provider_receives_request_and_preserves_child_status():
    request = Corpus(30)
    runner = FakeCorpus(Outcome((0, -15, 42), ("first/slow-unit-5", "second/crash-1")))
    service = Service(runner)
    assert service.execute(request) == -15
    assert runner.requests == [request]
    assert runner.crashes == ["second/crash-1"]
