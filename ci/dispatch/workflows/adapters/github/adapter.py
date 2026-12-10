"""The `workflows` step done through GitHub Actions via `gh`."""

from __future__ import annotations

import json
import os
import subprocess
from datetime import datetime, timezone
from typing import TYPE_CHECKING

from ci.dispatch.workflows.interface import Workflows

if TYPE_CHECKING:
    from collections.abc import Mapping


class GithubWorkflows(Workflows):
    """`workflows` through `gh`: dispatches, locates and watches workflow_dispatch runs."""

    def __init__(self, repository: str | None = None) -> None:
        self.repository = repository

    def _repo(self) -> str:
        repo = self.repository or os.environ.get("GITHUB_REPOSITORY", "")
        if not repo:
            raise RuntimeError("GITHUB_REPOSITORY is not set")
        return repo

    def dispatch(self, workflow: str, ref: str, inputs: Mapping[str, str]) -> str:
        repo = self._repo()
        since = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        argv = ["gh", "workflow", "run", workflow, "--repo", repo, "--ref", ref]
        for key, value in inputs.items():
            argv += ["-f", f"{key}={value}"]
        subprocess.run(argv, check=True)
        return since

    def find_run(self, workflow: str, ref: str, since: str) -> str | None:
        repo = self._repo()
        said = subprocess.run(
            [
                "gh",
                "run",
                "list",
                "--repo",
                repo,
                "--workflow",
                workflow,
                "--event",
                "workflow_dispatch",
                "--branch",
                ref,
                "--json",
                "databaseId,headBranch,createdAt",
            ],
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout
        runs = json.loads(said) if said.strip() else []
        for entry in runs:
            if entry.get("headBranch") == ref and str(entry.get("createdAt", "")) >= since:
                database_id = entry.get("databaseId")
                if database_id is not None:
                    return str(database_id)
        return None

    def watch(self, run_id: str, interval: int) -> None:
        repo = self._repo()
        subprocess.run(
            ["gh", "run", "watch", run_id, "--repo", repo, "--interval", str(interval), "--exit-status"],
            check=True,
        )
