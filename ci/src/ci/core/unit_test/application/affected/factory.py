from ci.core.unit_test.outbound.diff.interface import DiffOutboundPort
from ci.core.unit_test.outbound.reporter.interface import ReporterOutboundPort
from ci.core.unit_test.outbound.runner.interface import RunnerOutboundPort
from ci.core.unit_test.outbound.workspace_metadata.interface import (
    WorkspaceMetadataOutboundPort,
)

from .interface import ServicePort
from .service import Service


def new(
    diff: DiffOutboundPort,
    workspace_metadata: WorkspaceMetadataOutboundPort,
    runner: RunnerOutboundPort,
    reporter: ReporterOutboundPort,
) -> ServicePort:
    return Service(diff, workspace_metadata, runner, reporter)
