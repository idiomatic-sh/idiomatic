"""What the GitHub adapter of `workflows` promises beside the port's contract, proven
without running `gh`."""

from __future__ import annotations

import json
import subprocess

from ci.dispatch.workflows.adapters.github.adapter import GithubWorkflows
from ci.dispatch.workflows.interface_test import conforms


def test_the_github_adapter_implements_the_port() -> None:
    """It is a `workflows` adapter."""
    conforms(GithubWorkflows)


def test_dispatch_find_and_watch_invoke_expected_gh_commands(monkeypatch) -> None:
    calls: list[list[str]] = []
    runs = [
        {"databaseId": 100, "headBranch": "idiomatic-sh-ryo-v0.2.0", "createdAt": "2026-12-01T00:00:00Z"},
        {"databaseId": 200, "headBranch": "idiomatic-sh-ryo-v0.2.0", "createdAt": "2026-12-10T12:05:00Z"},
    ]

    def fake_run(argv, **kwargs):
        calls.append(argv)
        stdout = json.dumps(runs) if argv[:3] == ["gh", "run", "list"] else ""
        return subprocess.CompletedProcess(argv, 0, stdout, "")

    monkeypatch.setattr(subprocess, "run", fake_run)
    adapter = GithubWorkflows("idiomatic-sh/idiomatic")
    since = adapter.dispatch("release.yml", "idiomatic-sh-ryo-v0.2.0", {"product": "ryo", "publish": "true"})
    assert since.endswith("Z")
    assert calls[0] == [
        "gh",
        "workflow",
        "run",
        "release.yml",
        "--repo",
        "idiomatic-sh/idiomatic",
        "--ref",
        "idiomatic-sh-ryo-v0.2.0",
        "-f",
        "product=ryo",
        "-f",
        "publish=true",
    ]
    assert adapter.find_run("release.yml", "idiomatic-sh-ryo-v0.2.0", "2026-12-10T12:00:00Z") == "200"
    assert adapter.find_run("release.yml", "idiomatic-sh-ryo-v0.2.0", "2026-12-10T13:00:00Z") is None
    adapter.watch("200", 60)
    assert calls[-1] == ["gh", "run", "watch", "200", "--repo", "idiomatic-sh/idiomatic", "--interval", "60", "--exit-status"]
