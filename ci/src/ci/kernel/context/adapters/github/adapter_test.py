from ...domain.types import Revision
from ...fixtures.contract import assert_contract
from ...types import ContextResult
from . import factory


def test_contract(monkeypatch):
    monkeypatch.setenv("GITHUB_BASE_REF", "main")
    monkeypatch.setenv("GITHUB_REF", "refs/heads/topic")
    monkeypatch.setenv("GITHUB_EVENT_PATH", "event.json")
    monkeypatch.setenv("GITHUB_OUTPUT", "outputs")
    assert_contract(factory.new())


def test_local_invocation(monkeypatch):
    for key in ("GITHUB_BASE_REF", "GITHUB_REF", "GITHUB_EVENT_PATH", "GITHUB_OUTPUT"):
        monkeypatch.delenv(key, raising=False)
    assert factory.new().read() == ContextResult(Revision("", ""), "", "")
