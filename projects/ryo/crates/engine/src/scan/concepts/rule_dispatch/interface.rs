//! Dispatch rules against the selected file and worker.
use super::types::{RuleDispatchState, RuleLoopContext};
use crate::answers::types::AnswerPlace;
use crate::scan::concepts::crossing_origins::interface::CrossingOriginsServicePort;
use crate::scan::concepts::rule_eval::types::LentFileLoan;
use crate::scan::types::{EnabledRule, FileBytes, ScanCounters};
use crate::screen::types::Verdict;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::RunCounts;
use ryo_table::table::types::{ByteSpan, Count};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Resolve screening consistently for prefix activation, frame release, and dispatch.
pub trait RuleDispatchServicePort<S>
where
    S: Tables,
{
    /// Crossing registry and table coordination policy shared with file evaluation.
    type Origins: CrossingOriginsServicePort;
    /// Access the selected crossing origins policy.
    fn origins(&self) -> &Self::Origins;
    /// A missing verdict requires full evaluation.
    fn verdict(&self, verdicts: &[Verdict], index: Count) -> Verdict;
    /// Accumulate a worker group's step and node counters before a buffer reset.
    fn record_run_counts(&self, counts: RunCounts, counters: &mut ScanCounters);
    /// Lend the worker exclusively to one enabled rule.
    type Turn<'a, 'data, 'f, 'state, 'scan, F, Loc, Exec>: RuleTurnServicePort
        + From<(
            &'a Self,
            &'a RuleLoopContext<'data, S>,
            &'a mut LentFileLoan<'f, F>,
            &'a mut RuleDispatchState<'state, 'scan, S, Exec>,
            &'a mut Loc,
        )>
    where
        Self: 'a,
        'data: 'a,
        'state: 'a,
        'scan: 'state,
        'f: 'a,
        S: 'data + 'scan,
        F: FactAccess + 'f,
        Loc: FnMut(ByteSpan, FileBytes<'_>) -> AnswerPlace + 'a,
        Exec: RunServicePort<S> + 'state;
}

/// Dispatch one binding while the file worker is exclusively borrowed.
pub trait RuleTurnServicePort {
    /// Resolve, screen, and publish the outcome for this enabled rule.
    fn evaluate_enabled_rule(self, rule_idx: Count, enabled: &EnabledRule);
}
