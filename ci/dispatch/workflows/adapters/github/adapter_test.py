"""What the GitHub adapter of `workflows` promises beside the port's contract, proven
without running `gh`."""

from __future__ import annotations

import json
import subprocess

import pytest

from ci.dispatch.workflows.adapters.github.adapter import GithubWorkflows
from ci.dispatch.workflows.interface_test import conforms


def test_the_github_adapter_implements_the_port() -> None:
    """It is a `workflows` adapter."""
    conforms(GithubWorkflows)


def test_dispatch_and_watch_use_the_exact_returned_run(monkeypatch) -> None:
    calls = []

    def fake_run(argv, **kwargs):
        calls.append((argv, kwargs))
        return subprocess.CompletedProcess(argv, 0, '{"workflow_run_id": 200}', "")

    monkeypatch.setattr(subprocess, "run", fake_run)
    adapter = GithubWorkflows("idiomatic-sh/idiomatic")
    run_id = adapter.dispatch("release.yml", "idiomatic-sh-ryo-v0.2.0", {"product": "ryo"})
    assert run_id == "200"
    argv, kwargs = calls[0]
    assert argv == [
        "gh", "api", "--method", "POST", "repos/idiomatic-sh/idiomatic/actions/workflows/release.yml/dispatches",
        "-H", "X-GitHub-Api-Version: 2026-03-10", "--input", "-",
    ]
    assert kwargs["check"] and json.loads(kwargs["input"]) == {
        "ref": "idiomatic-sh-ryo-v0.2.0", "inputs": {"product": "ryo"}, "return_run_details": True,
    }
    adapter.watch(run_id, 60)
    assert calls[1] == (["gh", "run", "watch", "200", "--repo", "idiomatic-sh/idiomatic", "--interval", "60", "--exit-status"], {"check": True})


@pytest.mark.parametrize("response", ["{}", '{"workflow_run_id": 0}', '{"workflow_run_id": true}'])
def test_missing_run_id_fails_closed(monkeypatch, response):
    monkeypatch.setattr(subprocess, "run", lambda argv, **kwargs: subprocess.CompletedProcess(argv, 0, response))
    with pytest.raises(RuntimeError, match="missing workflow run ID"):
        GithubWorkflows("org/repo").dispatch("release.yml", "tag", {"product": "ryo"})
