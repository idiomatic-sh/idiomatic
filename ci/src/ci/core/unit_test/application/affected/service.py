from dataclasses import dataclass

from ci.core.unit_test.domain.requests.types import Affected
from ci.core.unit_test.domain.selection.service import select_targets
from ci.core.unit_test.domain.selection.types import Selection
from ci.core.unit_test.outbound.diff.interface import DiffOutboundPort
from ci.core.unit_test.outbound.reporter.interface import ReporterOutboundPort
from ci.core.unit_test.outbound.runner.interface import RunnerOutboundPort
from ci.core.unit_test.outbound.workspace_metadata.interface import (
    WorkspaceMetadataOutboundPort,
)


@dataclass(frozen=True, slots=True)
class Service:
    diff: DiffOutboundPort
    workspace_metadata: WorkspaceMetadataOutboundPort
    runner: RunnerOutboundPort
    reporter: ReporterOutboundPort

    def execute(self, request: Affected) -> int:
        selection = self._select(request)
        if selection.mode == "skip":
            self.reporter.announce(selection, (), request.report)
        else:
            command = self.runner.command(selection, request.extra)
            self.reporter.announce(selection, command, request.report)
            if not request.dry_run:
                outcome = self.runner.run(command, request.report)
                if outcome.report:
                    self.reporter.publish(outcome.report)
                return outcome.status

        if request.report:
            self.reporter.empty_report()
        return 0

    def _select(self, request: Affected) -> Selection:
        if request.all:
            return Selection("workspace", (), (), "all tests requested")
        changes = self.diff.changes(request.base, request.files)
        if not changes.paths:
            return Selection("skip", (), (), "no changes")
        return select_targets(
            self.workspace_metadata.read(),
            changes.root,
            changes.paths,
            explicit=request.files is not None,
            workspace_inputs=changes.workspace_inputs,
        )
