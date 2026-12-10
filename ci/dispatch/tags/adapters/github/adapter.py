"""The `tags` step done through GitHub's API via `gh`."""

from __future__ import annotations

import json
import os
import subprocess

from ci.dispatch.tags.interface import Tags


class GithubTags(Tags):
    """`tags` through `gh`: resolves the release tag matching a commit via GitHub's matching-refs endpoint."""

    def __init__(self, repository: str | None = None) -> None:
        self.repository = repository

    def _repo(self) -> str:
        repo = self.repository or os.environ.get("GITHUB_REPOSITORY", "")
        if not repo:
            raise RuntimeError("GITHUB_REPOSITORY is not set")
        return repo

    def tag_for_commit(self, product: str, commit: str) -> str | None:
        repo = self._repo()
        endpoint = f"repos/{repo}/git/matching-refs/tags/idiomatic-sh-{product}-v"
        said = subprocess.run(
            ["gh", "api", endpoint],
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout
        refs = json.loads(said) if said.strip() else []
        for entry in refs:
            if entry.get("object", {}).get("sha") == commit:
                ref = entry.get("ref", "")
                if ref.startswith("refs/tags/"):
                    return ref.removeprefix("refs/tags/")
        return None
