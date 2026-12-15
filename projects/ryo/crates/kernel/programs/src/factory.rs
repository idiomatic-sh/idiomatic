//! Select which program graph to construct from caller-supplied components.
use crate::bind::concepts::{binding_merge, classification};
use crate::bind::interface::BindServicePort;
use crate::load::concepts::{admission, assembly, catalog_parse};
use crate::load::interface::LoadServicePort;
use crate::program_snapshot::interface::ProgramSnapshotServicePort;
use crate::selection::interface::SelectionServicePort;
use crate::selection::types::{BindParts, LoadParts, SnapshotParts};
use crate::{bind, load, program_snapshot, selection};
use instrumentation::Instruments;
use ryo_operators::{Prepare, SnapshotServicePort};
use ryo_plan::lower::interface::LowerServicePort;
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::terms::interface::Terms;
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_symbols::intern::interface::InternServicePort;

/// Bind caller-selected inputs before constructing one configured program component.
#[must_use = "construct the selected program component"]
pub fn new<T, I>(inputs: T) -> impl SelectionServicePort<T>
where
    T: AsRef<I>,
    I: Instruments,
{
    let kit = inputs.as_ref().clone();
    selection::factory::new(inputs, kit)
}
impl<R, L, P, V, C, D, I> LoadParts<R, L, P, V, C, D, I>
where
    R: ParseServicePort,
    L: LowerServicePort,
    P: Prepare + Send,
    V: Terms + Send + Sync,
    C: Catalog + Send + Sync,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    /// Assemble only the selected graph from the caller’s components.
    pub(crate) fn assemble(self) -> impl LoadServicePort {
        let LoadParts {
            parse,
            lower,
            prepare,
            terms,
            catalog,
            dictionaries,
            instruments,
        } = self;
        let parser = catalog_parse::factory::new(parse, instruments.clone());
        let admission = admission::factory::new(catalog, instruments.clone());
        let assembly = assembly::factory::new(
            lower,
            prepare,
            terms,
            dictionaries,
            admission,
            instruments.clone(),
        );
        load::factory::new(parser, assembly, instruments)
    }
}
impl<L, P, C, D, I> BindParts<L, P, C, D, I>
where
    L: LowerServicePort,
    P: Prepare + Send,
    C: Catalog + Send + Sync,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    /// Assemble only the selected graph from the caller’s components.
    pub(crate) fn assemble(self) -> impl BindServicePort {
        let BindParts {
            lower,
            prepare,
            catalog,
            dictionaries,
            instruments,
        } = self;
        let classifier =
            classification::factory::new(catalog, dictionaries.clone(), instruments.clone());
        let publisher = binding_merge::factory::new(instruments.clone());
        bind::factory::new(
            lower,
            prepare,
            classifier,
            publisher,
            dictionaries,
            instruments,
        )
    }
}
impl<P, D, I> SnapshotParts<P, D, I>
where
    P: SnapshotServicePort + Clone + Send + Sync,
    D: InternServicePort,
    I: Instruments,
{
    /// Assemble only the selected graph from the caller’s components.
    pub(crate) fn assemble(
        self,
    ) -> impl ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone {
        let SnapshotParts {
            plan_codec: plans,
            dictionaries,
            instruments,
        } = self;
        program_snapshot::factory::new(plans, dictionaries, instruments)
    }
}
