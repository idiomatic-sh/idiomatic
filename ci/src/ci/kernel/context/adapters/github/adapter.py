from collections.abc import Mapping
from dataclasses import dataclass

from ...domain.types import Revision
from ...interface import ContextOutboundPort
from ...types import ContextResult


@dataclass(frozen=True)
class GithubAdapter(ContextOutboundPort):
    environment: Mapping[str, str]

    def read(self) -> ContextResult:
        env = self.environment
        return ContextResult(
            Revision(env.get("GITHUB_BASE_REF", ""), env.get("GITHUB_REF", "")),
            env.get("GITHUB_EVENT_PATH", ""),
            env.get("GITHUB_OUTPUT", ""),
        )
