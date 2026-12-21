from ci.core.release.outbound.workflows.adapters.github.adapter import GithubAdapter
from ci.core.release.outbound.workflows.interface import WorkflowsOutboundPort


def new(repository: str | None = None) -> WorkflowsOutboundPort:
    return GithubAdapter(repository)
