//! Evaluate an active file with or without a language loan.
use super::types::WorkerFile;
use crate::scan::concepts::crossing_origins::interface::ProjectTables;
use crate::scan::concepts::fact_access::interface::FactAccess;
use crate::scan::concepts::outcomes::types::ScanResult;
use crate::scan::concepts::rule_eval::types::LentFile;
use crate::scan::interface::CrossFileSink;
use instrumentation::Instruments;
use ryo_language::FileProject;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// A worker's screening, project population and rule evaluation strategy.
pub(crate) trait EvaluationServicePort<S: Tables, I: Instruments>: Send + Sync {
    /// Evaluate the file exactly once, consuming borrowed facts only while lent.
    fn evaluate_file_body<L, H, P, O, F>(
        &self,
        worker: WorkerFile<'_, '_, S, L, H, P, O, I, impl CrossFileSink<S, I>>,
        lent: Option<LentFile<'_, F>>,
    ) -> ScanResult
    where
        L: Locate,
        P: ProjectTables<I>,
        O: FileProject,
        F: FactAccess;
}
