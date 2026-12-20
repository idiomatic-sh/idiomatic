"""What the github adapter of `verification` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest

from ci.release.verification.adapters.github.adapter import GithubVerification
from ci.release.verification.interface_test import conforms


def test_the_github_adapter_implements_the_port() -> None:
    """It is a `verification` adapter."""
    conforms(GithubVerification)


SHA = "a" * 40
RUN = {"id": 42, "event": "push", "head_branch": "main", "head_sha": SHA, "conclusion": "success", "run_attempt": 2}
STEP = {"name": 'Verified products ["ryo","asymptote"]', "conclusion": "success"}
GATE = {"name": "gate", "conclusion": "success", "steps": [STEP]}


def github(monkeypatch, runs, jobs) -> GithubVerification:
    def run(argv, **kwargs):
        assert kwargs["check"] and kwargs["cwd"] == Path("/checkout")
        if argv[0] == "git":
            assert argv == ["git", "rev-parse", "--verify", "HEAD^{commit}"]
            return subprocess.CompletedProcess(argv, 0, SHA + "\n")
        assert argv[:4] == ["gh", "api", "--paginate", "--slurp"]
        base = "repos/{owner}/{repo}/actions/"
        if argv[4] == base + f"workflows/check.yml/runs?event=push&branch=main&head_sha={SHA}&status=success":
            pages = [{"workflow_runs": runs}]
        else:
            assert argv[4] == base + "runs/42/attempts/2/jobs?per_page=100"
            pages = [{"jobs": [{"name": "root"}]}, {"jobs": jobs}]
        return subprocess.CompletedProcess(argv, 0, json.dumps(pages))

    monkeypatch.setattr(subprocess, "run", run)
    return GithubVerification(Path("/checkout"))


def test_publish_retry_and_automatic_tagging_read_the_same_successful_attempt(monkeypatch):
    checks = github(monkeypatch, [RUN], [GATE])
    assert checks.products("HEAD") == checks.products("HEAD", 42) == {"ryo", "asymptote"}
    assert not checks.products("HEAD", 43)


@pytest.mark.parametrize("change", [
    {"event": "pull_request"}, {"event": "workflow_dispatch"}, {"head_branch": "other"},
    {"head_sha": "b" * 40}, {"conclusion": "failure"}, {"conclusion": None},
])
def test_other_runs_cannot_authorize_a_release(monkeypatch, change):
    assert not github(monkeypatch, [RUN | change], [GATE]).products("HEAD")


@pytest.mark.parametrize("jobs", [
    [], [GATE | {"name": "other"}], [GATE | {"conclusion": "failure"}],
    [GATE | {"steps": [STEP | {"conclusion": "skipped"}]}],
    [GATE | {"steps": [STEP | {"name": "Verified products []"}]}],
    [GATE | {"steps": [STEP | {"name": 'Lint products ["ryo"]'}]}],
])
def test_only_the_successful_gate_can_attest_to_products(monkeypatch, jobs):
    assert not github(monkeypatch, [RUN], jobs).products("HEAD")


def test_invalid_evidence_fails_closed(monkeypatch):
    jobs = [GATE | {"steps": [STEP | {"name": 'Verified products "ryo"'}]}]
    with pytest.raises(ValueError, match="invalid verified product list"):
        github(monkeypatch, [RUN], jobs).products("HEAD")
