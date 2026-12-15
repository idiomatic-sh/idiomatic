//! Bind the selected engine component to its caller-supplied inputs.
use crate::completeness::types::{CompletenessInputs, CompletenessParts};
use crate::cross_file::concepts::evaluate::types::EvaluationServices;
use crate::cross_file::concepts::{
    carry, evaluate, framing, joined, last_reader, project_collect, readiness, repeats,
};
use crate::cross_file::interface::{CrossFileServicePort, RuleBudgetServicePort};
use crate::cross_file::service::{CrossFileEnv, CrossFileParts};
use crate::cross_file::types::CrossFileWorkers;
use crate::scan::concepts::file_visit::types::FilePreparation;
use crate::scan::concepts::rule_eval;
use crate::scan::concepts::screening_pass::interface::ScreeningPassServicePort;
use crate::scan::concepts::{demand, evaluation, file_lend, file_visit};
use crate::scan::interface::ScanServicePort;
use crate::scan::service::ScanEnv;
use crate::screen::concepts::compact::interface::CompactServicePort;
use crate::screen::concepts::cost::interface::CostServicePort;
use crate::screen::concepts::{clauses, compact, cost, probe, witness_run};
use crate::screen::interface::ScreenServicePort;
use crate::screen::types::{CostInputs, ExactInputs, ScreenParts};
use crate::selection::interface::SelectionServicePort;
use crate::selection::types::{ScanParts, ScreeningPassInputs, WitnessRunInputs};
use crate::{
    ClausesServicePort, ExactServicePort, PopulationParts, PopulationServicePort, ProbeServicePort,
    ProjectPopulation, ProjectSourceParts, WitnessFamily, WitnessRunServicePort,
};
use instrumentation::Instruments;
use ryo_language::{LanguagePort, SymbolTable};
use ryo_operators::completeness::interface::CompletenessServicePort;
use ryo_operators::{CompareServicePort, OperatorCatalog, Run as _};
use ryo_relations::catalog::interface::Catalog;
use ryo_relations::description::interface::Description;
use ryo_relations::form::interface::ProjectRows;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort as StoreFactory;
use ryo_tree::tree_lookup::interface::TreeLookupServicePort;
use ryo_tree::trees::interface::TreesServicePort;
use std::sync::Arc;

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
    fn completeness<I>(self) -> impl CompletenessServicePort + Send + Sync
    where
        I: Instruments,
        T: Into<CompletenessInputs<I>>,
    {
        let parts = self.inputs.into();
        crate::completeness::factory::new(parts.instruments)
    }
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
        P: ProjectRows + Send + Sync + Clone,
        D: InternServicePort<Instruments = I>,
        I: Instruments + Clone,
        T: Into<PopulationParts<L, F, Cat, Desc, Sym, I, P, D>>,
    {
        crate::cross_file::concepts::population::factory::new(self.inputs.into())
    }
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
        T: Into<CrossFileParts<E, Population, Policy>>,
    {
        let parts: CrossFileParts<E, Population, Policy> = self.inputs.into();
        let sources = parts.population.sources().clone();
        let language = sources.language;
        let stores = sources.stores;
        let catalog = sources.catalog;
        let operators = Arc::new(parts.completeness.operators);
        let symbols = sources.symbols;
        let carry = carry::factory::new(sources.instruments.clone(), sources.dictionaries.clone());
        let population = parts.population;
        let project_collect = project_collect::factory::new(
            language,
            Arc::clone(&catalog),
            symbols,
            parts.missing,
            sources.instruments.clone(),
            sources.dictionaries.clone(),
        );

        // The coordinator and shard evaluators own their framing state independently.
        let frame = || {
            framing::factory::new(
                Arc::clone(&catalog),
                joined::factory::new(
                    Arc::clone(&catalog),
                    sources.dictionaries.clone(),
                    sources.instruments.clone(),
                ),
                readiness::factory::new(Arc::clone(&catalog), Arc::clone(&operators)),
                last_reader::factory::new(sources.instruments.clone()),
                sources.dictionaries.clone(),
                sources.instruments.clone(),
            )
        };
        let framing = frame();
        let services = EvaluationServices {
            stores: Arc::clone(&stores),
            framing: frame(),
            readiness: readiness::factory::new(Arc::clone(&catalog), Arc::clone(&operators)),
            last_reader: last_reader::factory::new(sources.instruments.clone()),
            repeats: repeats::factory::new(catalog, sources.instruments.clone()),
        };
        let evaluate = evaluate::factory::new(
            services,
            CompletenessParts {
                runner: parts.completeness.runner,
                operators,
                classifier: parts.completeness.classifier,
            },
            parts.locate,
            parts.budget,
            sources.instruments.clone(),
            sources.dictionaries.clone(),
            parts.trees,
        );
        let workers = CrossFileWorkers {
            carry,
            project_collect,
            framing,
            evaluate,
            last_reader: last_reader::factory::new(sources.instruments.clone()),
        };
        crate::cross_file::factory::new::<E, _, _, _, _, _, _>(
            stores,
            population,
            workers,
            sources.dictionaries,
            parts.spread,
            sources.instruments,
        )
    }
    fn screening_pass<Sc, Sym, D, Tab, Lookup, Kit>(self) -> impl ScreeningPassServicePort<Kit>
    where
        Sc: ScreenServicePort,
        Sym: SymbolTable + Send + Sync,
        D: InternServicePort<Instruments = Kit>,
        Tab: TableServicePort,
        Lookup: TreeLookupServicePort,
        Kit: Instruments,
        T: Into<ScreeningPassInputs<Sc, Sym, D, Tab, Lookup, Kit>>,
    {
        crate::scan::concepts::screening_pass::factory::new(self.inputs.into())
    }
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
        T: Into<ScanParts<E, Pass, Policy>>,
    {
        let ScanParts {
            pass,
            completeness,
            stores,
            bind,
            prepare_screens,
            locate,
            catalog,
            terms,
            symbols,
            openers,
            instruments,
            dictionaries,
            table,
            trees,
        } = self.inputs.into();
        let visit = file_visit::factory::new(
            FilePreparation {
                stores,
                bind,
                prepare_screens,
            },
            locate,
            catalog,
            terms,
            dictionaries.clone(),
            table.clone(),
            instruments.clone(),
        );
        let reader = TreesServicePort::lookup(&trees);
        let prefix = completeness.runner.prefix().clone();
        let nodes = rule_eval::factory::new(
            completeness,
            dictionaries.clone(),
            table.clone(),
            reader.clone(),
            instruments.clone(),
        );
        let evaluation = evaluation::factory::new(
            pass,
            nodes,
            prefix,
            dictionaries,
            table,
            reader.clone(),
            instruments.clone(),
        );
        let lend = file_lend::factory::new(evaluation, symbols, instruments.clone());
        crate::scan::factory::new::<E::Stores, E::Host, E::Project, _, _, _, _, _>(
            demand::factory::new(instruments.clone()),
            visit,
            lend,
            openers,
            instruments,
        )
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
        D: InternServicePort<Instruments = I>,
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
