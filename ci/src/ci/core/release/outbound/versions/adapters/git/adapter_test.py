"""What the git adapter of `manifest` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

import subprocess
from pathlib import Path

from ci.core.release.outbound.versions.adapters.git import factory as versions_factory
from ci.core.release.outbound.versions.fixtures import contract


def test_the_version_is_the_workspace_s_at_the_commit(monkeypatch) -> None:
    calls = []

    def run(argv, **kwargs):
        calls.append((argv, kwargs["cwd"]))
        return subprocess.CompletedProcess(
            argv, 0, '[workspace]\nmembers = ["cli"]\n\n[workspace.package]\nversion = "0.2.0"\n'
        )

    monkeypatch.setattr(subprocess, "run", run)
    contract.check(versions_factory.new(Path("/repo")))
    assert calls == [(["git", "show", "HEAD^:projects/ryo/Cargo.toml"], Path("/repo"))]


def test_a_commit_without_the_manifest_or_its_version_has_none(monkeypatch) -> None:
    monkeypatch.setattr(
        subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 128, "", "fatal: path does not exist")
    )
    assert versions_factory.new(Path("/repo")).version("ryo", "HEAD^") is None
    monkeypatch.setattr(
        subprocess, "run", lambda argv, **_: subprocess.CompletedProcess(argv, 0, '[workspace]\nmembers = ["cli"]\n')
    )
    assert versions_factory.new(Path("/repo")).version("ryo", "HEAD") is None


def test_standalone_crate_reads_package_version_from_its_directory(monkeypatch) -> None:
    calls = []

    def run(argv, **kwargs):
        calls.append((argv, kwargs["cwd"]))
        return subprocess.CompletedProcess(
            argv, 0, '[package]\nname = "idiomatic-instrumentation"\nversion = "0.1.1"\n'
        )

    monkeypatch.setattr(subprocess, "run", run)
    assert versions_factory.new(Path("/repo")).version("instrumentation", "HEAD") == "0.1.1"
    assert calls == [(["git", "show", "HEAD:tools/perf/instrumentation/interface/Cargo.toml"], Path("/repo"))]
