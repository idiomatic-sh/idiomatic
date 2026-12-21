from pathlib import Path

from ci.core.release.outbound.verification.adapters.github.adapter import GithubAdapter
from ci.core.release.outbound.verification.interface import VerificationOutboundPort


def new(root: Path) -> VerificationOutboundPort:
    return GithubAdapter(root)
