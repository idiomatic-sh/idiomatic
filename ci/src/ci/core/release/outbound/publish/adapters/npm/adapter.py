"""The `publish` step done through npm."""

from __future__ import annotations

import subprocess

from ci.core.release.domain.publish.types import Artifact, Product
from ci.core.release.outbound.publish.interface import PublishOutboundPort as Publish


def npm_publish(artifact: Artifact, dry_run: bool) -> list[str]:
    """npm's publish of one tarball: its dry run, or an upload with provenance through npm's
    trusted publishing (OIDC), which only a workflow the registry trusts can do. The dry run's
    `--force` skips only npm's look at the registry's versions, so a version already published
    passes, as the npm smoke test's does; npm still packs and reads the tarball."""
    mode = ["--dry-run", "--force"] if dry_run else ["--provenance"]
    return ["npm", "publish", "--access", "public", *mode, str(artifact.path)]


class NpmAdapter(Publish):
    """`publish` through npm."""

    def publish(self, product: Product, artifact: Artifact, dry_run: bool) -> None:
        subprocess.run(npm_publish(artifact, dry_run), cwd=artifact.path.parent, check=True)
