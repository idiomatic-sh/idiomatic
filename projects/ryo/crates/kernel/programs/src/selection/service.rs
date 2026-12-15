//! Choose the configured program component.
use crate::load::interface::LoadServicePort;
use crate::selection::types::{BindParts, LoadParts, SnapshotParts};
use instrumentation::Instruments;
use ryo_operators::Prepare;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_relations::{catalog::interface::Catalog, terms::interface::Terms};
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_symbols::intern::interface::InternServicePort;

use crate::bind::interface::BindServicePort;
use crate::snapshot::interface::SnapshotServicePort;

use super::interface::SelectionServicePort;
/// A single set of dependencies, consumed by the chosen operation.
pub(super) struct SelectionService<T, K> {
    /// Named inputs supplied at the composition root.
    inputs: T,
    /// Recorder shared with the selected role.
    kit: K,
}
impl<T, K: Instruments> SelectionService<T, K> {
    /// Capture the selected graph without constructing any other services.
    pub(super) const fn new(inputs: T, kit: K) -> Self {
        Self { inputs, kit }
    }
}
impl<T, K: Instruments> SelectionServicePort<T> for SelectionService<T, K> {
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
        I: Instruments,
    {
        self.kit
            .measure(concat!(module_path!(), stringify!(::loader)).into(), || {
                self.inputs.into().assemble()
            })
    }
    /// Construct an owner for binding accepted rules to one language.
    fn binder<L, P, C, D, I>(self) -> impl BindServicePort
    where
        T: Into<BindParts<L, P, C, D, I>>,
        L: LowerServicePort,
        P: Prepare + Send,
        C: Catalog + Send + Sync,
        D: InternServicePort<Instruments = I>,
        I: Instruments,
    {
        self.kit
            .measure(concat!(module_path!(), stringify!(::binder)).into(), || {
                self.inputs.into().assemble()
            })
    }
    /// Use the same plan codec when writing and restoring program snapshots.
    fn snapshots<P, D, I>(self) -> impl SnapshotServicePort<Instruments = I> + Send + Sync + Clone
    where
        T: Into<SnapshotParts<P, D, I>>,
        P: ryo_operators::SnapshotServicePort + Clone + Send + Sync,
        D: InternServicePort,
        I: Instruments,
    {
        self.kit.measure(
            concat!(module_path!(), stringify!(::snapshots)).into(),
            || self.inputs.into().assemble(),
        )
    }
}
