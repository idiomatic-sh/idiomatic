//! Bind worker state to a single file evaluation.
use crate::file_visit::types::{FileDemand, ScanScratch};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::rule_dispatch::interface::RuleDispatchServicePort;
use crate::scan::concepts::rule_eval::types::LentFileLoan;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::concepts::upfront_fill::interface::UpfrontFillServicePort;
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::{FileAnswers, ScanFile, ScanResult};
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_operators::run::interface::RunServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// One policy bound to the edge's choice of worker and crossing sink.
pub trait EvaluationServicePort<S, I>: Send + Sync
where
    S: Tables,
    I: Instruments,
{
    /// Two-pass per-file screening collaborator.
    type Pass: ScreeningPassServicePort<I>;
    /// Per-rule dispatch policy shared with file sessions.
    type Dispatch: RuleDispatchServicePort<S> + Send + Sync;
    /// Upfront file-relations policy shared with file sessions.
    type Upfront: UpfrontFillServicePort + Send + Sync;
    /// Borrows the selected screening-pass collaborator.
    fn pass(&self) -> &Self::Pass;
    /// Borrows the selected rule-dispatch collaborator.
    fn dispatch(&self) -> &Self::Dispatch;
    /// Borrows the selected upfront-fill collaborator.
    fn upfront(&self) -> &Self::Upfront;
    /// Measuring adapter shared across all file evaluations.
    fn instruments(&self) -> &I;

    /// A short loan keeps the active file, optional fact loan, and sink on the same worker.
    type Session<'a, 's, 'f, L, X, Exec, P, O, F>: EvaluationSessionServicePort<S::Answers>
        + From<(
            &'a Self,
            &'a mut ScanScratch<'s, S, L, (), I, Exec>,
            &'a mut X,
            &'a [P],
            &'a O,
            LentFileLoan<'f, F>,
        )>
    where
        Self: 'a,
        S: 'a,
        I: 'a,
        's: 'a,
        'f: 'a,
        L: Locate + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        Exec: RunServicePort<S> + 'a,
        F: FactAccess + 'f;
}

/// Execute one file evaluation over the bound worker session and fact loan.
pub trait EvaluationSessionServicePort<A> {
    /// Record the findings in enabled binding order.
    fn evaluate_file_body(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<A>,
    ) -> ScanResult;
}
