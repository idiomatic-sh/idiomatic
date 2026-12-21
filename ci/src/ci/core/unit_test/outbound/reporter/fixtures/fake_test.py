from . import contract
from .fake import FakeReporter


def test_contract():
    fake = FakeReporter()
    contract.check(fake, lambda: fake.reports.pop(0) if fake.reports else b"", b"empty")
    assert fake.announcements[0][0].mode == "skip"
