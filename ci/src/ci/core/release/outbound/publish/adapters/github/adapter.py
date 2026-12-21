"""The `publish` step done for GitHub Releases via `gh`: computes `SHA256SUMS`, creates a draft release, uploads archives, and publishes."""

from __future__ import annotations

import hashlib
import os
import subprocess
from pathlib import Path

from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.publish.interface import PublishOutboundPort as Publish

CHECKSUMS = "SHA256SUMS"


def write_checksums(archives_dir: Path) -> Path:
    """Computes `SHA256SUMS` over every archive file in `archives_dir` (sorted by name) and returns the checksum file path."""
    files = sorted(path for path in archives_dir.iterdir() if path.is_file() and path.name != CHECKSUMS)
    if not files:
        raise RuntimeError(f"{archives_dir}: no archive files to checksum")
    lines = [f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n" for path in files]
    checksums = archives_dir / CHECKSUMS
    checksums.write_text("".join(lines), encoding="utf-8")
    return checksums


def head_commit(root: Path) -> str:
    """The current `HEAD` commit SHA in `root`."""
    return subprocess.run(
        ["git", "rev-parse", "HEAD"],
        cwd=root,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    ).stdout.strip()


class GithubAdapter(Publish):
    """`publish` for GitHub Releases: writes `SHA256SUMS` in dry-run and publish modes, and on publish creates a draft
    GitHub Release for each product tag, uploads all archives + `SHA256SUMS`, and marks the release published."""

    def __init__(self, root: Path) -> None:
        self.root = root
        self.done: dict[bool, set[str]] = {True: set(), False: set()}

    def publish(self, product: Product, artifact: Artifact, dry_run: bool) -> None:
        if not artifact.path.is_file():
            raise RuntimeError(f"{product.package}: missing archive {artifact.path}")
        archives_dir = artifact.path.parent
        tag = archives_dir.name
        if tag in self.done[dry_run]:
            return
        checksums = write_checksums(archives_dir)
        if dry_run:
            print(f"{tag}: wrote {checksums} (dry run)", flush=True)
            self.done[dry_run].add(tag)
            return
        if not os.environ.get("GH_TOKEN"):
            raise RuntimeError(f"{tag}: no GitHub token (GH_TOKEN) to create the GitHub Release")
        uploads = sorted(str(path) for path in archives_dir.iterdir() if path.is_file())
        target = head_commit(self.root)
        subprocess.run(
            ["gh", "release", "create", tag, "--draft", "--target", target, "--title", tag, "--generate-notes"],
            cwd=self.root,
            check=True,
        )
        subprocess.run(["gh", "release", "upload", tag, *uploads], cwd=self.root, check=True)
        subprocess.run(["gh", "release", "edit", tag, "--draft=false"], cwd=self.root, check=True)
        self.done[dry_run].add(tag)
