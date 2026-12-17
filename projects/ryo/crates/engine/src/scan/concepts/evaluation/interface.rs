//! Bind worker state to a single file evaluation.
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::types::{FileAnswers, ScanResult};
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::ScanFile;
use instrumentation::Instruments;
use ryo_language::connection::concepts::facts::interface::FileFactsServicePort as FactAccess;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_operators::run::interface::RunServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// One policy bound to the edge's choice of worker and crossing sink.
pub trait EvaluationServicePort<S: Tables, I: Instruments>: Send + Sync {
    /// A short loan keeps the active file and sink on the same worker.
    type Session<'a, 's, L, H, X, Exec, P, O>: EvaluationSessionServicePort<S, I>
        + From<(
            &'a Self,
            &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
            &'a mut X,
            (&'a [P], &'a O),
        )>
    where
        Self: 'a,
        S: 'a,
        I: 'a,
        's: 'a,
        L: Locate + 'a,
        H: 's,
        X: CrossFileSinkServicePort<S, I> + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        Exec: RunServicePort<S> + 'a;
}

/// Execute only with the file facts available at this call.
pub trait EvaluationSessionServicePort<S: Tables, I: Instruments> {
    /// Record the findings in enabled binding order.
    fn evaluate_file_body<F: FactAccess>(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        lent: Option<LentFile<'_, F>>,
        findings: &mut FileAnswers<S>,
    ) -> ScanResult;
}
