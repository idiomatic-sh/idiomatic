//! The `check` use case's own helper: the runs the next report keeps.

use crate::outbound::check_store::types::KeptReport;
use asymptote_values::domain::judgement::types::Status;
use asymptote_values::domain::manifest::types::Tool;
use asymptote_values::domain::reports::service::{retained};
use asymptote_values::domain::reports::types::Scanned;
use asymptote_values::domain::violations::types::ToolId;

/// The runs the next report keeps: `scanned`, the completed runs of the configured tools not among `selected` that the
/// report before it held, so a check of some groups forgets nothing of the others.
pub(super) fn keeping(
    previous: &KeptReport,
    configured: &[Tool],
    selected: &[Tool],
    scanned: Vec<Scanned>,
) -> Vec<Scanned> {
    let ids = |tools: &[Tool]| {
        tools
            .iter()
            .map(|tool| tool.id.clone())
            .collect::<Vec<ToolId>>()
    };
    let mut kept = scanned;
    if let KeptReport::Kept(report) = previous {
        kept.extend(retained(&report.scanned, &ids(configured), &ids(selected)));
    }
    kept
}

/// The current scans as command answers, preserving captured failures independently of stored history.
pub(super) fn answered(
    scanned: &[Scanned],
) -> Vec<super::types::ToolRun> {
    scanned
        .iter()
        .map(|scan| super::types::ToolRun {
            failure_output: scan.failure_output.clone(),
            run: scan.run.clone(),
            reuse: super::types::Reuse::Ran,
        })
        .collect()
}
