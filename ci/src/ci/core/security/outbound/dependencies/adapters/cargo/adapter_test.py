import subprocess

from ci.core.security.domain.requests.types import Dependencies
from ci.core.security.outbound.dependencies.adapters.cargo import factory
from ci.core.security.outbound.dependencies.fixtures import contract


def test_invocation_and_exit_status(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    calls = []

    def run(command, **kwargs):
        calls.append(command)
        return subprocess.CompletedProcess(command, 37)

    monkeypatch.setattr(subprocess, "run", run)
    assert factory.new().run(Dependencies()) == 37
    assert calls == [["cargo-deny", "check", "bans", "licenses", "sources"]]


def test_contract(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(subprocess, "run", lambda args, **_: subprocess.CompletedProcess(args, 37))
    contract.check(factory.new())
