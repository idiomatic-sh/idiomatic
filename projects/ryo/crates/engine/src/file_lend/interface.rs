//! Per-language readers retained by a scan worker.
use crate::file_visit::types::{FileDemand, ScanScratch};
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::{FileAnswers, ScanFile, ScanResult};
use instrumentation::Instruments;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::typed_reader::interface::TypedReaderServicePort as TypedReader;
use ryo_operators::run::interface::RunServicePort;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Worker behavior supplied to the scan factory.
pub trait FileLendServicePort<S: Tables, I: Instruments>: Send + Sync {
    /// Selected measurement policy of the file worker.
    fn instruments(&self) -> &I;
    /// Bind the evaluation state for an unclaimed or unreadable file.
    type Session<'a, 's, L, X, Exec, P, O>: From<(
            &'a Self,
            &'a mut ScanScratch<'s, S, L, (), I, Exec>,
            &'a mut X,
            &'a [P],
            &'a O,
        )> + NoLendServicePort<S::Answers>
    where
        's: 'a,
        Self: 'a,
        S: 'a,
        I: 'a,
        L: Locate + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        Exec: RunServicePort<S> + 'a;
    /// Bind the reader, evaluation state, and output before delivery.
    type Visit<'a, 's, L, X, Exec, R, P, O>: From<(
            &'a Self,
            &'a mut ScanScratch<'s, S, L, (), I, Exec>,
            &'a mut X,
            &'a mut R,
            &'a [P],
            &'a O,
        )> + ReaderLendServicePort<S::Answers>
    where
        's: 'a,
        Self: 'a,
        S: 'a,
        I: 'a,
        L: Locate + 'a,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        Exec: RunServicePort<S> + 'a,
        R: TypedReader + 'a;
}

/// Evaluate an unclaimed file using its host facts.
pub trait NoLendServicePort<A> {
    /// Evaluate without opening a grammar.
    fn evaluate_no_lend(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<A>,
    ) -> ScanResult;
}

/// Evaluate a file through its bound reader.
pub trait ReaderLendServicePort<A> {
    /// Deliver the file through its reader and evaluate the returned model.
    fn visit_with_reader(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<A>,
    ) -> ScanResult;
}
