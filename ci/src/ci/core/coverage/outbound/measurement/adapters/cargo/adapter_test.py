import subprocess

from ci.core.coverage.domain.requests.types import Measurement
from ci.core.coverage.outbound.measurement.adapters.cargo import factory
from ci.core.coverage.outbound.measurement.fixtures import contract
from ci.kernel.packages.types import PackagesResult


def test_invocation_and_exit_status(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    calls = []

    def run(command, **kwargs):
        calls.append(command)
        return subprocess.CompletedProcess(command, 37)

    monkeypatch.setattr(subprocess, "run", run)
    assert factory.new().run(Measurement("demo"), PackagesResult(packages=("demo",))) == 37
    assert calls == [["cargo", "llvm-cov", "nextest", "-p", "demo", "--all-features", "--locked"]]


def test_contract(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(subprocess, "run", lambda args, **_: subprocess.CompletedProcess(args, 37))
    contract.check(factory.new())
