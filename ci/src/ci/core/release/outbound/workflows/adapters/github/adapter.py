"""The `workflows` step done through GitHub Actions via `gh`."""

from __future__ import annotations

import json
import os
import subprocess
from typing import TYPE_CHECKING

from ci.core.release.outbound.workflows.interface import (
    WorkflowsOutboundPort as Workflows,
)

if TYPE_CHECKING:
    from collections.abc import Mapping


class GithubAdapter(Workflows):
    """`workflows` through `gh`: dispatches and watches workflow_dispatch runs."""

    def __init__(self, repository: str | None = None) -> None:
        self.repository = repository

    def _repo(self) -> str:
        repo = self.repository or os.environ.get("GITHUB_REPOSITORY", "")
        if not repo:
            raise RuntimeError("GITHUB_REPOSITORY is not set")
        return repo

    def dispatch(self, ref: str, inputs: Mapping[str, str]) -> str:
        repo = self._repo()
        result = subprocess.run(
            [
                "gh",
                "api",
                "--method",
                "POST",
                f"repos/{repo}/actions/workflows/release.yml/dispatches",
                "-H",
                "X-GitHub-Api-Version: 2026-03-10",
                "--input",
                "-",
            ],
            input=json.dumps({"ref": ref, "inputs": dict(inputs), "return_run_details": True}),
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        )
        run_id = json.loads(result.stdout).get("workflow_run_id")
        if type(run_id) is not int or run_id <= 0:
            raise RuntimeError(f"missing workflow run ID for {ref}")
        return str(run_id)

    def watch(self, run_id: str) -> None:
        repo = self._repo()
        subprocess.run(
            ["gh", "run", "watch", run_id, "--repo", repo, "--interval", "60", "--exit-status"],
            check=True,
        )
