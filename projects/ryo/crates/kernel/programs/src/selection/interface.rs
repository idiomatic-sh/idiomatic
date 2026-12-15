//! Choose the configured program component.
use crate::bind::interface::BindServicePort;
use crate::load::interface::LoadServicePort;
use crate::program_snapshot::interface::ProgramSnapshotServicePort;
use crate::selection::types::{BindParts, LoadParts, SnapshotParts};
use instrumentation::Instruments;
use ryo_operators::{Prepare, SnapshotServicePort};
use ryo_plan::lower::interface::LowerServicePort;
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::terms::interface::Terms;
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_symbols::intern::interface::InternServicePort;

/// Construct one program component with an explicit set of collaborators.
pub trait SelectionServicePort<T> {
    /// Build the parser, admission and assembly pipeline.
    fn loader<R, L, P, V, C, D, I>(self) -> impl LoadServicePort
    where
        T: Into<LoadParts<R, L, P, V, C, D, I>>,
        R: ParseServicePort,
        L: LowerServicePort,
        P: Prepare + Send,
        V: Terms + Send + Sync,
        C: Catalog + Send + Sync,
        D: InternServicePort<Instruments = I>,
        I: Instruments;
    /// Construct an owner for binding accepted rules to one language.
    fn binder<L, P, C, D, I>(self) -> impl BindServicePort
    where
        T: Into<BindParts<L, P, C, D, I>>,
        L: LowerServicePort,
        P: Prepare + Send,
        C: Catalog + Send + Sync,
        D: InternServicePort<Instruments = I>,
        I: Instruments;
    /// Use the same plan codec when writing and restoring program snapshots.
    fn snapshots<P, D, I>(
        self,
    ) -> impl ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone
    where
        T: Into<SnapshotParts<P, D, I>>,
        P: SnapshotServicePort + Clone + Send + Sync,
        D: InternServicePort,
        I: Instruments;
}
