import subprocess

from ci.core.mutation_test.domain.requests.types import Campaign
from ci.core.mutation_test.outbound.campaign.adapters.cargo import factory
from ci.core.mutation_test.outbound.campaign.fixtures import contract


def test_invocation_and_exit_status(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    calls = []

    def run(command, **kwargs):
        calls.append(command)
        return subprocess.CompletedProcess(command, 37)

    monkeypatch.setattr(subprocess, "run", run)
    assert factory.new().run(Campaign(("demo",), "output", True, "1/2")) == 37
    assert calls == [
        [
            "cargo",
            "mutants",
            "--in-place",
            "--package",
            "demo",
            "--shard",
            "1/2",
            "--sharding",
            "round-robin",
            "--test-tool=nextest",
            "--timeout=60",
            "--build-timeout=300",
            "--cap-lints=true",
            "--cargo-arg=--locked",
            "--output",
            "output",
        ]
    ]


def test_contract(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(subprocess, "run", lambda args, **_: subprocess.CompletedProcess(args, 37))
    contract.check(factory.new())
