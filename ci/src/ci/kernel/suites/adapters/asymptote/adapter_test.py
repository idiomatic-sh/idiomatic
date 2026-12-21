import subprocess

import pytest

from ...errors import SuitesError
from ...fixtures.contract import assert_contract
from . import factory


def test_contract(monkeypatch):
    calls = []

    def run(command, *, check):
        assert not check
        calls.append(command)
        return subprocess.CompletedProcess(command, 17 if "--tool" in command else 0)

    monkeypatch.setattr(subprocess, "run", run)
    assert_contract(factory.new())
    assert calls == [
        [
            "asymptote",
            "check",
            "--format",
            "github",
            "--timings=tree",
            "--root",
            "projects/demo",
            "--groups",
            "lint",
            "--diff",
            "origin/topic",
        ],
        ["asymptote", "check", "--root", ".", "--tool", "mutants/cli"],
    ]


def test_launch_failure(monkeypatch):
    from ...fixtures.contract import GROUP

    def missing(*args, **kwargs):
        raise FileNotFoundError()

    monkeypatch.setattr(subprocess, "run", missing)
    with pytest.raises(SuitesError):
        factory.new().run(GROUP)


@pytest.mark.parametrize(
    ("name", "group"),
    [
        ("documentation", "linux-check"),
        ("repository-verification", "repository,repository-check"),
        ("architecture-rules", "dylint"),
        ("diagnostics", "clippy"),
        ("diagnostics-all", "clippy-all"),
        ("feature-matrix", "hack"),
    ],
)
def test_group_translation(monkeypatch, name, group):
    from dataclasses import replace

    from ...fixtures.contract import GROUP

    def run(command, *, check):
        assert command[command.index("--groups") + 1] == group
        return subprocess.CompletedProcess(command, 19)

    monkeypatch.setattr(subprocess, "run", run)
    assert factory.new().run(replace(GROUP, selection=name)).status == 19
