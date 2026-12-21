"""Cargo bench selection and parallel execution contracts."""

import json
import subprocess
from pathlib import Path
from threading import Barrier

import pytest
from ci.cli.main import main
from ci.core.performance.outbound.benches.adapters.cargo import adapter as test_benches
from ci.core.performance.outbound.benches.adapters.cargo import factory
from ci.core.performance.outbound.benches.fixtures import contract


@pytest.fixture(autouse=True)
def clear_scope(monkeypatch):
    monkeypatch.delenv("CI_PACKAGES", raising=False)


def artifact(executable, kind, test):
    return {
        "reason": "compiler-artifact",
        "executable": executable,
        "profile": {"test": test},
        "target": {"kind": [kind]},
        "manifest_path": f"workspace/{kind}/Cargo.toml",
    }


def build(args, stdout, messages, code=0, check=False):
    assert check is False
    assert args == ["cargo", "test", "--workspace", "--locked", "--benches", "--no-run", "--message-format=json"]
    assert stdout == subprocess.PIPE
    return subprocess.CompletedProcess(args, code, "\n".join(map(json.dumps, messages)).encode())


@pytest.mark.parametrize("status", [0, 37])
def test_runs_each_selected_executable_once_in_parallel(monkeypatch, status):
    bench = artifact("custom", "bench", False)
    messages = [
        artifact(None, "lib", True),
        artifact("ordinary", "bin", False),
        artifact("harness", "lib", True),
        bench,
        bench,
        {"reason": "build-finished", "success": True},
    ]
    ready = Barrier(2, timeout=5)
    calls = []

    def run(args, **kwargs):
        if args[0] == "cargo":
            return build(args, **kwargs, messages=messages)
        calls.append((args, kwargs))
        ready.wait()
        return subprocess.CompletedProcess(args, status if args[0] == "custom" else 0)

    monkeypatch.setattr(test_benches.os, "cpu_count", lambda: 2)
    monkeypatch.setattr(test_benches.subprocess, "run", run)
    assert main(["performance", "benches"]) == status
    assert sorted(calls) == [
        (["custom", "--test"], {"check": False, "cwd": Path("workspace/bench")}),
        (["harness", "--test"], {"check": False, "cwd": Path("workspace/lib")}),
    ]


def test_compile_failure_prints_diagnostic_and_never_runs_partial_build(monkeypatch, capsys):
    messages = [
        artifact("early", "bench", True),
        {"reason": "compiler-message", "message": {"rendered": "error: compilation failed\n"}},
    ]

    def compile_only(args, stdout, check):
        assert check is False
        result = build(args, stdout, messages, 101)
        result.stdout = b"build output\n" + result.stdout
        return result

    monkeypatch.setattr(subprocess, "run", compile_only)
    assert main(["performance", "benches"]) == 101
    assert capsys.readouterr() == ("build output\n", "error: compilation failed\n")


def test_empty_selection_fails(monkeypatch, capsys):
    monkeypatch.setattr(subprocess, "run", lambda args, stdout, check: build(args, stdout, [], check=check))
    assert main(["performance", "benches"]) == 1
    assert "no bench executables" in capsys.readouterr().err


def test_launch_error_returns_127_and_runs_queued_benches(monkeypatch, capsys):
    calls = []

    def run(args, **kwargs):
        if args[0] == "cargo":
            return build(args, **kwargs, messages=[artifact(name, "bench", False) for name in ("missing", "queued")])
        calls.append(args[0])
        if args[0] == "missing":
            raise FileNotFoundError("file not found")
        return subprocess.CompletedProcess(args, 0)

    monkeypatch.setattr(test_benches.os, "cpu_count", lambda: 1)
    monkeypatch.setattr(subprocess, "run", run)
    assert main(["performance", "benches"]) == 127
    assert calls == ["missing", "queued"]
    assert "Cannot launch missing: file not found" in capsys.readouterr().err


@pytest.mark.parametrize(("scope", "status"), [("cli", 0), ("css", 0), ("css", 1), ("cli,css", 0)])
def test_scoped_benches_skip_only_when_none_declared(monkeypatch, capsys, scope, status):
    metadata = {
        "workspace_members": ["cli", "css"],
        "packages": [
            {"id": "cli", "name": "demo", "manifest_path": "cli/Cargo.toml", "targets": [{"kind": ["bin"]}]},
            {"id": "css", "name": "demo-css", "manifest_path": "css/Cargo.toml", "targets": [{"kind": ["bench"]}]},
        ],
    }
    calls = []

    def run(args, **kwargs):
        calls.append(args)
        if args[0] == "cargo":
            message = b"" if status else json.dumps(artifact("provider", "bench", False)).encode()
            return subprocess.CompletedProcess(args, 0, message)
        return subprocess.CompletedProcess(args, 0)

    monkeypatch.setenv("CI_PACKAGES", scope)
    monkeypatch.setattr(subprocess, "check_output", lambda command: json.dumps(metadata))
    monkeypatch.setattr(subprocess, "run", run)
    assert main(["performance", "benches"]) == status
    if scope == "cli":
        assert calls == []
        assert "No bench targets for CI_PACKAGES=cli" in capsys.readouterr().err
    else:
        assert calls[0] == [
            "cargo",
            "test",
            "-p",
            "demo-css",
            "--locked",
            "--benches",
            "--no-run",
            "--message-format=json",
        ]
        assert calls[1:] == ([] if status else [["provider", "--test"]])


def test_contract(monkeypatch):
    monkeypatch.setattr(subprocess, "run", lambda args, **_: subprocess.CompletedProcess(args, 37, b""))
    contract.check(factory.new())
