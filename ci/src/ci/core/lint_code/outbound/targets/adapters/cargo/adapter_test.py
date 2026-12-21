import subprocess

from ci.core.lint_code.domain.requests.types import Targets
from ci.core.lint_code.outbound.targets.adapters.cargo import factory
from ci.core.lint_code.outbound.targets.fixtures import contract
from ci.kernel.packages.types import PackagesResult


def test_invocation_and_exit_status(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    calls = []

    def run(command, **kwargs):
        calls.append(command)
        return subprocess.CompletedProcess(command, 37)

    monkeypatch.setattr(subprocess, "run", run)
    assert factory.new().run(Targets("features", "demo"), PackagesResult(packages=("demo",))) == 37
    assert calls == [["cargo", "hack", "check", "-p", "demo", "--each-feature", "--locked"]]


def test_contract(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(subprocess, "run", lambda args, **_: subprocess.CompletedProcess(args, 37))
    contract.check(factory.new())
