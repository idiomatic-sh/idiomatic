"""What the github adapter of `verification` promises beside the port's contract, proven
without running the tool it wraps."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest
from ci.core.release.outbound.verification.adapters.github import (
    factory as verification_factory,
)
from ci.core.release.outbound.verification.fixtures import contract

SHA = "a" * 40
HEAD = "b" * 40
LINK = {
    "number": 17,
    "base": {"ref": "main", "repo": {"id": 1}},
    "head": {"sha": HEAD, "ref": "release-ryo", "repo": {"id": 1}},
}
PR = LINK | {"merged_at": "2026-12-01T00:00:00Z", "merge_commit_sha": SHA}
RUN = {
    "id": 42,
    "event": "pull_request",
    "head_sha": HEAD,
    "head_branch": "release-ryo",
    "pull_requests": [LINK],
    "conclusion": "success",
    "run_attempt": 2,
}
MANUAL = RUN | {"event": "workflow_dispatch", "head_sha": SHA, "head_branch": "main", "pull_requests": []}
STEP = {"name": 'Verified products ["ryo","asymptote"]', "conclusion": "success"}
GATE = {"name": "gate", "conclusion": "success", "steps": [STEP]}


def github(
    monkeypatch,
    *,
    runs=(RUN,),
    jobs=(GATE,),
    pulls=(PR,),
    manual=(),
    branch_runs=(),
    status="identical",
    repository=None,
):
    if repository is None:
        monkeypatch.delenv("GITHUB_REPOSITORY", raising=False)
    else:
        monkeypatch.setenv("GITHUB_REPOSITORY", repository)

    def run(argv, **kwargs):
        assert kwargs["check"] and kwargs["cwd"] == Path("/checkout")
        if argv[0] == "git":
            assert argv == ["git", "rev-parse", "--verify", "HEAD^{commit}"]
            return subprocess.CompletedProcess(argv, 0, SHA + "\n")
        base = "repos/" + (repository or "{owner}/{repo}") + "/"
        if argv == ["gh", "api", base + f"compare/{SHA}...main?per_page=1"]:
            return subprocess.CompletedProcess(argv, 0, json.dumps({"status": status}))
        assert argv[:4] == ["gh", "api", "--paginate", "--slurp"]
        checks = base + "actions/workflows/check.yml/runs"
        pages = {
            base + f"commits/{SHA}/pulls": [[], pulls],
            checks + f"?event=workflow_dispatch&head_sha={SHA}&status=success": [{"workflow_runs": manual}],
            checks + f"?event=workflow_dispatch&head_sha={HEAD}&status=success": [{"workflow_runs": branch_runs}],
            checks + f"?event=pull_request&head_sha={HEAD}&status=success": [{"workflow_runs": runs}],
            base + "actions/runs/42/attempts/2/jobs?per_page=100": [{"jobs": [{"name": "root"}]}, {"jobs": jobs}],
        }
        return subprocess.CompletedProcess(argv, 0, json.dumps(pages[argv[4]]))

    monkeypatch.setattr(subprocess, "run", run)
    return verification_factory.new(Path("/checkout"))


@pytest.mark.parametrize("repository", [None, "example/project"])
def test_tag_and_publish_read_the_same_successful_attempt(monkeypatch, repository):
    checks = github(monkeypatch, repository=repository)
    contract.check(checks)


def test_a_manual_main_gate_can_prove_the_exact_commit(monkeypatch):
    checks = github(monkeypatch, pulls=[], manual=[MANUAL])
    assert checks.products("HEAD", require_tip=True) == {"ryo", "asymptote"}


@pytest.mark.parametrize(
    "change", [{"event": "push"}, {"head_branch": "other"}, {"head_sha": HEAD}, {"conclusion": "failure"}]
)
def test_manual_evidence_must_be_the_exact_main_commit(monkeypatch, change):
    assert not github(monkeypatch, pulls=[], manual=[MANUAL | change]).products("HEAD")


@pytest.mark.parametrize("status", ["ahead", "behind", "diverged"])
def test_only_a_tag_retry_can_use_a_main_ancestor(monkeypatch, status):
    checks = github(monkeypatch, status=status)
    assert not checks.products("HEAD", require_tip=True)
    assert bool(checks.products("HEAD")) == (status == "ahead")


@pytest.mark.parametrize("change", [{"merged_at": None}, {"merge_commit_sha": HEAD}, {"base": {"ref": "other"}}])
def test_the_pr_must_have_merged_as_this_commit_on_main(monkeypatch, change):
    assert not github(monkeypatch, pulls=[PR | change]).products("HEAD")


def test_merged_pr_run_with_cleared_pull_requests_still_authorizes_release(monkeypatch):
    # GitHub clears workflow_run.pull_requests to [] after a PR merges.
    checks = github(monkeypatch, runs=[RUN | {"pull_requests": []}])
    assert checks.products("HEAD", require_tip=True) == {"ryo", "asymptote"}


@pytest.mark.parametrize(
    "change",
    [
        {"event": "push"},
        {"event": "workflow_dispatch"},
        {"head_sha": SHA},
        {"head_branch": "other"},
        {"conclusion": "failure"},
        {"conclusion": None},
        {"pull_requests": [LINK | {"number": 18}]},
        {"pull_requests": [LINK | {"base": {"ref": "stack"}}]},
        {"pull_requests": [LINK | {"head": {"sha": SHA}}]},
    ],
)
def test_other_runs_cannot_authorize_a_release(monkeypatch, change):
    assert not github(monkeypatch, runs=[RUN | change]).products("HEAD")


@pytest.mark.parametrize(
    "jobs",
    [
        [],
        [GATE | {"name": "other"}],
        [GATE | {"conclusion": "failure"}],
        [GATE | {"steps": []}],
        [GATE | {"steps": [STEP | {"conclusion": "skipped"}]}],
        [GATE | {"steps": [STEP | {"name": "Verified products []"}]}],
        [GATE | {"steps": [STEP | {"name": 'Lint products ["ryo"]'}]}],
    ],
)
def test_only_the_successful_gate_can_attest_to_products(monkeypatch, jobs):
    assert not github(monkeypatch, jobs=jobs).products("HEAD")


@pytest.mark.parametrize("value", ['"ryo"', "[1]", "broken"])
def test_invalid_evidence_fails_closed(monkeypatch, value):
    jobs = [GATE | {"steps": [STEP | {"name": "Verified products " + value}]}]
    with pytest.raises(ValueError):
        github(monkeypatch, jobs=jobs).products("HEAD")


@pytest.mark.parametrize(
    ("branch", "repo", "verified"),
    [
        ("release-ryo", {"id": 1}, True),
        ("other", {"id": 1}, False),
        ("release-ryo", {"id": 2}, False),
    ],
)
def test_workflow_dispatch_must_match_the_merged_branch_and_head(monkeypatch, branch, repo, verified):
    pr = PR | {"head": LINK["head"] | {"repo": repo}}
    run = MANUAL | {"head_branch": branch, "head_sha": HEAD}
    checks = github(monkeypatch, pulls=[pr], runs=[], branch_runs=[run])
    assert bool(checks.products("HEAD", require_tip=True)) == verified
