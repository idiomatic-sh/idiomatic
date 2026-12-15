//! Bind the selected engine component to its caller-supplied inputs.

use crate::ProbeServicePort;
use crate::cross_file::concepts::{
    carry, evaluate, framing, joined, last_reader,
    population::{interface::PopulationFactory as _, service::PopulationParts},
    project_collect, readiness, repeats,
};
use crate::cross_file::interface::RuleBudgetServicePort;
use crate::cross_file::{
    interface::CrossFileServicePort,
    service::{CrossFileEnv, CrossFileParts},
};
use crate::scan::concepts::completeness::service::CompletenessService;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::interface::ScanServicePort;
use crate::scan::service::ScanEnv;
use crate::screen::concepts::compact::interface::CompactServicePort;
use crate::screen::concepts::cost::interface::CostServicePort;
use crate::screen::concepts::{clauses, compact, cost, probe, witness_run};
use crate::screen::interface::ScreenServicePort;
use crate::screen::types::CostInputs;
use crate::screen::types::ExactInputs;
use crate::screen::types::ScreenParts;
use crate::selection::types::ScanParts;
use crate::selection::types::ScreeningPassInputs;
use crate::selection::types::WitnessRunInputs;
use crate::{ClausesServicePort, ExactServicePort, WitnessFamily, WitnessRunServicePort};
use instrumentation::Instruments;
use ryo_operators::CompareServicePort;
use ryo_operators::OperatorCatalog;
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::description::interface::Description;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use std::sync::Arc;

use crate::selection::interface::SelectionServicePort;
/// Bind explicit inputs before selecting one engine operation.
#[must_use = "select the engine operation"]
pub fn new<T>(inputs: T) -> impl SelectionServicePort<Inputs = T> {
    SelectionService { inputs }
}

/// The supplied values, consumed once when selecting an engine product.
struct SelectionService<T> {
    /// All dependencies for the selected component.
    inputs: T,
}

impl<T> SelectionServicePort for SelectionService<T> {
    type Inputs = T;
    fn cross_file<E>(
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
        T: Into<CrossFileParts<E>>,
    {
        let parts: CrossFileParts<E> = self.inputs.into();
        let language = Arc::new(parts.language);
        let stores = Arc::new(parts.stores);
        let catalog = Arc::new(parts.catalog);
        let operators = Arc::new(parts.operators);
        let symbols = Arc::new(parts.symbols);
        let carry = carry::factory::new(parts.instruments.clone(), parts.dictionaries.clone());
        let population = parts.populations.create(PopulationParts {
            language: Arc::clone(&language),
            stores: Arc::clone(&stores),
            catalog: Arc::clone(&catalog),
            description: parts.description,
            symbols: Arc::clone(&symbols),
            projector: parts.projector,
            instruments: parts.instruments.clone(),
            dictionaries: parts.dictionaries.clone(),
        });
        let project_collect = project_collect::factory::new(
            language,
            Arc::clone(&catalog),
            symbols,
            parts.missing,
            parts.instruments.clone(),
            parts.dictionaries.clone(),
        );

        // The coordinator and shard evaluators own their framing state independently.
        let frame = || {
            framing::factory::new(
                Arc::clone(&catalog),
                joined::factory::new(
                    Arc::clone(&catalog),
                    parts.dictionaries.clone(),
                    parts.instruments.clone(),
                ),
                readiness::factory::new(Arc::clone(&catalog), Arc::clone(&operators)),
                last_reader::factory::new(parts.instruments.clone()),
                parts.dictionaries.clone(),
                parts.instruments.clone(),
            )
        };
        let framing = frame();
        let services = evaluate::types::EvaluationServices {
            stores: Arc::clone(&stores),
            framing: frame(),
            readiness: readiness::factory::new(Arc::clone(&catalog), Arc::clone(&operators)),
            last_reader: last_reader::factory::new(parts.instruments.clone()),
            repeats: repeats::factory::new(catalog, parts.instruments.clone()),
        };
        let completeness =
            CompletenessService::new(parts.run, evaluate::types::SharedOperators(operators));
        let evaluate = evaluate::factory::new(
            services,
            completeness,
            parts.locate,
            parts.budget,
            parts.instruments.clone(),
            parts.dictionaries.clone(),
            parts.trees,
        );
        let workers = crate::cross_file::types::CrossFileWorkers {
            carry,
            project_collect,
            framing,
            evaluate,
            last_reader: last_reader::factory::new(parts.instruments.clone()),
        };
        crate::cross_file::factory::new::<E, _, _, _, _, _>(
            stores,
            population,
            workers,
            parts.dictionaries,
            parts.spread,
            parts.instruments,
        )
    }
    fn screening_pass<Sc, Sym, D, Tab, Lookup, Kit>(self) -> impl ScreeningPassServicePort<Kit>
    where
        Sc: ScreenServicePort,
        Sym: ryo_language::SymbolTable + Send + Sync,
        D: ryo_symbols::intern::interface::InternServicePort<Instruments = Kit>,
        Tab: ryo_table::table::interface::TableServicePort,
        Lookup: ryo_tree::tree_lookup::interface::TreeLookupServicePort,
        Kit: Instruments,
        T: Into<ScreeningPassInputs<Sc, Sym, D, Tab, Lookup, Kit>>,
    {
        crate::scan::concepts::screening_pass::factory::new(self.inputs.into())
    }
    fn scan<E, Pass>(
        self,
    ) -> impl ScanServicePort<
        Instruments = E::Instruments,
        Store = <E::Stores as StoreFactory>::Store,
        Host = E::Host,
        Project = E::Project,
    >
    where
        E: ScanEnv,
        Pass: ScreeningPassServicePort<E::Instruments>,
        T: Into<ScanParts<E, Pass>>,
    {
        crate::scan::factory::new(self.inputs.into())
    }
    fn budget(self) -> impl RuleBudgetServicePort
    where
        T: Instruments,
    {
        crate::rule_budget::factory::new(self.inputs)
    }
    fn compact(self) -> impl CompactServicePort + Clone
    where
        T: Instruments,
    {
        compact::factory::new(self.inputs)
    }
    fn cost<C, P, I>(self) -> impl CostServicePort
    where
        T: Into<CostInputs<C, P, I>>,
        C: CompactServicePort,
        P: Fn(WitnessFamily) -> Count + Send + Sync,
        I: Instruments,
    {
        let CostInputs {
            compactor,
            price,
            instruments,
        } = self.inputs.into();
        cost::factory::new(compactor, price, instruments)
    }
    fn screen<P, D, C, W, M, A, R, I>(self) -> impl ScreenServicePort
    where
        T: Into<ScreenParts<P, D, C, W, M, A, R, I>>,
        P: CostServicePort,
        D: ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
        C: ClausesServicePort,
        W: WitnessRunServicePort,
        M: CompareServicePort + Send + Sync + 'static,
        A: ExactServicePort + Send + Sync,
        R: Description + Send + Sync,
        I: Instruments,
    {
        let ScreenParts {
            price,
            dictionaries,
            clauses,
            witness_run,
            compare,
            exact,
            description,
            instruments,
        } = self.inputs.into();
        let patterns =
            crate::screen::concepts::patterns::factory::new(compare, instruments.clone());
        let compiler = crate::screen::concepts::compile::factory::new(
            patterns,
            exact,
            description,
            instruments.clone(),
        );
        let certificates = crate::screen::concepts::roots::factory::new(instruments.clone());
        crate::screen::factory::new(
            price,
            dictionaries,
            clauses,
            witness_run,
            compiler,
            certificates,
            instruments,
        )
    }
    fn clauses(self) -> impl ClausesServicePort
    where
        T: Instruments,
    {
        clauses::factory::new(self.inputs)
    }
    fn probe(self) -> impl ProbeServicePort
    where
        T: Instruments,
    {
        probe::factory::new(self.inputs)
    }
    fn witness_run<G, I>(self) -> impl WitnessRunServicePort
    where
        T: Into<WitnessRunInputs<G, I>>,
        G: ProbeServicePort,
        I: Instruments,
    {
        let WitnessRunInputs {
            guards,
            instruments,
        } = self.inputs.into();
        let words = crate::screen::concepts::fact_words::factory::new(instruments.clone());
        witness_run::factory::new(guards, words, instruments)
    }
    fn exact<C, O, I>(self) -> impl ExactServicePort + Send + Sync
    where
        T: Into<ExactInputs<C, O, I>>,
        C: Catalog + Send + Sync,
        O: OperatorCatalog + Send + Sync,
        I: Instruments,
    {
        let ExactInputs {
            catalog,
            operators,
            instruments,
        } = self.inputs.into();
        crate::screen::concepts::exact::factory::new(catalog, operators, instruments)
    }
}
