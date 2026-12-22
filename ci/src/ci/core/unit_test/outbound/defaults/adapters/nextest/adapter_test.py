import subprocess

from ...fixtures import contract
from . import factory


def test_invocation_and_exit_status(monkeypatch):
    calls = []

    def run(command, **kwargs):
        calls.append(command)
        return subprocess.CompletedProcess(command, 37)

    monkeypatch.setattr(subprocess, "run", run)
    contract.check(factory.new())
    assert calls == [["cargo", "nextest", "run", "-p", "demo", "--locked", "--failure-output", "immediate-final"]]
