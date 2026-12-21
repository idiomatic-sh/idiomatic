import os
import subprocess

import pytest

from ...errors import SuitesError
from ...fixtures.contract import assert_contract
from . import factory


def test_contract(monkeypatch):
    calls = []

    def run(command, *, check, env):
        assert not check
        assert isinstance(env, dict)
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


def test_strips_ci_python_environment(monkeypatch):
    from ...fixtures.contract import GROUP

    seen = {}
    monkeypatch.setenv("VIRTUAL_ENV", "/repo/ci/.venv")
    monkeypatch.setenv("UV_NO_DEV", "1")
    monkeypatch.setenv("UV_RUN_RECURSION_DEPTH", "1")
    monkeypatch.setenv("PATH", f"/repo/ci/.venv/bin{os.pathsep}/usr/bin")

    def run(command, *, check, env):
        seen.update(env)
        return subprocess.CompletedProcess(command, 0)

    monkeypatch.setattr(subprocess, "run", run)
    assert factory.new().run(GROUP).status == 0
    assert "VIRTUAL_ENV" not in seen
    assert "UV_NO_DEV" not in seen
    assert "UV_RUN_RECURSION_DEPTH" not in seen
    assert seen["PATH"] == "/usr/bin"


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

    def run(command, *, check, env):
        assert command[command.index("--groups") + 1] == group
        return subprocess.CompletedProcess(command, 19)

    monkeypatch.setattr(subprocess, "run", run)
    assert factory.new().run(replace(GROUP, selection=name)).status == 19
