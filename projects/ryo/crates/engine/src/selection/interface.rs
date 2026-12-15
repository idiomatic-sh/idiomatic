//! Bind the selected engine component to its caller-supplied inputs.
//!
//! Import `selection::interface::SelectionServicePort` to select a product after
//! `factory::new` binds its inputs. Budget callers now select `.budget()`.
//! Use `.screen()` with `ScreenParts` and accept the resulting `ScreenServicePort`
//! where a worker previously named `ScreenService<Env>`. Select the content pass
//! with `.clauses()`. Configure `.witness_run()` with the row guard from `.probe()`
//! or another `ProbeServicePort`. A `screen::types::CostInputs` value supplies
//! the compactor, price policy and recorder for `.cost()`. `Count::from` maps each
//! `WitnessFamily` to its build 139 rank. Select `.compact()` for the engine's
//! reachable-instruction compaction and syntax metadata.
//!
//! Pass `ScanParts` to the same factory and select `.scan()` to bind the worker graph.
//! Accept `ScanServicePort` in place of the concrete scanner. Worker state stays
//! opaque and must be opened, used and closed through that contract.
//!
//! For cross-file queries, bind `ProjectSourceParts` once inside `PopulationParts`.
//! Select `.population()` to own the shared sources. Supply the
//! resulting `PopulationServicePort` or a replacement in `CrossFileParts` and
//! select `.cross_file()`. This replaces `ProjectPopulationFactory` and its
//! implicit builder selection.
//!
//! To migrate from `CompletenessService`, supply the worker kit in
//! `ryo_engine::completeness::types::CompletenessInputs` to `factory::new` and select
//! `.completeness()`. Move `run` and `operators` into `ryo_engine::CompletenessParts`
//! as `runner` and `operators`. Its `classifier` accepts the selected service or any
//! `CompletenessServicePort`. The catalog resolves operator names before classification.
//! The third parameter in `ScanParts::<E, _, _>` and `CrossFileParts::<E, _, _>`
//! is the classifier type.
//!
//! Pattern memoization, witness compilation and root finalization consume private
//! engine state. Their contracts are selectable inside the engine at its composition
//! root. Callers supply comparison, exact analysis and description policies through
//! `ScreenParts`. Use `.exact()` with `ExactInputs` for catalog-backed analysis.
use crate::completeness::types::CompletenessInputs;
use crate::cross_file::interface::{CrossFileServicePort, RuleBudgetServicePort};
use crate::cross_file::service::{CrossFileEnv, CrossFileParts};
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::interface::ScanServicePort;
use crate::scan::service::ScanEnv;
use crate::screen::concepts::compact::interface::CompactServicePort;
use crate::screen::concepts::cost::interface::CostServicePort;
use crate::screen::interface::ScreenServicePort;
use crate::screen::types::{CostInputs, ExactInputs, ScreenParts};
use crate::selection::types::{ScanParts, ScreeningPassInputs, WitnessRunInputs};
use crate::{
    ClausesServicePort, ExactServicePort, PopulationParts, PopulationServicePort, ProbeServicePort,
    ProjectPopulation, ProjectSourceParts, WitnessFamily, WitnessRunServicePort,
};
use instrumentation::Instruments;
use ryo_language::{LanguagePort, SymbolTable};
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_operators::{CompareServicePort, OperatorCatalog};
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::description::interface::Description;
use ryo_relations::form::interface::FormSessionsServicePort;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;

/// A typed, single-use engine construction. Only products matching these inputs can be selected.
pub trait SelectionServicePort {
    /// Dependencies supplied to the constructor.
    type Inputs;
    /// Classify incomplete inputs for a resolved operator name.
    fn completeness<I>(self) -> impl CompletenessServicePort + Send + Sync
    where
        I: Instruments,
        Self::Inputs: Into<CompletenessInputs<I>>;
    /// Bind project table construction to the selected sources and shared catalog.
    fn population<L, F, Cat, Desc, Sym, I, P, D>(
        self,
    ) -> impl PopulationServicePort<
        Instruments = I,
        Sources = ProjectSourceParts<L, F, Cat, Sym, I, D>,
        Population = ProjectPopulation<F, I, Sym, P, D>,
    > + Send
    + Sync
    where
        L: LanguagePort<Instruments = I>,
        F: StoreFactory + Send + Sync,
        Cat: Catalog + Send + Sync,
        Desc: Description + Send + Sync,
        Sym: SymbolTable + Send + Sync,
        P: FormSessionsServicePort + Send + Sync + Clone,
        D: InternServicePort<Instruments = I>,
        I: Instruments + Clone,
        Self::Inputs: Into<PopulationParts<L, F, Cat, Desc, Sym, I, P, D>>;
    /// Bind the prepared population service and selected cross-file policies.
    fn cross_file<E, Population, Policy>(
        self,
    ) -> impl CrossFileServicePort<
        Store = <E::Stores as StoreFactory>::Store,
        Stores = E::Stores,
        Host = E::Host,
        Instruments = E::Instruments,
        Dictionaries = E::Dictionaries,
        Symbols = E::Symbols,
        Projector = E::Projector,
    >
    where
        E: CrossFileEnv,
        Policy: CompletenessServicePort + Send + Sync,
        Population: PopulationServicePort<
                Sources = ProjectSourceParts<
                    E::Language,
                    E::Stores,
                    E::Catalog,
                    E::Symbols,
                    E::Instruments,
                    E::Dictionaries,
                >,
                Instruments = E::Instruments,
                Population = ProjectPopulation<
                    E::Stores,
                    E::Instruments,
                    E::Symbols,
                    E::Projector,
                    E::Dictionaries,
                >,
            > + Send
            + Sync,
        Self::Inputs: Into<CrossFileParts<E, Population, Policy>>;
    /// Assemble the per-file pass with the supplied screening and lookup policies.
    fn screening_pass<Sc, Sym, D, Tab, Lookup, Kit>(self) -> impl ScreeningPassServicePort<Kit>
    where
        Sc: ScreenServicePort,
        Sym: SymbolTable + Send + Sync,
        D: InternServicePort<Instruments = Kit>,
        Tab: TableServicePort,
        Lookup: TreeLookupServicePort,
        Kit: Instruments,
        Self::Inputs: Into<ScreeningPassInputs<Sc, Sym, D, Tab, Lookup, Kit>>;
    /// Bind language readers, the selected screening pass and execution contracts once per request.
    #[must_use = "Use the selected scan for the request."]
    fn scan<E, Pass, Policy>(
        self,
    ) -> impl ScanServicePort<
        Instruments = E::Instruments,
        Store = <E::Stores as StoreFactory>::Store,
        Host = E::Host,
        Project = E::Project,
    >
    where
        E: ScanEnv,
        Policy: CompletenessServicePort + Send + Sync,
        Pass: ScreeningPassServicePort<E::Instruments>,
        Self::Inputs: Into<ScanParts<E, Pass, Policy>>;
    /// Select the unbounded budget with its own recorder.
    #[must_use = "use the selected budget component"]
    fn budget(self) -> impl RuleBudgetServicePort
    where
        Self::Inputs: Instruments;
    /// Select the compactor for reachable screen instructions.
    #[must_use = "use the selected compact component"]
    fn compact(self) -> impl CompactServicePort + Clone
    where
        Self::Inputs: Instruments;
    /// Select the price policy and its caller-supplied compactor.
    #[must_use = "use the selected cost component"]
    fn cost<C, P, I>(self) -> impl CostServicePort
    where
        Self::Inputs: Into<CostInputs<C, P, I>>,
        C: CompactServicePort,
        P: Fn(WitnessFamily) -> Count + Send + Sync,
        I: Instruments;
    /// Construct a screen from the selected preparation and execution policies.
    #[must_use = "use the selected screen component"]
    fn screen<P, D, C, W, M, A, R, I>(self) -> impl ScreenServicePort
    where
        Self::Inputs: Into<ScreenParts<P, D, C, W, M, A, R, I>>,
        P: CostServicePort,
        D: InternServicePort<Instruments = I>,
        C: ClausesServicePort,
        W: WitnessRunServicePort,
        M: CompareServicePort + Send + Sync + 'static,
        A: ExactServicePort + Send + Sync,
        R: Description + Send + Sync,
        I: Instruments;
    /// Bind content clauses to the supplied recorder.
    #[must_use = "use the selected clauses component"]
    fn clauses(self) -> impl ClausesServicePort
    where
        Self::Inputs: Instruments;
    /// Bind the pre-witness row guards.
    #[must_use = "use the selected probe component"]
    fn probe(self) -> impl ProbeServicePort
    where
        Self::Inputs: Instruments;
    /// Evaluate witnesses using the selected row guards and recorder.
    #[must_use = "use the selected evaluate component"]
    fn witness_run<G, I>(self) -> impl WitnessRunServicePort
    where
        Self::Inputs: Into<WitnessRunInputs<G, I>>,
        G: ProbeServicePort,
        I: Instruments;
    /// Certify only the projections supported by the selected catalogs.
    #[must_use = "use the exact analyzer during screen preparation"]
    fn exact<C, O, I>(self) -> impl ExactServicePort + Send + Sync
    where
        Self::Inputs: Into<ExactInputs<C, O, I>>,
        C: Catalog + Send + Sync,
        O: OperatorCatalog + Send + Sync,
        I: Instruments;
}
