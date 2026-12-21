import subprocess

from ci.core.acceptance_test.domain.requests.types import Scenarios
from ci.core.acceptance_test.outbound.scenarios.adapters.cargo import factory
from ci.core.acceptance_test.outbound.scenarios.fixtures import contract
from ci.kernel.packages.types import PackagesResult


def test_invocation_and_exit_status(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    calls = []

    def run(command, **kwargs):
        calls.append(command)
        return subprocess.CompletedProcess(command, 37)

    monkeypatch.setattr(subprocess, "run", run)
    assert factory.new().run(Scenarios("demo"), PackagesResult(packages=("demo",))) == 37
    assert calls == [["cargo", "test", "-p", "demo", "--locked", "--all-features", "--test", "bdd"]]


def test_contract(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(subprocess, "run", lambda args, **_: subprocess.CompletedProcess(args, 37))
    contract.check(factory.new())
