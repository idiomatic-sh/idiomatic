//! Select which program graph to construct from caller-supplied components.
use instrumentation::Instruments;
use ryo_operators::prepare::concepts::{prefix_pattern_snapshot, prefix_snapshot, step_snapshot};
use ryo_operators::prepare::interface::PrepareServicePort as Prepare;
use ryo_operators::snapshot::interface::SnapshotServicePort;
use ryo_plan::lower::interface::LowerServicePort;
use ryo_programs::bind;
use ryo_programs::bind::concepts::binding_merge;
use ryo_programs::bind::concepts::classification;
use ryo_programs::bind::interface::BindServicePort;
use ryo_programs::load;
use ryo_programs::load::concepts::admission;
use ryo_programs::load::concepts::admission::interface::AdmissionServicePort;
use ryo_programs::load::concepts::assembly;
use ryo_programs::load::concepts::catalog_parse;
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::program_snapshot;
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::selection::interface::SelectionServicePort;
use ryo_relations::catalog::interface::CatalogServicePort as Catalog;
use ryo_relations::terms::interface::TermsServicePort as Terms;
use ryo_ryoql::parse::interface::ParseServicePort;
use ryo_symbols::intern::interface::InternServicePort;

// Explicit dependencies chosen for each program role.
/// Constructor inputs for the load service.
#[derive(Debug)]
pub(crate) struct LoadParts<R, L, P, V, C, D, I> {
    /// Rule parser.
    pub parse: R,
    /// Planner for rule lowering and merging.
    pub lower: L,
    /// Operator graph compiler.
    pub prepare: P,
    /// Term vocabulary.
    pub terms: V,
    /// Catalog of built-in relations.
    pub catalog: C,
    /// Dictionary operations.
    pub dictionaries: D,
    /// Recorder shared by the selected graph.
    pub instruments: I,
}
/// Constructor inputs for the bind service.
#[derive(Debug)]
pub(crate) struct BindParts<L, P, C, D, I> {
    /// Planner for rule lowering and merging.
    pub lower: L,
    /// Operator graph compiler.
    pub prepare: P,
    /// Catalog of built-in relations.
    pub catalog: C,
    /// Dictionary operations.
    pub dictionaries: D,
    /// Recorder shared by the selected graph.
    pub instruments: I,
}
/// Constructor inputs for the snapshot service.
#[derive(Debug)]
pub(crate) struct SnapshotParts<P, D, I> {
    /// Prepared plan codec.
    pub plan_codec: P,
    /// Dictionary operations.
    pub dictionaries: D,
    /// Recorder shared by the selected graph.
    pub instruments: I,
}

impl<R, L, P, V, C, D, I> AsRef<I> for LoadParts<R, L, P, V, C, D, I> {
    fn as_ref(&self) -> &I {
        &self.instruments
    }
}

impl<L, P, C, D, I> AsRef<I> for BindParts<L, P, C, D, I> {
    fn as_ref(&self) -> &I {
        &self.instruments
    }
}

impl<P, D, I> AsRef<I> for SnapshotParts<P, D, I> {
    fn as_ref(&self) -> &I {
        &self.instruments
    }
}

/// Assemble the selected load graph on the caller's recorder.
pub(crate) fn load<R, L, P, V, C, D, I>(
    inputs: LoadParts<R, L, P, V, C, D, I>,
) -> impl SelectionServicePort<Output: LoadServicePort>
where
    R: ParseServicePort,
    L: LowerServicePort,
    P: Prepare + Send,
    V: Terms + Send + Sync,
    C: Catalog + Send + Sync,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    load_with(admission::factory::new, inputs)
}
/// Construct the same graph with an explicit admission policy for stage verification.
pub(crate) fn load_with<A, R, L, P, V, C, D, I>(
    select: impl FnOnce(C, I) -> A,
    inputs: LoadParts<R, L, P, V, C, D, I>,
) -> impl SelectionServicePort<Output: LoadServicePort>
where
    A: AdmissionServicePort,
    R: ParseServicePort,
    L: LowerServicePort,
    P: Prepare + Send,
    V: Terms + Send + Sync,
    C: Catalog + Send + Sync,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    let kit = inputs.instruments.clone();
    ryo_programs::factory::new(kit, move || {
        let LoadParts {
            parse,
            lower,
            prepare,
            terms,
            catalog,
            dictionaries,
            instruments,
        } = inputs;
        let parser = catalog_parse::factory::new(parse, instruments.clone());
        let admission = select(catalog, instruments.clone());
        let assembly = assembly::factory::new(
            lower,
            ryo_operators::prepare::concepts::logical_program::factory::new(instruments.clone()),
            prepare,
            terms,
            dictionaries,
            admission,
            instruments.clone(),
        );
        load::factory::new(parser, assembly, instruments)
    })
}
/// Assemble the selected bind graph on the caller's recorder.
pub(crate) fn bind<L, P, C, D, I>(
    inputs: BindParts<L, P, C, D, I>,
) -> impl SelectionServicePort<Output: BindServicePort>
where
    L: LowerServicePort,
    P: Prepare + Send,
    C: Catalog + Send + Sync,
    D: InternServicePort<Instruments = I>,
    I: Instruments,
{
    let kit = inputs.instruments.clone();
    ryo_programs::factory::new(kit, move || {
        let BindParts {
            lower,
            prepare,
            catalog,
            dictionaries,
            instruments,
        } = inputs;
        let classifier =
            classification::factory::new(catalog, dictionaries.clone(), instruments.clone());
        let publisher = binding_merge::factory::new(instruments.clone());
        bind::factory::new(
            lower,
            ryo_operators::prepare::concepts::logical_program::factory::new(instruments.clone()),
            prepare,
            classifier,
            publisher,
            dictionaries,
            instruments,
        )
    })
}
/// Assemble the selected snapshot graph on the caller's recorder.
pub(crate) fn snapshot<P, D, I>(
    inputs: SnapshotParts<P, D, I>,
) -> impl SelectionServicePort<Output: ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone>
where
    P: SnapshotServicePort + Clone + Send + Sync,
    D: InternServicePort,
    I: Instruments,
{
    let kit = inputs.instruments.clone();
    ryo_programs::factory::new(kit, move || {
        let SnapshotParts {
            plan_codec: plans,
            dictionaries,
            instruments,
        } = inputs;
        program_snapshot::factory::new(plans, dictionaries, instruments)
    })
}

/// Construct dictionary operations backed by the selected history policy.
pub(crate) fn symbols<I>(kit: I) -> impl InternServicePort<Instruments = I>
where
    I: Instruments,
{
    ryo_symbols::factory::new(
        kit.clone(),
        ryo_symbols::lookup::factory::new(kit.clone(), ryo_symbols::history::factory::new(kit)),
    )
}

/// Select the codec and its step and prefix encoders independently of worker evaluation.
pub(crate) fn codec<I>(kit: I) -> impl SnapshotServicePort + Clone + Send + Sync
where
    I: Instruments,
{
    let steps = step_snapshot::factory::new(kit.clone());
    let patterns = prefix_pattern_snapshot::factory::new(kit.clone());
    let prefixes = prefix_snapshot::factory::new(steps.clone(), patterns, kit.clone());
    ryo_operators::snapshot::factory::new(steps, prefixes, kit)
}
