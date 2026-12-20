"""Cargo bench selection and parallel execution contracts."""

import json
import subprocess
from pathlib import Path
from threading import Barrier

import pytest

from ci.scripts.checks import test_benches


def artifact(executable, kind, test):
    return {
        "reason": "compiler-artifact",
        "executable": executable,
        "profile": {"test": test},
        "target": {"kind": [kind]},
        "manifest_path": f"workspace/{kind}/Cargo.toml",
    }


def build(args, stdout, messages, code=0):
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
    assert test_benches.main() == status
    assert sorted(calls) == [
        (["custom", "--test"], {"cwd": Path("workspace/bench")}),
        (["harness", "--test"], {"cwd": Path("workspace/lib")}),
    ]


def test_compile_failure_prints_diagnostic_and_never_runs_partial_build(monkeypatch, capsys):
    messages = [
        artifact("early", "bench", True),
        {"reason": "compiler-message", "message": {"rendered": "error: compilation failed\n"}},
    ]

    def compile_only(args, stdout):
        result = build(args, stdout, messages, 101)
        result.stdout = b"build output\n" + result.stdout
        return result

    monkeypatch.setattr(subprocess, "run", compile_only)
    assert test_benches.main() == 101
    assert capsys.readouterr() == ("build output\n", "error: compilation failed\n")


def test_empty_selection_fails(monkeypatch, capsys):
    monkeypatch.setattr(subprocess, "run", lambda args, stdout: build(args, stdout, []))
    assert test_benches.main() == 1
    assert "no bench executables" in capsys.readouterr().err
