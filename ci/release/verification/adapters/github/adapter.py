"""Read the successful gate's product selection from GitHub Actions."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

from ci.release.verification.interface import Verification
from ci.tag.use_case import Refused

VERDICT = "Verified products "


def _verified_products(jobs: list[dict], run_id: int | None) -> frozenset[str]:
    missing = "successful gate job"
    for job in jobs:
        if job["name"] != "gate" or job["conclusion"] != "success":
            continue
        missing = "successful 'Verified products' step"
        for step in job.get("steps", []):
            if step["conclusion"] != "success" or not step["name"].startswith(VERDICT):
                continue
            products = json.loads(step["name"].removeprefix(VERDICT))
            if not isinstance(products, list) or not all(isinstance(name, str) for name in products):
                raise ValueError("invalid verified product list")
            return frozenset(products)
    if run_id is not None:
        raise Refused(f"triggering check run {run_id} has no {missing}")
    return frozenset()


class GithubVerification(Verification):
    """Tagging is tied to its triggering check. A manual retry may use any green push at the same commit."""

    def __init__(self, root: Path) -> None:
        self.root = root

    def _list(self, endpoint: str, field: str) -> list[dict]:
        repository = os.environ.get("GITHUB_REPOSITORY") or "{owner}/{repo}"
        response = subprocess.run(
            ["gh", "api", "--paginate", "--slurp", f"repos/{repository}/actions/{endpoint}"],
            cwd=self.root, check=True, capture_output=True, text=True, encoding="utf-8",
        )
        return [item for page in json.loads(response.stdout) for item in page[field]]

    def products(self, revision: str, run_id: int | None = None) -> frozenset[str]:
        sha = subprocess.run(
            ["git", "rev-parse", "--verify", f"{revision}^{{commit}}"],
            cwd=self.root, check=True, capture_output=True, text=True, encoding="utf-8",
        ).stdout.strip()
        runs = self._list(f"workflows/check.yml/runs?event=push&branch=main&head_sha={sha}&status=success", "workflow_runs")
        verified = set()
        for run in runs:
            if run_id is not None and run["id"] != run_id:
                continue
            if (run["event"], run["head_branch"], run["head_sha"], run["conclusion"]) != ("push", "main", sha, "success"):
                continue
            jobs = self._list(f"runs/{run['id']}/attempts/{run['run_attempt']}/jobs?per_page=100", "jobs")
            products = _verified_products(jobs, run_id)
            if run_id is not None:
                return products
            verified.update(products)
        if run_id is not None:
            raise Refused(f"triggering check run {run_id} is missing from successful main pushes at {sha}")
        return frozenset(verified)
