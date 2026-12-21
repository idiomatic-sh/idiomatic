"""The `tags` step done through GitHub's API via `gh`."""

from __future__ import annotations

import json
import os
import subprocess
import typing

from ci.core.release.outbound.references.interface import ReferencesOutboundPort as Tags
from ci.kernel.products.domain.types import tag

if typing.TYPE_CHECKING:
    from ci.core.release.outbound.versions.interface import (
        VersionsOutboundPort as Manifest,
    )


class GithubAdapter(Tags):
    """`tags` through `gh`: resolves the release tag matching a commit via GitHub's matching-refs endpoint."""

    def __init__(self, manifest: Manifest, repository: str | None = None) -> None:
        self.manifest = manifest
        self.repository = repository

    def _repo(self) -> str:
        repo = self.repository or os.environ.get("GITHUB_REPOSITORY", "")
        if not repo:
            raise RuntimeError("GITHUB_REPOSITORY is not set")
        return repo

    def tag_for_commit(self, product: str, commit: str) -> str | None:
        repo = self._repo()
        version = self.manifest.version(product, commit)
        if version is None:
            return None
        expected = tag(product, version)
        endpoint = f"repos/{repo}/git/matching-refs/tags/{expected}"
        said = subprocess.run(
            ["gh", "api", endpoint],
            check=True,
            capture_output=True,
            text=True,
            encoding="utf-8",
        ).stdout
        refs = json.loads(said) if said.strip() else []
        for entry in refs:
            if entry["ref"] == f"refs/tags/{expected}" and entry["object"]["sha"] == commit:
                return expected
        return None
