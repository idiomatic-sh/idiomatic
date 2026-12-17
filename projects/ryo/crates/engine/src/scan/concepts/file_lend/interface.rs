//! Per-language readers retained by a scan worker.
use ryo_operators::run::interface::RunServicePort;

use crate::host_tables::interface::HostTablesServicePort;
use crate::project_tables::interface::ProjectTablesServicePort;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::interface::CrossFileSinkServicePort;
use crate::scan::types::ScanFile;
use crate::scan::types::{FileAnswers, ScanResult};
use instrumentation::Instruments;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::typed_reader::interface::TypedReaderServicePort as TypedReader;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::locate::interface::LocateServicePort as Locate;

/// Worker behavior supplied to the scan factory.
pub trait FileLendServicePort<S: Tables, I: Instruments>: Send + Sync {
    /// Selected measurement policy of the file worker.
    fn instruments(&self) -> &I;
    /// Bind the evaluation state for an unclaimed or unreadable file.
    type Session<'a, 's, L, H, X, Exec, P, O>: From<(
            &'a Self,
            &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
            &'a mut X,
            (&'a [P], &'a O),
        )> + NoLendServicePort<S, I>
    where
        's: 'a,
        Self: 'a,
        S: 'a,
        I: 'a,
        L: Locate + 'a,
        H: HostTablesServicePort + 's,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        Exec: RunServicePort<S> + 'a;
    /// Bind the reader, evaluation state, and output before delivery.
    type Visit<'a, 's, L, H, X, Exec, R, P, O>: From<(
            &'a Self,
            &'a mut ScanScratch<'s, S, L, H, (), I, Exec>,
            &'a mut X,
            &'a mut R,
            (&'a [P], &'a O),
        )> + ReaderLendServicePort<S, I>
    where
        's: 'a,
        Self: 'a,
        S: 'a,
        I: 'a,
        L: Locate + 'a,
        H: HostTablesServicePort + 's,
        P: ProjectTablesServicePort<I> + 'a,
        O: FileProject + 'a,
        X: CrossFileSinkServicePort<S, I> + 'a,
        Exec: RunServicePort<S> + 'a,
        R: TypedReader + 'a;
}
/// Evaluate an unclaimed file using its host facts.
pub trait NoLendServicePort<S: Tables, I: Instruments> {
    /// Evaluate without opening a grammar.
    fn evaluate_no_lend(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<S>,
    ) -> ScanResult;
}
/// Process the claimed file with the bound reader.
pub trait ReaderLendServicePort<S: Tables, I: Instruments> {
    /// Visit one file, rejecting missing or duplicate deliveries.
    fn visit_with_reader(
        self,
        file: &ScanFile<'_>,
        demand: &FileDemand,
        findings: &mut FileAnswers<S>,
    ) -> ScanResult;
}
