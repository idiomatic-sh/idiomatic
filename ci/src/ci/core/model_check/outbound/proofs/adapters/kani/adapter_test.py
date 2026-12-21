"""Kani selection over Cargo metadata, without running a compiler."""

import json
import os
import subprocess

import pytest
from ci.cli.main import main
from ci.core.model_check.outbound.proofs.adapters.kani import factory
from ci.core.model_check.outbound.proofs.fixtures import contract


def member(package: str, **overrides) -> dict:
    target = {"name": "kani", "kind": ["test"], "src_path": f"{package}/tests/kani/main.rs"}
    return {
        "id": package,
        "name": f"demo-{package}",
        "manifest_path": f"{package}/Cargo.toml",
        "targets": [target | overrides],
    }


@pytest.mark.parametrize("status", [0, 42])
def test_runs_every_matching_member_and_keeps_failures(monkeypatch, capsys, status):
    monkeypatch.setenv("RUSTC_WRAPPER", "sccache")
    monkeypatch.setenv("CARGO_BUILD_RUSTC_WRAPPER", "sccache")
    monkeypatch.setenv("MODEL_CHECK_HOME", "~/model-check")
    metadata = {
        "workspace_members": ["core", "cli", "other", "bench", "values"],
        "packages": [
            member("core"),
            member("external"),
            member("cli", name="bdd"),
            member("other", src_path="other/tests/kani.rs"),
            member("bench", kind=["bench"]),
            member("values"),
        ],
    }
    calls = []
    summary = "Complete - 1 successfully verified harnesses, 0 failures, 1 total.\n"

    def run(command, **kwargs):
        calls.append(command)
        if command[1] == "metadata":
            return subprocess.CompletedProcess(command, 0, json.dumps(metadata))
        assert kwargs["env"] == {
            **os.environ,
            "RUSTC_WRAPPER": "",
            "CARGO_BUILD_RUSTC_WRAPPER": "",
            "KANI_HOME": os.path.expanduser("~/model-check"),
        }
        code = status if command[-1] == "demo-core" else 0
        return subprocess.CompletedProcess(command, code, "" if code else summary, f"Building {command[-1]}\n")

    monkeypatch.setattr(subprocess, "run", run)
    assert main(["model_check", "proofs"]) == status
    output = capsys.readouterr()
    assert summary in output.out
    assert "Building demo-core" in output.err
    assert calls == [
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        ["cargo", "kani", "--locked", "--test", "kani", "-p", "demo-core"],
        ["cargo", "kani", "--locked", "--test", "kani", "-p", "demo-values"],
    ]


@pytest.mark.parametrize("output", ["Complete - 0 successfully verified harnesses, 0 failures, 0 total.\n", ""])
def test_each_package_must_verify_at_least_one_harness(monkeypatch, capsys, output):
    metadata = {"workspace_members": ["core", "cli"], "packages": [member("core"), member("cli")]}

    def run(command, **kwargs):
        if command[1] == "metadata":
            return subprocess.CompletedProcess(command, 0, json.dumps(metadata))
        summary = output if command[-1] == "demo-core" else "Complete - 12 successfully verified harnesses\n"
        return subprocess.CompletedProcess(command, 0, summary, "")

    monkeypatch.setattr(subprocess, "run", run)
    assert main(["model_check", "proofs"]) == 1
    captured = capsys.readouterr()
    assert "demo-core verified no harnesses" in captured.err
    assert "demo-cli verified no harnesses" not in captured.err
    assert "Complete - 12" in captured.out


@pytest.mark.parametrize("status", [0, 101])
def test_missing_targets_and_failed_metadata_cannot_pass(monkeypatch, capsys, status):
    def run(command, **kwargs):
        assert command[1] == "metadata"
        return subprocess.CompletedProcess(
            command, status, '{"workspace_members":[],"packages":[]}' if not status else ""
        )

    monkeypatch.setattr(subprocess, "run", run)
    assert main(["model_check", "proofs"]) == (status or 1)
    if not status:
        assert "tests/kani/main.rs" in capsys.readouterr().err


def test_contract(monkeypatch):
    def run(command, **kwargs):
        if command[1] == "metadata":
            return subprocess.CompletedProcess(
                command, 0, json.dumps({"workspace_members": ["core"], "packages": [member("core")]})
            )
        return subprocess.CompletedProcess(command, 37, "", "failure")

    monkeypatch.setattr(subprocess, "run", run)
    contract.check(factory.new())
