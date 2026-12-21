"""Read product verdicts from check.yml for a main commit or the PR that introduced it."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

from ci.core.release.outbound.verification.interface import (
    VerificationOutboundPort as Verification,
)

VERDICT = "Verified products "


def _verified_products(jobs: list[dict]) -> frozenset[str]:
    for job in jobs:
        if job["name"] != "gate" or job["conclusion"] != "success":
            continue
        for step in job.get("steps", []):
            if step["conclusion"] != "success" or not step["name"].startswith(VERDICT):
                continue
            products = json.loads(step["name"].removeprefix(VERDICT))
            if not isinstance(products, list) or not all(isinstance(name, str) for name in products):
                raise ValueError("invalid verified product list")
            return frozenset(products)
    return frozenset()


class GithubAdapter(Verification):
    """New tags require the main tip. Tag retries can use an older commit still on main."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def _api(self, endpoint: str, *, paginate: bool = False) -> list:
        repository = os.environ.get("GITHUB_REPOSITORY") or "{owner}/{repo}"
        options = ["--paginate", "--slurp"] if paginate else []
        response = subprocess.run(
            ["gh", "api", *options, f"repos/{repository}/{endpoint}"],
            cwd=self.root,
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        )
        result = json.loads(response.stdout)
        return result if paginate else [result]

    def _runs(self, sha: str, *, branch: str | None = None, number: int | None = None) -> set[str]:
        event = "workflow_dispatch" if number is None else "pull_request"
        endpoint = f"actions/workflows/check.yml/runs?event={event}&head_sha={sha}&status=success"
        matching = []
        for page in self._api(endpoint, paginate=True):
            for run in page["workflow_runs"]:
                if (run["event"], run["head_sha"], run["conclusion"]) != (event, sha, "success"):
                    continue
                if run.get("head_branch") != branch:
                    continue
                if number is not None:
                    # GitHub clears workflow_run.pull_requests to [] after a PR merges; enforce PR identity whenever populated.
                    linked = run.get("pull_requests") or []
                    if linked and not any(
                        pr["number"] == number and pr["base"]["ref"] == "main" and pr["head"]["sha"] == sha
                        for pr in linked
                    ):
                        continue
                matching.append(run)
        verified = set()
        for run in matching:
            jobs = f"actions/runs/{run['id']}/attempts/{run['run_attempt']}/jobs?per_page=100"
            for batch in self._api(jobs, paginate=True):
                verified.update(_verified_products(batch["jobs"]))
        return verified

    def products(self, revision: str, *, require_tip: bool = False) -> frozenset[str]:
        sha = subprocess.run(
            ["git", "rev-parse", "--verify", f"{revision}^{{commit}}"],
            cwd=self.root,
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout.strip()
        (comparison,) = self._api(f"compare/{sha}...main?per_page=1")
        allowed = {"identical"} if require_tip else {"identical", "ahead"}
        if comparison["status"] not in allowed:
            return frozenset()
        verified = self._runs(sha, branch="main")
        for page in self._api(f"commits/{sha}/pulls", paginate=True):
            for pr in page:
                if pr["merged_at"] and pr["merge_commit_sha"] == sha and pr["base"]["ref"] == "main":
                    head = pr["head"]
                    verified.update(self._runs(head["sha"], branch=head["ref"], number=pr["number"]))
                    # Accept manual check runs on a merged branch only when it belongs to this repository.
                    if head["repo"] and head["repo"]["id"] == pr["base"]["repo"]["id"]:
                        verified.update(self._runs(head["sha"], branch=head["ref"]))
        return frozenset(verified)
