from ci.core.changed_scope.outbound.diff.adapters.git.adapter import GitAdapter
from ci.core.changed_scope.outbound.diff.interface import DiffOutboundPort
from ci.kernel.diff.interface import DiffOutboundPort as KernelDiff


def new(diff: KernelDiff) -> DiffOutboundPort:
    return GitAdapter(diff)
